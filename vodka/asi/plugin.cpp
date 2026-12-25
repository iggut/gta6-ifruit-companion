// SPDX-License-Identifier: GPL-3.0-or-later
#include <windows.h>
#include <vise.h>
#include <MinHook.h>
#include <SDL3/SDL_joystick.h>
#include <SDL3/SDL_init.h>
#include <atomic>
#include <cstring>
#include <cmath>
#include <algorithm>
struct State {
    unsigned key;
    float x, y;
};
extern "C" State companion_tick(bool);
extern "C" bool companion_start(uintptr_t);
extern "C" void companion_stop();
bool graphics();
void capture_enabled(bool);
namespace {
std::atomic<const vise_host_api_v1 *> api{};
vise_handle_t tickHandle{};
bool attached = false;
SDL_JoystickID id = 0;
SDL_Joystick *pad = nullptr;
#define SDL_FN(n) decltype(&SDL_##n) n = nullptr
SDL_FN(AttachVirtualJoystick);
SDL_FN(OpenJoystick);
SDL_FN(CloseJoystick);
SDL_FN(DetachVirtualJoystick);
SDL_FN(SetJoystickVirtualAxis);
SDL_FN(SetJoystickVirtualButton);
SDL_FN(WasInit);
} // namespace
extern "C" void report(const char *msg) {
    if (auto h = api.load())
        h->log(h->ctx, VISE_LOG_INFO, {msg, strlen(msg)});
}
// Called only on the VISE script tick. The title can publish a phone
// binding before the load screen has released player input.
extern "C" bool gameplay_visible() {
    auto h = api.load();
    if (!h)
        return false;
    auto check = [h](uint64_t hash, bool expected) {
        vise_native_ctx_v1 call{};
        call.size = sizeof(call);
        return h->invoke_native(h->ctx, hash, &call) == VISE_OK && call.return_count > 0 &&
               ((call.returns[0] & 1) != 0) == expected;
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
namespace {
bool connect() {
    auto s = GetModuleHandleW(L"SDL3.dll");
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
    SDL_VirtualJoystickDesc desc{};
    desc.version = sizeof(desc);
    desc.type = SDL_JOYSTICK_TYPE_GAMEPAD;
    desc.naxes = 6;
    desc.nbuttons = 15;
    desc.button_mask = 32767;
    desc.axis_mask = 63;
    desc.name = "iFruit Companion";
    id = AttachVirtualJoystick(&desc);
    if (!id)
        return false;
    pad = OpenJoystick(id);
    if (!pad) {
        DetachVirtualJoystick(id);
        id = 0;
        return false;
    }
    SetJoystickVirtualAxis(pad, 4, -32768);
    SetJoystickVirtualAxis(pad, 5, -32768);
    report("iFruit virtual gamepad ready");
    return true;
}
void tick(void *, double) {
    auto h = api.load();
    if (!h)
        return;
    if (!pad && !connect()) {
        static unsigned attempts = 0;
        if (++attempts == 180)
            report("SDL3 gamepad unavailable. Enable SDL3 in Vodka and restart the game.");
        return;
    }
    int menu = 0;
    h->is_menu_open(h->ctx, &menu);
    State input = companion_tick(menu != 0);
    static constexpr unsigned keys[] = {13, 27, 'F', 32, 0, 0, 0, 0, 'C', 'Q', 'E', 38, 40, 37, 39};
    for (int i = 0; i < 15; i++)
        if (keys[i])
            SetJoystickVirtualButton(pad, i, input.key == keys[i]);
    SetJoystickVirtualAxis(pad, 5, input.key == 0xf0 ? 32767 : -32768);
    SetJoystickVirtualAxis(pad, 2, short(input.x * 32767));
    SetJoystickVirtualAxis(pad, 3, short(-input.y * 32767));
}
} // namespace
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
    wchar_t path[MAX_PATH]{};
    auto n = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!n || n >= MAX_PATH || !wcsrchr(path, L'\\') || _wcsicmp(wcsrchr(path, L'\\') + 1, L"vodka.exe"))
        return VISE_ERR_NOT_SUPPORTED;
    vise_target_image_info_v1 image{};
    image.size = sizeof(image);
    if (h->target_image(h->ctx, &image) != VISE_OK || image.build.len != 7 ||
        memcmp(image.build.data, "1.0.2.1", 7) || !image.base_address ||
        image.coff_timestamp != 0x6af783d4 || image.image_size != 184995840)
        return VISE_ERR_NOT_SUPPORTED;
    const vise_host_api_v1 *empty = nullptr;
    if (!api.compare_exchange_strong(empty, h))
        return VISE_ERR_ALREADY_REGISTERED;
    if (MH_Initialize() != MH_OK || !graphics()) {
        report("iFruit D3D12 initialization failed");
        api = nullptr;
        return VISE_ERR_UNAVAILABLE;
    }
    attached = companion_start(image.base_address);
    if (!attached || MH_ApplyQueued() != MH_OK ||
        h->register_tick(h->ctx, tick, nullptr, &tickHandle) != VISE_OK) {
        report("iFruit startup failed");
        MH_DisableHook(MH_ALL_HOOKS);
        if (attached)
            companion_stop();
        api = nullptr;
        return VISE_ERR_UNAVAILABLE;
    }
    capture_enabled(true);
    report("iFruit " IFRUIT_VERSION " ready");
    return VISE_OK;
}
extern "C" __declspec(dllexport) void vise_plugin_shutdown(const vise_host_api_v1 *h) {
    if (!h || !api.compare_exchange_strong(h, nullptr))
        return;
    h->unregister_tick(h->ctx, tickHandle);
    capture_enabled(false);
    if (pad) {
        CloseJoystick(pad);
        DetachVirtualJoystick(id);
        pad = nullptr;
    }
    if (attached)
        companion_stop();
    MH_DisableHook(MH_ALL_HOOKS);
}
