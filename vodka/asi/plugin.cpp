// SPDX-License-Identifier: GPL-3.0-or-later
#include <windows.h>
#include <xinput.h>
#include <vise.h>
#include "phone_events.hpp"
#include "standalone_host.hpp"
#include <MinHook.h>
#include <SDL3/SDL_gamepad.h>
#include <SDL3/SDL_init.h>
#include <SDL3/SDL_joystick.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>

struct State {
    unsigned key;
    float x, y;
    uint32_t phoneAlert;
};

extern "C" State companion_tick(bool, bool);
extern "C" void portrait_activity();
extern "C" bool companion_start(uintptr_t, size_t);
extern "C" void companion_stop();
extern "C" void companion_phone_events(bool);
extern "C" size_t companion_take_call(char *, size_t);
extern "C" size_t companion_kit_message(char *, size_t);
extern "C" size_t companion_take_canvas(char *, size_t, uint8_t *);
extern "C" void RelayOpenSetup();
bool graphics();
void capture_enabled(bool);

namespace {

enum class PadMode : int { None = 0, SdlVirtual = 1, SdlHook = 2, XInputHook = 3 };
enum class RuntimeMode : int { None = 0, Vise = 1, Standalone = 2 };

std::atomic<const vise_host_api_v1 *> api{};
std::atomic<RuntimeMode> gRuntimeMode{RuntimeMode::None};
std::atomic<bool> gMinHookReady{false};
vise_handle_t tickHandle{};
vise_handle_t pauseHandle{};
vise_handle_t keyHandle{};
PhoneEvents phoneEvents;
bool attached = false;
bool suspectNative = false;

std::atomic<PadMode> padMode{PadMode::None};
std::atomic<unsigned> gKey{0};
std::atomic<int16_t> gRx{0};
std::atomic<int16_t> gRy{0};
std::atomic<uint8_t> gRt{0};
std::atomic<DWORD> gPacketSeq{1};
unsigned connectAttempts = 0;

// Tier 1: SDL3 virtual joystick (preferred, zero input hooks).
SDL_JoystickID virtualId = 0;
SDL_Joystick *virtualPad = nullptr;
#define SDL_FN(n) decltype(&SDL_##n) n = nullptr
SDL_FN(AttachVirtualJoystick);
SDL_FN(OpenJoystick);
SDL_FN(CloseJoystick);
SDL_FN(DetachVirtualJoystick);
SDL_FN(SetJoystickVirtualAxis);
SDL_FN(SetJoystickVirtualButton);
SDL_FN(WasInit);

// Tier 2: SDL3 gamepad dynapi hook fallback.
constexpr SDL_JoystickID kHookPadId = 0x5F494652u;
char kHookPadSentinel = 0;
void *(SDLCALL *sdlMalloc)(size_t) = nullptr;
void(SDLCALL *sdlFree)(void *) = nullptr;
SDL_JoystickID *(SDLCALL *origGetGamepads)(int *) = nullptr;
SDL_Gamepad *(SDLCALL *origOpenGamepad)(SDL_JoystickID) = nullptr;
void(SDLCALL *origCloseGamepad)(SDL_Gamepad *) = nullptr;
bool(SDLCALL *origGamepadConnected)(SDL_Gamepad *) = nullptr;
const char *(SDLCALL *origGetGamepadName)(SDL_Gamepad *) = nullptr;
bool(SDLCALL *origGetGamepadButton)(SDL_Gamepad *, SDL_GamepadButton) = nullptr;
Sint16(SDLCALL *origGetGamepadAxis)(SDL_Gamepad *, SDL_GamepadAxis) = nullptr;
bool(SDLCALL *origRumbleGamepad)(SDL_Gamepad *, Uint16, Uint16, Uint32) = nullptr;

// Tier 3: XInput hook fallback (dynamically resolved, zero static import).
using XInputGetStateFn = DWORD(WINAPI *)(DWORD, XINPUT_STATE *);
XInputGetStateFn origXInputGetState = nullptr;
XInputGetStateFn origXInputGetStateEx = nullptr;

bool isSentinel(SDL_Gamepad *gp) {
    return gp == reinterpret_cast<SDL_Gamepad *>(&kHookPadSentinel);
}

bool keyMatchesSdlButton(unsigned key, SDL_GamepadButton btn) {
    switch (btn) {
    case SDL_GAMEPAD_BUTTON_SOUTH: return key == 13;
    case SDL_GAMEPAD_BUTTON_EAST: return key == 27;
    case SDL_GAMEPAD_BUTTON_WEST: return key == 'F';
    case SDL_GAMEPAD_BUTTON_NORTH: return key == 32;
    case SDL_GAMEPAD_BUTTON_RIGHT_STICK: return key == 'C';
    case SDL_GAMEPAD_BUTTON_LEFT_SHOULDER: return key == 'Q';
    case SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER: return key == 'E';
    case SDL_GAMEPAD_BUTTON_DPAD_UP: return key == 38;
    case SDL_GAMEPAD_BUTTON_DPAD_DOWN: return key == 40;
    case SDL_GAMEPAD_BUTTON_DPAD_LEFT: return key == 37;
    case SDL_GAMEPAD_BUTTON_DPAD_RIGHT: return key == 39;
    default: return false;
    }
}

WORD keyToXInputMask(unsigned key) {
    switch (key) {
    case 13: return XINPUT_GAMEPAD_A;
    case 27: return XINPUT_GAMEPAD_B;
    case 'F': return XINPUT_GAMEPAD_X;
    case 32: return XINPUT_GAMEPAD_Y;
    case 'C': return XINPUT_GAMEPAD_RIGHT_THUMB;
    case 'Q': return XINPUT_GAMEPAD_LEFT_SHOULDER;
    case 'E': return XINPUT_GAMEPAD_RIGHT_SHOULDER;
    case 38: return XINPUT_GAMEPAD_DPAD_UP;
    case 40: return XINPUT_GAMEPAD_DPAD_DOWN;
    case 37: return XINPUT_GAMEPAD_DPAD_LEFT;
    case 39: return XINPUT_GAMEPAD_DPAD_RIGHT;
    default: return 0;
    }
}

void logInfo(const char *msg) {
    if (auto h = api.load())
        h->log(h->ctx, VISE_LOG_INFO, {msg, std::strlen(msg)});
    else
        standaloneLog(msg);
}

bool hasCapability(const vise_host_api_v1 *h, const char *name) {
    if (!h->query_capability)
        return false;
    int32_t present = 0;
    return h->query_capability(h->ctx, {name, std::strlen(name)}, &present) == VISE_OK && present != 0;
}

int32_t VISE_CALL onPauseSelect(void *, vise_handle_t) {
    logInfo("iFruit Companion: opening pairing setup from Pause Menu");
    RelayOpenSetup();
    return 1;
}

void VISE_CALL onKey(void *, uint32_t vkCode, int32_t down, uint32_t modifiers) {
    if (down == 1) portrait_activity();
    if (down == 1 && vkCode == 'P' && (modifiers & VISE_KEY_MOD_SHIFT) != 0 &&
        (modifiers & (VISE_KEY_MOD_CTRL | VISE_KEY_MOD_ALT | VISE_KEY_MOD_REPEAT)) == 0) {
        logInfo("iFruit Companion: opening pairing setup from Shift+P");
        RelayOpenSetup();
    }
}

SDL_JoystickID *SDLCALL hookedGetGamepads(int *count) {
    SDL_JoystickID *list = origGetGamepads ? origGetGamepads(count) : nullptr;
    if (padMode.load(std::memory_order_acquire) != PadMode::SdlHook)
        return list;
    if (list && count && *count > 0)
        return list;
    if (sdlMalloc) {
        auto *synth = static_cast<SDL_JoystickID *>(sdlMalloc(sizeof(SDL_JoystickID) * 2));
        if (synth) {
            if (list && sdlFree)
                sdlFree(list);
            synth[0] = kHookPadId;
            synth[1] = 0;
            if (count)
                *count = 1;
            return synth;
        }
    }
    return list;
}

SDL_Gamepad *SDLCALL hookedOpenGamepad(SDL_JoystickID id) {
    if (padMode.load(std::memory_order_acquire) == PadMode::SdlHook && id == kHookPadId)
        return reinterpret_cast<SDL_Gamepad *>(&kHookPadSentinel);
    return origOpenGamepad ? origOpenGamepad(id) : nullptr;
}

void SDLCALL hookedCloseGamepad(SDL_Gamepad *gp) {
    if (isSentinel(gp))
        return;
    if (origCloseGamepad)
        origCloseGamepad(gp);
}

bool SDLCALL hookedGamepadConnected(SDL_Gamepad *gp) {
    if (isSentinel(gp))
        return padMode.load(std::memory_order_acquire) == PadMode::SdlHook;
    return origGamepadConnected ? origGamepadConnected(gp) : false;
}

const char *SDLCALL hookedGetGamepadName(SDL_Gamepad *gp) {
    if (isSentinel(gp))
        return "iFruit Companion";
    return origGetGamepadName ? origGetGamepadName(gp) : nullptr;
}

bool SDLCALL hookedGetGamepadButton(SDL_Gamepad *gp, SDL_GamepadButton btn) {
    bool real = (!isSentinel(gp) && origGetGamepadButton) ? origGetGamepadButton(gp, btn) : false;
    if (padMode.load(std::memory_order_acquire) != PadMode::SdlHook)
        return real;
    unsigned key = gKey.load(std::memory_order_relaxed);
    return real || (key != 0 && keyMatchesSdlButton(key, btn));
}

Sint16 SDLCALL hookedGetGamepadAxis(SDL_Gamepad *gp, SDL_GamepadAxis axis) {
    Sint16 real = (!isSentinel(gp) && origGetGamepadAxis) ? origGetGamepadAxis(gp, axis) : 0;
    if (padMode.load(std::memory_order_acquire) != PadMode::SdlHook)
        return real;
    if (axis == SDL_GAMEPAD_AXIS_RIGHTX) {
        int16_t rx = gRx.load(std::memory_order_relaxed);
        return rx != 0 ? rx : real;
    }
    if (axis == SDL_GAMEPAD_AXIS_RIGHTY) {
        int16_t ry = gRy.load(std::memory_order_relaxed);
        // SDL gamepad Y axis points down; companion aim ry points up.
        return ry != 0 ? static_cast<Sint16>(-static_cast<int>(ry)) : real;
    }
    if (axis == SDL_GAMEPAD_AXIS_RIGHT_TRIGGER) {
        uint8_t rt = gRt.load(std::memory_order_relaxed);
        return rt != 0 ? Sint16(32767) : real;
    }
    return real;
}

bool SDLCALL hookedRumbleGamepad(SDL_Gamepad *gp, Uint16 low, Uint16 high, Uint32 ms) {
    if (isSentinel(gp))
        return true;
    return origRumbleGamepad ? origRumbleGamepad(gp, low, high, ms) : false;
}

DWORD applyXInputOverlay(DWORD res, DWORD userIndex, XINPUT_STATE *state, bool hasOriginal) {
    if (!state || userIndex != 0 || padMode.load(std::memory_order_acquire) != PadMode::XInputHook)
        return res;
    unsigned key = gKey.load(std::memory_order_relaxed);
    int16_t rx = gRx.load(std::memory_order_relaxed);
    int16_t ry = gRy.load(std::memory_order_relaxed);
    uint8_t rt = gRt.load(std::memory_order_relaxed);
    if (key == 0 && rx == 0 && ry == 0 && rt == 0)
        return res;
    if (!hasOriginal || res == ERROR_DEVICE_NOT_CONNECTED) {
        std::memset(state, 0, sizeof(*state));
        state->dwPacketNumber = gPacketSeq.fetch_add(1, std::memory_order_relaxed);
        res = ERROR_SUCCESS;
    } else if (res == ERROR_SUCCESS) {
        state->dwPacketNumber = gPacketSeq.fetch_add(1, std::memory_order_relaxed);
    } else {
        return res;
    }
    state->Gamepad.wButtons |= keyToXInputMask(key);
    if (rt > state->Gamepad.bRightTrigger)
        state->Gamepad.bRightTrigger = rt;
    // XInput thumbstick Y axis points up, matching companion aim ry directly.
    if (rx != 0)
        state->Gamepad.sThumbRX = rx;
    if (ry != 0)
        state->Gamepad.sThumbRY = ry;
    return ERROR_SUCCESS;
}

DWORD WINAPI hookedXInputGetState(DWORD userIndex, XINPUT_STATE *state) {
    DWORD res = origXInputGetState ? origXInputGetState(userIndex, state) : ERROR_DEVICE_NOT_CONNECTED;
    return applyXInputOverlay(res, userIndex, state, origXInputGetState != nullptr);
}

DWORD WINAPI hookedXInputGetStateEx(DWORD userIndex, XINPUT_STATE *state) {
    DWORD res = origXInputGetStateEx ? origXInputGetStateEx(userIndex, state) : ERROR_DEVICE_NOT_CONNECTED;
    return applyXInputOverlay(res, userIndex, state, origXInputGetStateEx != nullptr);
}

bool connectSdlVirtual() {
    HMODULE s = GetModuleHandleW(L"SDL3.dll");
    if (!s)
        return false;
#define LOAD(n)                                                                                         \
    if (!(n = reinterpret_cast<decltype(n)>(GetProcAddress(s, "SDL_" #n))))                             \
    return false
    LOAD(WasInit);
    if (!WasInit(SDL_INIT_GAMEPAD))
        return false;
    LOAD(AttachVirtualJoystick);
    LOAD(OpenJoystick);
    LOAD(CloseJoystick);
    LOAD(DetachVirtualJoystick);
    LOAD(SetJoystickVirtualAxis);
    LOAD(SetJoystickVirtualButton);
#undef LOAD
    SDL_VirtualJoystickDesc desc{};
    desc.version = sizeof(desc);
    desc.type = SDL_JOYSTICK_TYPE_GAMEPAD;
    desc.naxes = 6;
    desc.nbuttons = 15;
    desc.button_mask = 32767;
    desc.axis_mask = 63;
    desc.name = "iFruit Companion";
    virtualId = AttachVirtualJoystick(&desc);
    if (!virtualId)
        return false;
    virtualPad = OpenJoystick(virtualId);
    if (!virtualPad) {
        DetachVirtualJoystick(virtualId);
        virtualId = 0;
        return false;
    }
    SetJoystickVirtualAxis(virtualPad, 4, -32768);
    SetJoystickVirtualAxis(virtualPad, 5, -32768);
    padMode.store(PadMode::SdlVirtual, std::memory_order_release);
    logInfo("iFruit virtual gamepad ready (SDL3 virtual)");
    return true;
}

bool installHook(void *target, void *detour, void **original) {
    if (!target)
        return false;
    return MH_CreateHook(target, detour, original) == MH_OK && MH_EnableHook(target) == MH_OK;
}

bool connectSdlHook() {
    HMODULE s = GetModuleHandleW(L"SDL3.dll");
    if (!s)
        return false;
    sdlMalloc = reinterpret_cast<decltype(sdlMalloc)>(GetProcAddress(s, "SDL_malloc"));
    sdlFree = reinterpret_cast<decltype(sdlFree)>(GetProcAddress(s, "SDL_free"));
    auto pGet = reinterpret_cast<void *>(GetProcAddress(s, "SDL_GetGamepads"));
    auto pOpen = reinterpret_cast<void *>(GetProcAddress(s, "SDL_OpenGamepad"));
    auto pClose = reinterpret_cast<void *>(GetProcAddress(s, "SDL_CloseGamepad"));
    auto pConn = reinterpret_cast<void *>(GetProcAddress(s, "SDL_GamepadConnected"));
    auto pName = reinterpret_cast<void *>(GetProcAddress(s, "SDL_GetGamepadName"));
    auto pBtn = reinterpret_cast<void *>(GetProcAddress(s, "SDL_GetGamepadButton"));
    auto pAxis = reinterpret_cast<void *>(GetProcAddress(s, "SDL_GetGamepadAxis"));
    auto pRumble = reinterpret_cast<void *>(GetProcAddress(s, "SDL_RumbleGamepad"));
    if (!sdlMalloc || !pGet || !pOpen || !pBtn || !pAxis)
        return false;
    struct HookSpec {
        void *target;
        void *detour;
        void **original;
    };
    const HookSpec required[] = {
        {pGet, reinterpret_cast<void *>(hookedGetGamepads), reinterpret_cast<void **>(&origGetGamepads)},
        {pOpen, reinterpret_cast<void *>(hookedOpenGamepad), reinterpret_cast<void **>(&origOpenGamepad)},
        {pBtn, reinterpret_cast<void *>(hookedGetGamepadButton), reinterpret_cast<void **>(&origGetGamepadButton)},
        {pAxis, reinterpret_cast<void *>(hookedGetGamepadAxis), reinterpret_cast<void **>(&origGetGamepadAxis)},
    };
    size_t created = 0;
    for (; created < sizeof(required) / sizeof(required[0]); ++created) {
        if (MH_CreateHook(required[created].target, required[created].detour, required[created].original) != MH_OK) {
            for (size_t i = 0; i < created; ++i)
                MH_RemoveHook(required[i].target);
            return false;
        }
    }
    for (const auto &spec : required) {
        if (MH_EnableHook(spec.target) != MH_OK) {
            for (const auto &done : required)
                MH_RemoveHook(done.target);
            return false;
        }
    }
    if (pClose)
        installHook(pClose, reinterpret_cast<void *>(hookedCloseGamepad),
                    reinterpret_cast<void **>(&origCloseGamepad));
    if (pConn)
        installHook(pConn, reinterpret_cast<void *>(hookedGamepadConnected),
                    reinterpret_cast<void **>(&origGamepadConnected));
    if (pName)
        installHook(pName, reinterpret_cast<void *>(hookedGetGamepadName),
                    reinterpret_cast<void **>(&origGetGamepadName));
    if (pRumble)
        installHook(pRumble, reinterpret_cast<void *>(hookedRumbleGamepad),
                    reinterpret_cast<void **>(&origRumbleGamepad));
    padMode.store(PadMode::SdlHook, std::memory_order_release);
    logInfo("iFruit virtual gamepad ready (SDL3 dynapi hook)");
    return true;
}

bool connectXInputHook() {
    static const wchar_t *const kDlls[] = {L"xinput1_4.dll", L"xinput1_3.dll", L"xinput9_1_0.dll"};
    for (const wchar_t *name : kDlls) {
        HMODULE mod = GetModuleHandleW(name);
        if (!mod)
            continue;
        auto pGet = reinterpret_cast<void *>(GetProcAddress(mod, "XInputGetState"));
        if (!pGet)
            continue;
        if (installHook(pGet, reinterpret_cast<void *>(hookedXInputGetState),
                        reinterpret_cast<void **>(&origXInputGetState))) {
            auto pGetEx =
                reinterpret_cast<void *>(GetProcAddress(mod, MAKEINTRESOURCEA(100)));
            if (pGetEx && pGetEx != pGet) {
                installHook(pGetEx, reinterpret_cast<void *>(hookedXInputGetStateEx),
                            reinterpret_cast<void **>(&origXInputGetStateEx));
            }
            padMode.store(PadMode::XInputHook, std::memory_order_release);
            logInfo("iFruit virtual gamepad ready (XInput hook)");
            return true;
        }
    }
    return false;
}

void tick(void *, double) {
    auto h = api.load();
    if (!h)
        return;
    int menu = 0;
    h->is_menu_open(h->ctx, &menu);
    runCompanionTick(menu != 0, h);
}

void logHostName() {
    wchar_t path[MAX_PATH]{};
    DWORD n = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!n || n >= MAX_PATH)
        return;
    const wchar_t *base = std::wcsrchr(path, L'\\');
    base = base ? base + 1 : path;
    suspectNative = _wcsicmp(base, L"suspect-native.exe") == 0;
    char utf8[128]{};
    int len = WideCharToMultiByte(CP_UTF8, 0, base, -1, utf8, static_cast<int>(sizeof(utf8) - 1), nullptr, nullptr);
    if (len > 0) {
        char msg[192]{};
        std::snprintf(msg, sizeof(msg), "iFruit host: %s", utf8);
        logInfo(msg);
    }
}

} // namespace

bool tryClaimStandaloneMode() {
    RuntimeMode expected = RuntimeMode::None;
    return gRuntimeMode.compare_exchange_strong(expected, RuntimeMode::Standalone,
                                                std::memory_order_acq_rel);
}

bool isViseActive() {
    return gRuntimeMode.load(std::memory_order_acquire) == RuntimeMode::Vise ||
           api.load(std::memory_order_acquire) != nullptr;
}

bool ensureMinHookInit() {
    if (gMinHookReady.load(std::memory_order_acquire))
        return true;
    const MH_STATUS status = MH_Initialize();
    if (status == MH_OK || status == MH_ERROR_ALREADY_INITIALIZED) {
        gMinHookReady.store(true, std::memory_order_release);
        return true;
    }
    return false;
}

void initHostProcessName() {
    logHostName();
}

void runCompanionTick(bool menu, const vise_host_api_v1 *h) {
    PadMode mode = padMode.load(std::memory_order_acquire);
    if (mode == PadMode::None) {
        ++connectAttempts;
        if (connectSdlVirtual()) {
            mode = PadMode::SdlVirtual;
        } else if (connectAttempts >= 60) {
            if (connectSdlHook()) {
                mode = PadMode::SdlHook;
            } else if (connectXInputHook()) {
                mode = PadMode::XInputHook;
            } else {
                if (connectAttempts == 180)
                    logInfo("Gamepad injection unavailable. Enable SDL3 or XInput and restart.");
                return;
            }
        } else {
            return;
        }
    }
    State input = companion_tick(menu, suspectNative);
    if (h) {
        if (input.phoneAlert && !menu) phoneEvents.sendAlert(h);
        // Deliver on the game thread after polling focus. Never synthesize a key
        // or retry a press if the owning script has gone away.
        char payload[2048];
        for (int i = 0; i < 8; ++i) {
            auto len = companion_kit_message(payload, sizeof payload);
            if (!len) break;
            phoneEvents.sendKit(h, payload, len, true);
        }
        if (auto len = companion_take_call(payload, sizeof payload))
            phoneEvents.sendCall(h, payload, len);
        uint8_t channel{};
        if (auto len = companion_take_canvas(payload, sizeof payload, &channel)) {
            // Matches canvas_input::Channel. Never forward an unknown channel.
            switch (channel) {
            case 0: phoneEvents.sendWallpaper(h, payload, len); break;
            case 1: phoneEvents.sendTrap(h, payload, len); break;
            case 2: phoneEvents.sendFolder(h, payload, len); break;
            case 3: phoneEvents.sendPalmshift(h, payload, len); break;
            case 4: phoneEvents.sendKit(h, payload, len, false); break;
            }
        }
    }
    int16_t rx = static_cast<int16_t>(std::clamp(input.x, -1.0f, 1.0f) * 32767.0f);
    int16_t ry = static_cast<int16_t>(std::clamp(input.y, -1.0f, 1.0f) * 32767.0f);
    uint8_t rt = input.key == 0xf0 ? 255 : 0;
    gKey.store(input.key, std::memory_order_relaxed);
    gRx.store(rx, std::memory_order_relaxed);
    gRy.store(ry, std::memory_order_relaxed);
    gRt.store(rt, std::memory_order_relaxed);

    if (mode == PadMode::SdlVirtual && virtualPad) {
        static constexpr unsigned keys[] = {13, 27, 'F', 32, 0, 0, 0, 0, 'C', 'Q', 'E', 38, 40, 37, 39};
        for (int i = 0; i < 15; i++) {
            if (keys[i])
                SetJoystickVirtualButton(virtualPad, i, input.key == keys[i]);
        }
        SetJoystickVirtualAxis(virtualPad, 5, rt ? 32767 : -32768);
        SetJoystickVirtualAxis(virtualPad, 2, rx);
        SetJoystickVirtualAxis(virtualPad, 3, static_cast<Sint16>(-static_cast<int>(ry)));
    }
}

void releaseCompanionRuntime(bool wasAttached) {
    capture_enabled(false);
    gKey.store(0, std::memory_order_relaxed);
    gRx.store(0, std::memory_order_relaxed);
    gRy.store(0, std::memory_order_relaxed);
    gRt.store(0, std::memory_order_relaxed);
    padMode.store(PadMode::None, std::memory_order_release);
    if (virtualPad) {
        CloseJoystick(virtualPad);
        DetachVirtualJoystick(virtualId);
        virtualPad = nullptr;
        virtualId = 0;
    }
    if (wasAttached)
        companion_stop();
    MH_DisableHook(MH_ALL_HOOKS);
}

extern "C" const vise_host_api_v1 *android_host() { return api.load(); }

extern "C" void report(const char *msg) {
    logInfo(msg);
}

// Called only on the script tick. The title can publish a phone
// binding before the load screen has released player input.
extern "C" bool gameplay_visible() {
    auto h = api.load();
    auto check = [h](uint64_t hash, bool expected) {
        if (h) {
            vise_native_ctx_v1 call{};
            call.size = sizeof(call);
            return h->invoke_native(h->ctx, hash, &call) == VISE_OK && call.return_count > 0 &&
                   ((call.returns[0] & 1) != 0) == expected;
        }
        uint64_t out[2]{};
        return standaloneInvokeNative(hash, nullptr, 0, out) &&
               ((out[0] & 1) != 0) == expected;
    };
    return check(0x6F9A64F38E2B40A7ULL, false) && // GET_IS_LOADING_SCREEN_ACTIVE
           check(0x0430B50DC8065BD9ULL, true);    // IS_SCREEN_FADED_IN
}

extern "C" bool stage_hook(uintptr_t target, uintptr_t entry, uintptr_t *original) {
    auto t = reinterpret_cast<void *>(target);
    auto result = MH_CreateHook(t, reinterpret_cast<void *>(entry), reinterpret_cast<void **>(original));
    if (result != MH_OK) {
        report(MH_StatusToString(result));
        return false;
    }
    return MH_QueueEnableHook(t) == MH_OK;
}

extern "C" __declspec(dllexport) vise_status_t vise_plugin_init(const vise_host_api_v1 *h,
                                                                vise_plugin_info_v1 *info) {
    // Go's C archive runtime runs for the process lifetime. Never unmap its code.
    HMODULE self{};
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                            reinterpret_cast<LPCWSTR>(&vise_plugin_init), &self))
        return VISE_ERR_INTERNAL;
    if (!h || !info || !vise_host_compatible(h) || !h->target_image || !h->register_tick ||
        !h->unregister_tick || !h->log || !h->invoke_native || !h->is_menu_open)
        return VISE_ERR_ABI_MISMATCH;
    *info = {sizeof(*info), VISE_ABI_MAJOR, VISE_ABI_MINOR, {"iFruit Companion", 16},
             {IFRUIT_VERSION, sizeof(IFRUIT_VERSION) - 1}, {"iggut", 5}};
    vise_target_image_info_v1 image{};
    image.size = sizeof(image);
    if (h->target_image(h->ctx, &image) != VISE_OK || image.build.len != 7 ||
        std::memcmp(image.build.data, "1.0.2.1", 7) != 0 || !image.base_address ||
        image.coff_timestamp != 0x6af783d4 || image.image_size != 184995840)
        return VISE_ERR_NOT_SUPPORTED;
    RuntimeMode expectedMode = RuntimeMode::None;
    if (!gRuntimeMode.compare_exchange_strong(expectedMode, RuntimeMode::Vise,
                                              std::memory_order_acq_rel))
        return VISE_ERR_ALREADY_REGISTERED;
    const vise_host_api_v1 *empty = nullptr;
    if (!api.compare_exchange_strong(empty, h)) {
        gRuntimeMode.store(RuntimeMode::None, std::memory_order_release);
        return VISE_ERR_ALREADY_REGISTERED;
    }
    logHostName();
    if (!ensureMinHookInit() || !graphics()) {
        report("iFruit D3D12 initialization failed");
        api = nullptr;
        gRuntimeMode.store(RuntimeMode::None, std::memory_order_release);
        return VISE_ERR_UNAVAILABLE;
    }
    attached = companion_start(image.base_address, static_cast<size_t>(image.image_size));
    if (!attached || MH_ApplyQueued() != MH_OK ||
        h->register_tick(h->ctx, tick, nullptr, &tickHandle) != VISE_OK) {
        report("iFruit startup failed");
        MH_DisableHook(MH_ALL_HOOKS);
        if (attached)
            companion_stop();
        attached = false;
        api = nullptr;
        gRuntimeMode.store(RuntimeMode::None, std::memory_order_release);
        return VISE_ERR_UNAVAILABLE;
    }
    const bool notices = hasCapability(h, "events") && phoneEvents.start(h);
    companion_phone_events(notices);
    logInfo(notices ? "iFruit Companion: phone notices ready" : "iFruit Companion: phone notices unavailable");
    if (hasCapability(h, "pause_menu") && h->register_pause_entry) {
        vise_pause_entry_desc_v1 desc{};
        desc.size = VISE_PAUSE_ENTRY_DESC_V15_SIZE;
        desc.flags = VISE_PAUSE_ENTRY_FLAG_NONE;
        desc.label = {"iFruit Companion", 16};
        desc.on_select = onPauseSelect;
        if (h->register_pause_entry(h->ctx, &desc, &pauseHandle) == VISE_OK)
            logInfo("iFruit Companion: registered Pause Menu entry");
        else
            logInfo("iFruit Companion: Pause Menu entry unavailable");
    }
    if (hasCapability(h, "keyboard") && h->register_key) {
        if (h->register_key(h->ctx, onKey, nullptr, &keyHandle) == VISE_OK)
            logInfo("iFruit Companion: Shift+P pairing shortcut ready");
        else
            logInfo("iFruit Companion: keyboard shortcut unavailable");
    }
    capture_enabled(true);
    report("iFruit " IFRUIT_VERSION " ready");
    return VISE_OK;
}

extern "C" __declspec(dllexport) void vise_plugin_shutdown(const vise_host_api_v1 *h) {
    if (!h || !api.compare_exchange_strong(h, nullptr))
        return;
    phoneEvents.stop(h);
    companion_phone_events(false);
    h->unregister_tick(h->ctx, tickHandle);
    if (vise_handle_valid(pauseHandle) && h->unregister_pause_entry) {
        h->unregister_pause_entry(h->ctx, pauseHandle);
        pauseHandle = {};
    }
    if (vise_handle_valid(keyHandle) && h->unregister_key) {
        h->unregister_key(h->ctx, keyHandle);
        keyHandle = {};
    }
    releaseCompanionRuntime(attached);
    attached = false;
    gRuntimeMode.store(RuntimeMode::None, std::memory_order_release);
}

extern "C" bool companion_read_native(uint64_t hash, const uint64_t* args, size_t n, uint64_t* out) {
    const auto h = api.load();
    if (!h)
        return standaloneInvokeNative(hash, args, n, out);
    if (n > VISE_NATIVE_MAX_ARGS)
        return false;
    vise_native_ctx_v1 ctx{};
    ctx.size = sizeof(ctx);
    ctx.arg_count = static_cast<uint32_t>(n);
    std::copy_n(args, n, ctx.args);
    if (h->invoke_native(h->ctx, hash, &ctx) != VISE_OK || ctx.return_count == 0)
        return false;
    std::copy_n(ctx.returns, 2, out);
    return true;
}
