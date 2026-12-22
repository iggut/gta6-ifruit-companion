// SPDX-License-Identifier: GPL-3.0-or-later
// Original Vodka/VISE plugin keeping GTA VI in 3rd-person view while the
// iFruit Companion viewer is connected (mirroring the PengVIn native mod).
//
// Hooks retail GTA VI 1.0.2.1 (verified strictly by byte signature before patching):
//   +0x020b9640: ViewContext phone 1P request updater
//   +0x043f71a0: camItemInteractionCondition::Evaluate (handheld close-up camera)
//
// Reads `Local\iFruitCompanionFrame` shared memory published by vodka-fruitbowl.exe.
// Maintains a stow latch so disconnecting the stream during stow/lock never snaps to 1P.

#include <windows.h>
#include <psapi.h>
#include <tlhelp32.h>

#include <algorithm>
#include <atomic>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <malloc.h>
#include <mutex>
#include <string>
#include <vector>

namespace {

constexpr uint32_t kExpectedStamp = 0x6AF783D4u;
constexpr uint32_t kExpectedImageSize = 0x0B06D000u;

constexpr size_t kPhoneCamRva = 0x020B9640u;
constexpr uint8_t kPhoneCamPrologue[13] = {
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0xC6, 0x81, 0xED, 0x00, 0x00, 0x00, 0x00,
};
constexpr size_t kPhoneCamTailRva = 0x020B96B0u;
constexpr uint8_t kPhoneCamTail[33] = {
    0xF6, 0x80, 0x1F, 0x05, 0x00, 0x00, 0x01, 0x74, 0xDB, 0xB0, 0x01, 0x88, 0x86, 0xD6, 0x00,
    0x00, 0x00, 0xC7, 0x86, 0xA4, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x88, 0x86, 0xED,
    0x00, 0x00, 0x00,
};
constexpr size_t kPhoneCamMinSize = 0x020B96D5u;
constexpr size_t kPhoneCamSteal = 6; // push rsi; push rdi; sub rsp, 0x28

constexpr size_t kViewCtxTargetState = 0xA4u;
constexpr size_t kViewCtxPhoneRequest = 0xD6u;
constexpr size_t kViewCtxPhoneUp = 0xEDu;

constexpr size_t kItemCamCondRva = 0x043F71A0u;
constexpr uint8_t kItemCamCondPrologue[13] = {
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xD0,
};
constexpr size_t kItemCamCondTailRva = 0x043F7291u;
constexpr uint8_t kItemCamCondTail[18] = {
    0x80, 0x7E, 0x18, 0x01, 0x0F, 0x85, 0x67, 0xFF, 0xFF, 0xFF, 0x48, 0x89, 0xF9, 0xE8, 0xCD, 0xA6,
    0x15, 0xFC,
};
constexpr size_t kItemCamCondMinSize = 0x043F72B0u;
constexpr size_t kItemCamCondSteal = 5; // push r14; push rsi; push rdi; push rbp
constexpr size_t kItemCamCondFieldsOff = 0x14u;

constexpr uint32_t kShmMagic = 0x49465231u; // "IFR1"

struct SharedFrameHeader {
    uint32_t magic;
    uint32_t _pad0;
    uint64_t seq;
    uint32_t asi_clients;
    uint32_t asi_unlocked;
    uint32_t asi_viewfinder;
    uint32_t phone_visible;
    uint32_t width;
    uint32_t height;
    uint32_t jpeg_len;
    uint32_t _pad1;
};

std::wstring g_log_path;
std::mutex g_log_mutex;

std::atomic<uintptr_t> g_orig_phone_cam{0};
std::atomic<uintptr_t> g_orig_item_cam_cond{0};
std::atomic<const SharedFrameHeader*> g_shm{nullptr};
std::atomic<uint64_t> g_last_shm_try_ms{0};

std::atomic<bool> g_suppress_latch{false};
std::atomic<uint64_t> g_suppress_until_ms{0};
std::atomic<bool> g_last_visible{false};
std::atomic<uint32_t> g_view_suppressed_logs{0};
std::atomic<uint32_t> g_item_suppressed_logs{0};

void log_msg(const char* fmt, ...) {
    if (g_log_path.empty()) return;
    char body[512];
    va_list ap;
    va_start(ap, fmt);
    std::vsnprintf(body, sizeof(body), fmt, ap);
    va_end(ap);

    std::lock_guard<std::mutex> lock(g_log_mutex);
    HANDLE f = CreateFileW(g_log_path.c_str(), FILE_APPEND_DATA,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return;
    SYSTEMTIME st{};
    GetLocalTime(&st);
    char line[600];
    int n = std::snprintf(line, sizeof(line), "%02u:%02u:%02u.%03u %s\r\n",
                          st.wHour, st.wMinute, st.wSecond, st.wMilliseconds, body);
    DWORD written = 0;
    if (n > 0) WriteFile(f, line, static_cast<DWORD>(n), &written, nullptr);
    CloseHandle(f);
}

inline uint64_t now_ms() {
    return GetTickCount64();
}

bool read_mem(uintptr_t addr, void* dst, size_t len) {
    SIZE_T got = 0;
    return ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<const void*>(addr),
                             dst, len, &got) && got == len;
}

const SharedFrameHeader* try_get_shm() {
    const SharedFrameHeader* cur = g_shm.load(std::memory_order_acquire);
    if (cur != nullptr) return cur;

    const uint64_t t = now_ms();
    const uint64_t last = g_last_shm_try_ms.load(std::memory_order_relaxed);
    if (last != 0 && (t - last) < 500) return nullptr;
    g_last_shm_try_ms.store(t, std::memory_order_relaxed);

    HANDLE hmap = OpenFileMappingA(FILE_MAP_READ, FALSE, "Local\\iFruitCompanionFrame");
    if (!hmap) return nullptr;
    void* view = MapViewOfFile(hmap, FILE_MAP_READ, 0, 0, sizeof(SharedFrameHeader));
    CloseHandle(hmap);
    if (!view) return nullptr;

    auto* hdr = reinterpret_cast<const SharedFrameHeader*>(view);
    if (hdr->magic != kShmMagic) {
        UnmapViewOfFile(view);
        return nullptr;
    }
    const SharedFrameHeader* expected = nullptr;
    if (g_shm.compare_exchange_strong(expected, hdr, std::memory_order_release)) {
        log_msg("mapped Local\\iFruitCompanionFrame at %p (magic=%08x)", view, hdr->magic);
        return hdr;
    }
    UnmapViewOfFile(view);
    return expected;
}

bool should_suppress_3p(bool* out_visible) {
    const SharedFrameHeader* hdr = try_get_shm();
    if (!hdr || hdr->magic != kShmMagic) {
        if (out_visible) *out_visible = false;
        return false;
    }
    const uint32_t clients = __atomic_load_n(&hdr->asi_clients, __ATOMIC_RELAXED);
    const uint32_t viewfinder = __atomic_load_n(&hdr->asi_viewfinder, __ATOMIC_RELAXED);
    const bool visible = __atomic_load_n(&hdr->phone_visible, __ATOMIC_RELAXED) != 0;
    const bool was_visible = g_last_visible.exchange(visible, std::memory_order_relaxed);
    if (out_visible) *out_visible = visible;

    const uint64_t t = now_ms();
    if (visible && clients > 0) {
        g_suppress_latch.store(true, std::memory_order_relaxed);
        g_suppress_until_ms.store(t + 2500, std::memory_order_relaxed);
    } else if (!visible && was_visible) {
        g_suppress_latch.store(false, std::memory_order_relaxed);
        g_suppress_until_ms.store(t + 450, std::memory_order_relaxed);
    } else if (!visible && clients == 0) {
        g_suppress_latch.store(false, std::memory_order_relaxed);
    }

    if (viewfinder != 0) return false;
    return clients > 0
        || (g_suppress_latch.load(std::memory_order_relaxed) && visible)
        || t < g_suppress_until_ms.load(std::memory_order_relaxed);
}

struct PeInfo {
    uint32_t stamp = 0;
    uint32_t image_size = 0;
};

bool parse_pe(uintptr_t base, PeInfo& out) {
    uint8_t head[0x400];
    if (!read_mem(base, head, sizeof(head))) return false;
    if (head[0] != 'M' || head[1] != 'Z') return false;
    uint32_t pe_off = 0;
    std::memcpy(&pe_off, head + 0x3C, 4);
    if (pe_off + 0x108 > sizeof(head) || std::memcmp(head + pe_off, "PE\0\0", 4) != 0) return false;
    const uint8_t* coff = head + pe_off + 4;
    std::memcpy(&out.stamp, coff + 4, 4);
    const uint8_t* opt = coff + 20;
    uint16_t magic = 0;
    std::memcpy(&magic, opt, 2);
    if (magic != 0x20B) return false;
    std::memcpy(&out.image_size, opt + 56, 4);
    return true;
}

bool find_title(uintptr_t& out_base, size_t& out_size) {
    // Prefer ViceHook.dll's getGameBase() if already loaded.
    if (HMODULE vh = GetModuleHandleW(L"ViceHook.dll")) {
        using GetGameBaseFn = uintptr_t (*)();
        if (auto fn = reinterpret_cast<GetGameBaseFn>(
                reinterpret_cast<void*>(GetProcAddress(vh, "getGameBase")))) {
            uintptr_t b = fn();
            PeInfo pe{};
            if (b != 0 && parse_pe(b, pe) && pe.stamp == kExpectedStamp && pe.image_size == kExpectedImageSize) {
                out_base = b;
                out_size = pe.image_size;
                return true;
            }
        }
    }

    // Fallback: EnumProcessModules.
    HMODULE mods[2048];
    DWORD needed = 0;
    if (EnumProcessModules(GetCurrentProcess(), mods, sizeof(mods), &needed)) {
        const size_t count = std::min<size_t>(needed / sizeof(HMODULE), 2048);
        for (size_t i = 0; i < count; ++i) {
            MODULEINFO mi{};
            if (!GetModuleInformation(GetCurrentProcess(), mods[i], &mi, sizeof(mi))) continue;
            if (mi.SizeOfImage < kItemCamCondMinSize) continue;
            PeInfo pe{};
            const auto b = reinterpret_cast<uintptr_t>(mods[i]);
            if (parse_pe(b, pe) && pe.stamp == kExpectedStamp && pe.image_size == kExpectedImageSize) {
                out_base = b;
                out_size = pe.image_size;
                return true;
            }
        }
    }

    // Fallback: VirtualQuery for images hidden from the module list.
    SYSTEM_INFO si{};
    GetSystemInfo(&si);
    auto at = reinterpret_cast<uintptr_t>(si.lpMinimumApplicationAddress);
    const auto hi = reinterpret_cast<uintptr_t>(si.lpMaximumApplicationAddress);
    for (int i = 0; at < hi && i < 400000; ++i) {
        MEMORY_BASIC_INFORMATION mbi{};
        if (!VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof(mbi)) || mbi.RegionSize == 0) break;
        const auto start = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
        PeInfo pe{};
        if (mbi.State == MEM_COMMIT && mbi.Type == MEM_IMAGE &&
            reinterpret_cast<uintptr_t>(mbi.AllocationBase) == start &&
            parse_pe(start, pe) && pe.stamp == kExpectedStamp && pe.image_size == kExpectedImageSize) {
            out_base = start;
            out_size = pe.image_size;
            return true;
        }
        const auto next = start + mbi.RegionSize;
        if (next <= at) break;
        at = next;
    }
    return false;
}

