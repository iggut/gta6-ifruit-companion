// SPDX-License-Identifier: GPL-3.0-or-later
// Self-contained retail 1.0.2.1 host for standalone version.dll mode.
// Uses ReadProcessMemory for every guarded probe (MinGW-w64 has no MSVC SEH).
#include "standalone_host.hpp"

#include <MinHook.h>
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <mutex>

extern "C" bool companion_start(uintptr_t, size_t);
extern "C" void companion_stop();
extern "C" void RelayOpenSetup();
extern "C" bool stage_hook(uintptr_t, uintptr_t, uintptr_t *);
bool graphics();
void capture_enabled(bool);

namespace {

using namespace ifruit::standalone;

struct TitleNativeContext {
    uint64_t *args;
    uint64_t *ret;
    int32_t argc;
    uint32_t retc;
};

using NativeHandlerFn = void (*)(TitleNativeContext *);
using ScriptInterpFn = void (*)(void *);

std::mutex gLogMutex;
std::atomic<bool> gStopRequested{false};
std::atomic<bool> gStandaloneActive{false};
std::atomic<bool> gAttached{false};
std::atomic<HANDLE> gBootThread{nullptr};
ScriptInterpFn gOrigScriptTick = nullptr;
TickGate gTickGate{16u};

std::atomic<NativeHandlerFn> gVerifiedNatives[kRetailNatives.size()]{};

bool readCurrentProcess(uintptr_t addr, uint8_t *out, size_t len, void *) noexcept {
    if (!addr || !out || len == 0)
        return false;
    SIZE_T got = 0;
    return ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<LPCVOID>(addr), out, len, &got) != 0 &&
           got == len;
}

bool exeBasenameUtf8(char *out, size_t cap) {
    wchar_t path[MAX_PATH]{};
    DWORD n = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!n || n >= MAX_PATH)
        return false;
    const wchar_t *base = std::wcsrchr(path, L'\\');
    base = base ? base + 1 : path;
    int len = WideCharToMultiByte(CP_UTF8, 0, base, -1, out, static_cast<int>(cap - 1), nullptr, nullptr);
    return len > 0;
}

bool viseCorePresentOnDisk() {
    wchar_t path[MAX_PATH]{};
    DWORD n = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!n || n >= MAX_PATH)
        return false;
    wchar_t *base = std::wcsrchr(path, L'\\');
    if (!base)
        return false;
    const size_t prefix = static_cast<size_t>(base + 1 - path);
    const auto existsAt = [](const wchar_t *candidate) {
        const DWORD attrs = GetFileAttributesW(candidate);
        return attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY) == 0;
    };
    if (prefix + 14 < MAX_PATH) {
        wchar_t sibling[MAX_PATH]{};
        int len = std::swprintf(sibling, MAX_PATH, L"%.*lsvise_core.dll",
                                static_cast<int>(prefix), path);
        if (len > 0 && static_cast<size_t>(len) < MAX_PATH && existsAt(sibling))
            return true;
    }
    // Suspect Native runs the game from <root>\native\suspect-native.exe while VISE lives in <root>.
    if (prefix + 17 < MAX_PATH) {
        wchar_t parent[MAX_PATH]{};
        int len = std::swprintf(parent, MAX_PATH, L"%.*ls..\\vise_core.dll",
                                static_cast<int>(prefix), path);
        if (len > 0 && static_cast<size_t>(len) < MAX_PATH && existsAt(parent))
            return true;
    }
    return false;
}