bool verify_sites(uintptr_t base, size_t size) {
    if (size < kPhoneCamMinSize || size < kItemCamCondMinSize) {
        log_msg("image too small: %zx", size);
        return false;
    }
    uint8_t p1[sizeof(kPhoneCamPrologue)], t1[sizeof(kPhoneCamTail)];
    uint8_t p2[sizeof(kItemCamCondPrologue)], t2[sizeof(kItemCamCondTail)];
    if (!read_mem(base + kPhoneCamRva, p1, sizeof(p1)) ||
        !read_mem(base + kPhoneCamTailRva, t1, sizeof(t1)) ||
        std::memcmp(p1, kPhoneCamPrologue, sizeof(p1)) != 0 ||
        std::memcmp(t1, kPhoneCamTail, sizeof(t1)) != 0) {
        log_msg("byte check failed at +0x%zx", kPhoneCamRva);
        return false;
    }
    if (!read_mem(base + kItemCamCondRva, p2, sizeof(p2)) ||
        !read_mem(base + kItemCamCondTailRva, t2, sizeof(t2)) ||
        std::memcmp(p2, kItemCamCondPrologue, sizeof(p2)) != 0 ||
        std::memcmp(t2, kItemCamCondTail, sizeof(t2)) != 0) {
        log_msg("byte check failed at +0x%zx", kItemCamCondRva);
        return false;
    }
    return true;
}

uint8_t* alloc_near_page(uintptr_t base, size_t size) {
    constexpr size_t kGran = 0x10000u;
    if (size >= (1u << 30)) return nullptr;
    const uintptr_t above = (base + size + kGran - 1) / kGran * kGran;
    for (size_t k = 0; k < (1u << 14); ++k) {
        const uintptr_t hints[2] = {
            base >= (k + 1) * kGran ? base - (k + 1) * kGran : 0,
            above + k * kGran,
        };
        for (uintptr_t hint : hints) {
            if (!hint) continue;
            void* p = VirtualAlloc(reinterpret_cast<void*>(hint), 4096,
                                   MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            if (p) return static_cast<uint8_t*>(p);
        }
    }
    return nullptr;
}

template <class F>
bool with_others_stopped(uintptr_t start, size_t len, F fn) {
    const DWORD me = GetCurrentThreadId();
    const DWORD pid = GetCurrentProcessId();
    std::vector<DWORD> ids;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snap == INVALID_HANDLE_VALUE) return false;
    THREADENTRY32 te{};
    te.dwSize = sizeof(te);
    for (BOOL ok = Thread32First(snap, &te); ok; ok = Thread32Next(snap, &te)) {
        if (te.th32OwnerProcessID == pid && te.th32ThreadID != me) {
            ids.push_back(te.th32ThreadID);
        }
    }
    CloseHandle(snap);

    auto* ctx = static_cast<CONTEXT*>(_aligned_malloc(sizeof(CONTEXT), 16));
    if (!ctx) return false;
    std::vector<HANDLE> stopped;
    stopped.reserve(ids.size());
    bool done = false;

    for (int attempt = 0; attempt < 200 && !done; ++attempt) {
        bool inside = false;
        for (DWORD tid : ids) {
            HANDLE th = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, FALSE, tid);
            if (!th) continue;
            if (SuspendThread(th) == static_cast<DWORD>(-1)) {
                CloseHandle(th);
                continue;
            }
            stopped.push_back(th);
            std::memset(ctx, 0, sizeof(CONTEXT));
            ctx->ContextFlags = CONTEXT_CONTROL;
            if (GetThreadContext(th, ctx)) {
                const auto rip = static_cast<uintptr_t>(ctx->Rip);
                if (rip >= start && rip < start + len) inside = true;
            }
        }
        if (!inside) {
            fn();
            done = true;
        }
        for (HANDLE th : stopped) {
            ResumeThread(th);
            CloseHandle(th);
        }
        stopped.clear();
        if (!done) Sleep(1);
    }
    _aligned_free(ctx);
    return done;
}