bool isReadableProtection(DWORD protect) noexcept {
    if ((protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0u)
        return false;
    switch (protect & 0xFFu) {
    case PAGE_READONLY:
    case PAGE_READWRITE:
    case PAGE_WRITECOPY:
    case PAGE_EXECUTE_READ:
    case PAGE_EXECUTE_READWRITE:
    case PAGE_EXECUTE_WRITECOPY:
        return true;
    default:
        return false;
    }
}

bool isExecutableProtection(DWORD protect) noexcept {
    if ((protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0u)
        return false;
    switch (protect & 0xFFu) {
    case PAGE_EXECUTE:
    case PAGE_EXECUTE_READ:
    case PAGE_EXECUTE_READWRITE:
    case PAGE_EXECUTE_WRITECOPY:
        return true;
    default:
        return false;
    }
}

bool findRetail1021Image(uintptr_t &outBase, size_t &outSize) {
    uint8_t header[4096]{};
    uint8_t prologue[kScriptTickPrologue.size()]{};
    uintptr_t address = 0;
    MEMORY_BASIC_INFORMATION mbi{};
    while (VirtualQuery(reinterpret_cast<LPCVOID>(address), &mbi, sizeof(mbi)) == sizeof(mbi)) {
        const uintptr_t regionBase = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
        if (mbi.RegionSize == 0 || regionBase > UINTPTR_MAX - mbi.RegionSize)
            break;
        const uintptr_t next = regionBase + mbi.RegionSize;
        if (next <= address)
            break;
        // Runners manually map the retail 1.0.2.1 PE image into private/mapped memory,
        // not necessarily MEM_IMAGE. Match VISE's process_scanner.cpp.
        if (mbi.State == MEM_COMMIT &&
            isReadableProtection(mbi.Protect) && mbi.RegionSize >= sizeof(header) &&
            readCurrentProcess(regionBase, header, sizeof(header), nullptr) &&
            validateRetailPeHeader(header, sizeof(header))) {
            const uintptr_t tickAddr = regionBase + kScriptTickRva;
            MEMORY_BASIC_INFORMATION codeMbi{};
            if (VirtualQuery(reinterpret_cast<LPCVOID>(tickAddr), &codeMbi, sizeof(codeMbi)) == sizeof(codeMbi) &&
                codeMbi.State == MEM_COMMIT && isExecutableProtection(codeMbi.Protect) &&
                readCurrentProcess(tickAddr, prologue, sizeof(prologue), nullptr) &&
                std::memcmp(prologue, kScriptTickPrologue.data(), kScriptTickPrologue.size()) == 0) {
                outBase = regionBase;
                outSize = kRetailImageSize;
                return true;
            }
        }
        address = next;
    }
    return false;
}

size_t resolveStandaloneNatives(uintptr_t base, size_t imageSize) {
    size_t verified = 0;
    uint8_t entryBytes[kNativeStubCompareWindow]{};
    for (size_t i = 0; i < kRetailNatives.size(); ++i) {
        const auto &spec = kRetailNatives[i];
        if (spec.rva >= imageSize)
            continue;
        const uintptr_t entryAddr = base + spec.rva;
        const size_t readLen = std::min<size_t>(sizeof(entryBytes), imageSize - spec.rva);
        if (readCurrentProcess(entryAddr, entryBytes, readLen, nullptr) &&
            verifyNativeStubBytes(entryBytes, readLen, readCurrentProcess, nullptr,
                                  static_cast<uint64_t>(entryAddr), static_cast<uint64_t>(base),
                                  static_cast<uint64_t>(imageSize), spec.hash)) {
            gVerifiedNatives[i].store(reinterpret_cast<NativeHandlerFn>(entryAddr),
                                      std::memory_order_release);
            ++verified;
        }
    }
    return verified;
}

bool openLogPath(wchar_t *out, size_t cap) {
    // Prefer <exe_dir>\ifruit-companion-standalone.log to match vise.log and install.py diagnose.
    wchar_t exePath[MAX_PATH]{};
    DWORD en = GetModuleFileNameW(nullptr, exePath, MAX_PATH);
    if (en > 0 && en < MAX_PATH) {
        if (wchar_t *base = std::wcsrchr(exePath, L'\\')) {
            const size_t prefix = static_cast<size_t>(base + 1 - exePath);
            if (prefix + 32 < MAX_PATH) {
                int fn = std::swprintf(out, cap, L"%.*lsifruit-companion-standalone.log",
                                       static_cast<int>(prefix), exePath);
                if (fn > 0 && static_cast<size_t>(fn) < cap) {
                    HANDLE probe = CreateFileW(out, FILE_APPEND_DATA,
                                               FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                                               OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
                    if (probe != INVALID_HANDLE_VALUE) {
                        CloseHandle(probe);
                        return true;
                    }
                }
            }
        }
    }
    wchar_t local[MAX_PATH]{};
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", local, MAX_PATH);
    if (!n || n >= MAX_PATH)
        return false;
    wchar_t dir[MAX_PATH]{};
    int dn = std::swprintf(dir, MAX_PATH, L"%ls\\larp", local);
    if (dn <= 0 || static_cast<size_t>(dn) >= MAX_PATH)
        return false;
    CreateDirectoryW(dir, nullptr);
    int fn = std::swprintf(out, cap, L"%ls\\ifruit-companion-standalone.log", dir);
    return fn > 0 && static_cast<size_t>(fn) < cap;
}

bool gameWindowFocused() {
    HWND fg = GetForegroundWindow();
    if (!fg)
        return false;
    DWORD pid = 0;
    GetWindowThreadProcessId(fg, &pid);
    return pid == GetCurrentProcessId();
}

void pollStandaloneSetupHotkey(bool menu) {
    static bool wasDown = false;
    if (menu || !gameWindowFocused()) {
        wasDown = false;
        return;
    }
    const bool shift = (GetAsyncKeyState(VK_SHIFT) & 0x8000) != 0;
    const bool ctrl = (GetAsyncKeyState(VK_CONTROL) & 0x8000) != 0;
    const bool alt = (GetAsyncKeyState(VK_MENU) & 0x8000) != 0;
    const bool pDown = (GetAsyncKeyState('P') & 0x8000) != 0;
    const bool combo = shift && !ctrl && !alt && pDown;
    if (combo && !wasDown) {
        standaloneLog("iFruit Companion: opening pairing setup from Shift+P");
        RelayOpenSetup();
    }
    wasDown = combo;
}

void onStandaloneScriptTick(void *scriptThread) {
    thread_local bool inTick = false;
    if (!inTick && scriptThread != nullptr && gStandaloneActive.load(std::memory_order_acquire)) {
        const uint64_t now = GetTickCount64();
        if (gTickGate.tryEnter(now)) {
            inTick = true;
            // Dispatch BEFORE calling origScriptTick while m_pCurrentFrame is live.
            uint64_t pauseRet[2]{};
            const bool pauseOk = standaloneInvokeNative(kPauseStateFlagsHash, nullptr, 0, pauseRet);
            const bool menu = pauseOk && (pauseRet[0] != 0u);
            pollStandaloneSetupHotkey(menu);
            runCompanionTick(menu, nullptr);
            inTick = false;
            gTickGate.leave(now);
        }
    }
    if (gOrigScriptTick)
        gOrigScriptTick(scriptThread);
}

DWORD WINAPI bootstrapThread(LPVOID param) {
    HMODULE self = static_cast<HMODULE>(param);
    char exeName[128]{};
    if (!exeBasenameUtf8(exeName, sizeof(exeName)))
        return 0;
    if (!shouldRunStandalone(true, GetModuleHandleW(L"vise_core.dll") != nullptr,
                             viseCorePresentOnDisk(), exeName)) {
        if (GetModuleHandleW(L"vise_core.dll") != nullptr || viseCorePresentOnDisk())
            standaloneLog("iFruit Companion: VISE detected; standalone version.dll yielding");
        return 0;
    }

    HMODULE pinned{};
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                            reinterpret_cast<LPCWSTR>(&standaloneStartAsync), &pinned)) {
        standaloneLog("iFruit Companion: failed to pin standalone module");
        return 0;
    }
    (void)self;

    uintptr_t base = 0;
    size_t imageSize = 0;
    while (!gStopRequested.load(std::memory_order_acquire)) {
        if (isViseActive() || GetModuleHandleW(L"vise_core.dll") != nullptr || viseCorePresentOnDisk()) {
            standaloneLog("iFruit Companion: VISE detected before attach; yielding");
            return 0;
        }
        if (findRetail1021Image(base, imageSize))
            break;
        Sleep(100);
    }
    if (gStopRequested.load(std::memory_order_acquire) || !base)
        return 0;

    // Re-check coexistence right before claiming runtime ownership.
    if (isViseActive() || GetModuleHandleW(L"vise_core.dll") != nullptr || viseCorePresentOnDisk()) {
        standaloneLog("iFruit Companion: VISE active; aborting standalone attach");
        return 0;
    }
    if (!tryClaimStandaloneMode()) {
        standaloneLog("iFruit Companion: runtime already initialized by VISE");
        return 0;
    }

    initHostProcessName();
    if (!ensureMinHookInit() || !graphics()) {
        standaloneLog("iFruit D3D12 initialization failed (standalone)");
        return 0;
    }
    const size_t nativeCount = resolveStandaloneNatives(base, imageSize);
    char nativeMsg[96]{};
    std::snprintf(nativeMsg, sizeof(nativeMsg),
                  "iFruit Companion: verified %zu/%zu retail 1.0.2.1 natives",
                  nativeCount, kRetailNatives.size());
    standaloneLog(nativeMsg);

    const bool started = companion_start(base, imageSize);
    gAttached.store(started, std::memory_order_release);
    if (!started ||
        !stage_hook(base + kScriptTickRva,
                    reinterpret_cast<uintptr_t>(&onStandaloneScriptTick),
                    reinterpret_cast<uintptr_t *>(&gOrigScriptTick)) ||
        MH_ApplyQueued() != MH_OK) {
        standaloneLog("iFruit startup failed (standalone)");
        MH_DisableHook(MH_ALL_HOOKS);
        if (started)
            companion_stop();
        gAttached.store(false, std::memory_order_release);
        return 0;
    }

    gStandaloneActive.store(true, std::memory_order_release);
    capture_enabled(true);
    standaloneLog("iFruit " IFRUIT_VERSION " ready (standalone)");
    return 0;
}

} // namespace