void write_abs_jmp(uint8_t* dst, uintptr_t target) {
    // mov rax, imm64; jmp rax (Wait: clobbers rax only at relay/trampoline entry — safe if we use jmp [rip+0])
    dst[0] = 0xFF;
    dst[1] = 0x25;
    dst[2] = 0x00;
    dst[3] = 0x00;
    dst[4] = 0x00;
    dst[5] = 0x00;
    std::memcpy(dst + 6, &target, 8);
}

bool install_inline_hook(uintptr_t site, const uint8_t* stolen, size_t steal_len,
                         uintptr_t detour, uint8_t* page, size_t& page_off,
                         uint64_t* out_orig_slot) {
    if (steal_len < 5 || page_off + 64 > 4096) return false;

    // 1. Trampoline: stolen bytes + indirect abs jmp back to site + steal_len.
    uint8_t* tramp = page + page_off;
    page_off += 32;
    std::memcpy(tramp, stolen, steal_len);
    write_abs_jmp(tramp + steal_len, site + steal_len);

    // 2. Near relay: indirect abs jmp to detour (keeps site patch to a 5-byte rel32 jmp).
    uint8_t* relay = page + page_off;
    page_off += 16;
    write_abs_jmp(relay, detour);

    const intptr_t rel = reinterpret_cast<intptr_t>(relay) - static_cast<intptr_t>(site + 5);
    if (rel < INT32_MIN || rel > INT32_MAX) {
        log_msg("relay out of rel32 range for %p", reinterpret_cast<void*>(site));
        return false;
    }

    // Publish trampoline BEFORE patching site so concurrent callers never jump to null.
    __atomic_store_n(out_orig_slot, reinterpret_cast<uint64_t>(tramp), __ATOMIC_RELEASE);

    uint8_t patch[16];
    std::memset(patch, 0x90, steal_len);
    patch[0] = 0xE9;
    const auto rel32 = static_cast<int32_t>(rel);
    std::memcpy(patch + 1, &rel32, 4);

    DWORD old_prot = 0;
    if (!VirtualProtect(reinterpret_cast<void*>(site), steal_len, PAGE_EXECUTE_READWRITE, &old_prot)) {
        log_msg("VirtualProtect failed at %p (err=%lu)", reinterpret_cast<void*>(site), GetLastError());
        return false;
    }
    const bool ok = with_others_stopped(site, steal_len, [&]() {
        std::memcpy(reinterpret_cast<void*>(site), patch, steal_len);
        FlushInstructionCache(GetCurrentProcess(), reinterpret_cast<void*>(site), steal_len);
    });
    DWORD dummy = 0;
    VirtualProtect(reinterpret_cast<void*>(site), steal_len, old_prot, &dummy);
    return ok;
}

} // namespace