void standaloneLog(const char *msg) {
    if (!msg)
        return;
    OutputDebugStringA(msg);
    OutputDebugStringA("\n");
    std::lock_guard<std::mutex> lock(gLogMutex);
    wchar_t path[MAX_PATH]{};
    if (!openLogPath(path, MAX_PATH))
        return;
    DWORD mode = OPEN_ALWAYS;
    HANDLE probe = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                               nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (probe != INVALID_HANDLE_VALUE) {
        LARGE_INTEGER size{};
        if (GetFileSizeEx(probe, &size) && size.QuadPart > 2LL * 1024 * 1024)
            mode = CREATE_ALWAYS;
        CloseHandle(probe);
    }
    HANDLE file = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE,
                              nullptr, mode, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return;
    SYSTEMTIME st{};
    GetLocalTime(&st);
    char line[1024]{};
    int len = std::snprintf(line, sizeof(line), "[%04u-%02u-%02u %02u:%02u:%02u.%03u] %s\r\n",
                            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond,
                            st.wMilliseconds, msg);
    if (len > 0) {
        DWORD written = 0;
        WriteFile(file, line, static_cast<DWORD>(std::min<int>(len, sizeof(line) - 1)),
                  &written, nullptr);
    }
    CloseHandle(file);
}

bool standaloneInvokeNative(uint64_t hash, const uint64_t *args, size_t n, uint64_t *out) {
    if (n > 32u || (n > 0u && !args))
        return false;
    NativeHandlerFn handler = nullptr;
    for (size_t i = 0; i < kRetailNatives.size(); ++i) {
        if (kRetailNatives[i].hash == hash) {
            handler = gVerifiedNatives[i].load(std::memory_order_acquire);
            break;
        }
    }
    if (!handler)
        return false;
    alignas(32) uint64_t argBuf[32]{};
    alignas(32) uint64_t retBuf[16]{};
    for (size_t i = 0; i < n; ++i)
        argBuf[i] = args[i];
    TitleNativeContext ctx{argBuf, retBuf, static_cast<int32_t>(n), 4u};
    handler(&ctx);
    if (out) {
        out[0] = retBuf[0];
        out[1] = retBuf[1];
    }
    return true;
}

void standaloneStartAsync(HMODULE self) {
    gStopRequested.store(false, std::memory_order_release);
    HANDLE thread = CreateThread(nullptr, 0, bootstrapThread, self, 0, nullptr);
    if (thread) {
        HANDLE prev = gBootThread.exchange(thread, std::memory_order_acq_rel);
        if (prev)
            CloseHandle(prev);
    }
}

void standaloneShutdown() {
    gStopRequested.store(true, std::memory_order_release);
    const bool wasActive = gStandaloneActive.exchange(false, std::memory_order_acq_rel);
    if (wasActive || gAttached.load(std::memory_order_acquire)) {
        const bool wasAttached = gAttached.exchange(false, std::memory_order_acq_rel);
        releaseCompanionRuntime(wasAttached);
    }
    HANDLE thread = gBootThread.exchange(nullptr, std::memory_order_acq_rel);
    if (thread) {
        WaitForSingleObject(thread, 1500);
        CloseHandle(thread);
    }
}