extern "C" uint64_t after_phone_cam_cpp(uintptr_t ctx, uint64_t rax) {
    if (ctx != 0 && should_suppress_3p(nullptr)) {
        uint8_t phone_up = 0;
        if (read_mem(ctx + kViewCtxPhoneUp, &phone_up, 1) && phone_up == 1) {
            *reinterpret_cast<uint8_t*>(ctx + kViewCtxPhoneRequest) = 0;
            *reinterpret_cast<int32_t*>(ctx + kViewCtxTargetState) = -1;
            *reinterpret_cast<uint8_t*>(ctx + kViewCtxPhoneUp) = 0;
            if (g_view_suppressed_logs.fetch_add(1, std::memory_order_relaxed) < 4) {
                log_msg("suppressed ViewContext phone 1P request (ctx=%p)", reinterpret_cast<void*>(ctx));
            }
        }
    }
    return rax;
}

extern "C" uint64_t after_item_cam_cond_cpp(uintptr_t cond, uint64_t rax) {
    if ((rax & 0xFFu) == 0 || cond == 0) return rax;
    bool visible = false;
    if (!should_suppress_3p(&visible) || !visible) return rax;

    uint8_t b[8]{};
    if (!read_mem(cond + kItemCamCondFieldsOff, b, sizeof(b))) return rax;
    const uint8_t include_phone = b[4];
    const uint8_t check_51f_20 = b[6];
    if (include_phone == 1 || check_51f_20 == 1) {
        if (g_item_suppressed_logs.fetch_add(1, std::memory_order_relaxed) < 4) {
            uint32_t hash = 0;
            std::memcpy(&hash, b, 4);
            log_msg("suppressed handheld phone close-up camera (hash=0x%08x, include_phone=%u, check_51f_20=%u)",
                    hash, include_phone, check_51f_20);
        }
        return 0;
    }
    return rax;
}

// Win64 ABI thunks: preserve up to 8 arguments (4 regs + 4 stack args) and exact 16-byte alignment.
extern "C" uint64_t g_orig_phone_cam_asm;
extern "C" uint64_t g_orig_item_cam_cond_asm;
uint64_t g_orig_phone_cam_asm = 0;
uint64_t g_orig_item_cam_cond_asm = 0;

extern "C" void thunk_phone_cam(void);
extern "C" void thunk_item_cam_cond(void);

__asm__(
    ".text\n"
    ".globl thunk_phone_cam\n"
    "thunk_phone_cam:\n"
    "  pushq %rbp\n"
    "  movq  %rsp, %rbp\n"
    "  pushq %rcx\n"
    "  subq  $0x48, %rsp\n"
    "  movq  0x30(%rbp), %r10\n"
    "  movq  %r10, 0x20(%rsp)\n"
    "  movq  0x38(%rbp), %r10\n"
    "  movq  %r10, 0x28(%rsp)\n"
    "  movq  0x40(%rbp), %r10\n"
    "  movq  %r10, 0x30(%rsp)\n"
    "  movq  0x48(%rbp), %r10\n"
    "  movq  %r10, 0x38(%rsp)\n"
    "  call  *g_orig_phone_cam_asm(%rip)\n"
    "  movq  -0x08(%rbp), %rcx\n"
    "  movq  %rax, %rdx\n"
    "  call  after_phone_cam_cpp\n"
    "  movq  %rbp, %rsp\n"
    "  popq  %rbp\n"
    "  ret\n"

    ".globl thunk_item_cam_cond\n"
    "thunk_item_cam_cond:\n"
    "  pushq %rbp\n"
    "  movq  %rsp, %rbp\n"
    "  pushq %rcx\n"
    "  subq  $0x48, %rsp\n"
    "  movq  0x30(%rbp), %r10\n"
    "  movq  %r10, 0x20(%rsp)\n"
    "  movq  0x38(%rbp), %r10\n"
    "  movq  %r10, 0x28(%rsp)\n"
    "  movq  0x40(%rbp), %r10\n"
    "  movq  %r10, 0x30(%rsp)\n"
    "  movq  0x48(%rbp), %r10\n"
    "  movq  %r10, 0x38(%rsp)\n"
    "  call  *g_orig_item_cam_cond_asm(%rip)\n"
    "  movq  -0x08(%rbp), %rcx\n"
    "  movq  %rax, %rdx\n"
    "  call  after_item_cam_cond_cpp\n"
    "  movq  %rbp, %rsp\n"
    "  popq  %rbp\n"
    "  ret\n"
);

namespace {

DWORD WINAPI init_thread(void*) {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    log_msg("ifruit-thirdperson: waiting for retail GTA VI 1.0.2.1 image");

    uintptr_t base = 0;
    size_t size = 0;
    for (int i = 0; i < 240; ++i) {
        if (find_title(base, size)) break;
        Sleep(500);
    }
    if (base == 0) {
        log_msg("ifruit-thirdperson: timed out waiting for GTA VI image");
        return 0;
    }
    log_msg("ifruit-thirdperson: found GTA VI 1.0.2.1 at %p (size=%zx)", reinterpret_cast<void*>(base), size);

    // Let game/VISE finish early startup patching before verifying sites.
    Sleep(1500);
    if (!verify_sites(base, size)) {
        log_msg("ifruit-thirdperson: signature mismatch; no hooks installed");
        return 0;
    }

    uint8_t* page = alloc_near_page(base, size);
    if (!page) {
        log_msg("ifruit-thirdperson: failed to allocate nearby executable page");
        return 0;
    }
    size_t page_off = 0;

    const bool ok1 = install_inline_hook(
        base + kPhoneCamRva, kPhoneCamPrologue, kPhoneCamSteal,
        reinterpret_cast<uintptr_t>(&thunk_phone_cam), page, page_off, &g_orig_phone_cam_asm);
    g_orig_phone_cam.store(g_orig_phone_cam_asm, std::memory_order_release);

    const bool ok2 = install_inline_hook(
        base + kItemCamCondRva, kItemCamCondPrologue, kItemCamCondSteal,
        reinterpret_cast<uintptr_t>(&thunk_item_cam_cond), page, page_off, &g_orig_item_cam_cond_asm);
    g_orig_item_cam_cond.store(g_orig_item_cam_cond_asm, std::memory_order_release);

    log_msg("ifruit-thirdperson: hooks installed (view_ctx=%d, item_cam=%d)", ok1 ? 1 : 0, ok2 ? 1 : 0);

    // Eagerly probe shared memory so the log confirms when vodka-fruitbowl.exe publishes it.
    for (int i = 0; i < 60; ++i) {
        if (try_get_shm() != nullptr) break;
        Sleep(1000);
    }
    return 0;
}

bool acquire_guard() {
    wchar_t name[96];
    std::swprintf(name, 96, L"Local\\IFRUIT_3P_VODKA_%lu", static_cast<unsigned long>(GetCurrentProcessId()));
    HANDLE h = CreateMutexW(nullptr, FALSE, name);
    if (h && GetLastError() == ERROR_ALREADY_EXISTS) {
        CloseHandle(h);
        return false;
    }
    static HANDLE s_guard = nullptr;
    s_guard = h;
    (void)s_guard;
    return true;
}

} // namespace

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(inst);
        if (!acquire_guard()) return TRUE;

        wchar_t path[1024]{};
        DWORD n = GetModuleFileNameW(inst, path, 1024);
        std::wstring p(path, n < 1024 ? n : 0);
        const size_t slash = p.find_last_of(L"\\/");
        g_log_path = (slash != std::wstring::npos ? p.substr(0, slash + 1) : L"") + L"ifruit-thirdperson.log";

        HANDLE t = CreateThread(nullptr, 0, init_thread, nullptr, 0, nullptr);
        if (t) CloseHandle(t);
    }
    return TRUE;
}
