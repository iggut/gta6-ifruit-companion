// SPDX-License-Identifier: GPL-3.0-or-later
// Pure retail 1.0.2.1 standalone host validation, coexistence policy, and
// Win32 standalone bootstrap declarations.
#pragma once

#include <array>
#include <atomic>
#include <cctype>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <string_view>

namespace ifruit::standalone {

inline constexpr std::string_view kRetailBuild = "1.0.2.1";
inline constexpr uint32_t kRetailTimestamp = 0x6AF783D4u;
inline constexpr uint32_t kRetailImageSize = 184995840u; // 0x0B06D000
inline constexpr uint32_t kScriptTickRva = 0x03DE2550u;
inline constexpr size_t kNativeStubCompareWindow = 96u;
inline constexpr uint64_t kPauseStateFlagsHash = 0x720E1FEEB8C2F549ULL;

inline constexpr std::array<uint8_t, 19> kScriptTickPrologue = {
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57,
    0x55, 0x53, 0x48, 0x81, 0xEC, 0xD8, 0x04, 0x00, 0x00,
};

struct NativeEntry {
    uint64_t hash;
    uint32_t rva;
};

// Verified against natives.1.0.2.1.json for retail GTA VI 1.0.2.1.
inline constexpr std::array<NativeEntry, 16> kRetailNatives = {{
    {0x6F9A64F38E2B40A7ULL, 0x03CCE040u}, // DLC::GET_IS_LOADING_SCREEN_ACTIVE
    {0x0430B50DC8065BD9ULL, 0x03CD48C0u}, // CAMERA::IS_SCREEN_FADED_IN
    {0x6471F11FF69D8A77ULL, 0x04504480u}, // PLAYER::PLAYER_PED_ID
    {0xC8FCA87ACD4A3FA2ULL, 0x04C12660u}, // MOBILE::_CAN_PED_USE_MOBILE_PHONE
    {0x6F1311684178A291ULL, 0x04C12590u}, // MOBILE::_CAN_PED_ENTER_MOBILE_PHONE_STATE
    {0x045C4FA1175DA798ULL, 0x04BD5E70u}, // PAD::SET_CONTROL_VALUE_NEXT_FRAME
    {0xA0567FFC02A30D36ULL, 0x04C135F0u}, // MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED
    {0xE2DA35F466854298ULL, 0x04BF5E90u}, // PED::IS_PED_IN_ANY_VEHICLE
    {0x6C660BB25792A0F9ULL, 0x03C09D00u}, // ENTITY::GET_ENTITY_COORDS
    {0x3954A11BDFD4E440ULL, 0x044C0DE0u}, // MAP::IS_WAYPOINT_ACTIVE
    {0x3C0878C4D64CF2F8ULL, 0x044BE440u}, // MAP::_GET_WAYPOINT_COORDS
    {0x91D0AAF83DCF226AULL, 0x03C09ED0u}, // ENTITY::GET_ENTITY_HEADING
    {0xE5D157829F6B52FEULL, 0x04BF5050u}, // PED::GET_VEHICLE_PED_IS_USING
    {0x5ACC207E04945AEFULL, 0x03C0A900u}, // ENTITY::GET_ENTITY_SPEED
    {0xF863094301664992ULL, 0x04BC94F0u}, // PAD::DISABLE_CONTROL_ACTION
    {0x720E1FEEB8C2F549ULL, 0x03E86BE0u}, // MISC::_GET_PAUSE_STATE_FLAGS
}};

inline uint16_t readLe16(const uint8_t *p) noexcept {
    return static_cast<uint16_t>(p[0]) | (static_cast<uint16_t>(p[1]) << 8);
}

inline uint32_t readLe32(const uint8_t *p) noexcept {
    return static_cast<uint32_t>(p[0]) | (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) | (static_cast<uint32_t>(p[3]) << 24);
}

inline uint64_t readLe64(const uint8_t *p) noexcept {
    uint64_t v = 0;
    for (size_t i = 0; i < 8; ++i)
        v |= static_cast<uint64_t>(p[i]) << (i * 8);
    return v;
}

inline bool eqIgnoreCaseAscii(std::string_view a, std::string_view b) noexcept {
    if (a.size() != b.size())
        return false;
    for (size_t i = 0; i < a.size(); ++i) {
        if (std::tolower(static_cast<unsigned char>(a[i])) !=
            std::tolower(static_cast<unsigned char>(b[i])))
            return false;
    }
    return true;
}

inline bool validateRetailPeHeader(const uint8_t *hdr, size_t len) noexcept {
    if (!hdr || len < 0x40)
        return false;
    if (hdr[0] != 'M' || hdr[1] != 'Z')
        return false;
    const uint32_t peOff = readLe32(hdr + 0x3C);
    // Need PE signature (4) + COFF header (20) + PE32+ SizeOfImage up to +0x3C (60).
    constexpr size_t kMinAfterPe = 4u + 20u + 0x3Cu;
    if (peOff > len || len - peOff < kMinAfterPe)
        return false;
    const uint8_t *pe = hdr + peOff;
    if (pe[0] != 'P' || pe[1] != 'E' || pe[2] != 0 || pe[3] != 0)
        return false;
    const uint8_t *coff = pe + 4;
    const uint16_t machine = readLe16(coff);
    const uint32_t timestamp = readLe32(coff + 4);
    const uint16_t optSize = readLe16(coff + 16);
    if (machine != 0x8664u || timestamp != kRetailTimestamp || optSize < 0x3Cu)
        return false;
    const uint8_t *opt = coff + 20;
    const uint16_t magic = readLe16(opt);
    const uint32_t sizeOfImage = readLe32(opt + 0x38);
    return magic == 0x20Bu && sizeOfImage == kRetailImageSize;
}

inline bool shouldRunStandalone(bool isVersionProxy, bool viseCoreLoaded, bool viseCoreOnDisk,
                                std::string_view exeName) noexcept {
    if (!isVersionProxy || viseCoreLoaded || viseCoreOnDisk)
        return false;
    // Explicitly refuse unsupported runners (including victory.exe).
    return eqIgnoreCaseAscii(exeName, "vodka.exe") ||
           eqIgnoreCaseAscii(exeName, "victory-amd.exe") ||
           eqIgnoreCaseAscii(exeName, "suspect-native.exe");
}

using ReadMemoryFn = bool (*)(uintptr_t addr, uint8_t *out, size_t len, void *ctx) noexcept;

inline bool verifyNativeStubBytes(const uint8_t *entry, size_t entryLen, ReadMemoryFn readAt,
                                  void *ctx, uint64_t entryAddr, uint64_t imageBase,
                                  uint64_t imageSize, uint64_t expectedHash) noexcept {
    if (!entry || !readAt || imageSize == 0 || expectedHash == 0)
        return false;
    const uint64_t imageEnd = imageBase + imageSize;
    if (imageEnd < imageBase || entryAddr < imageBase || entryAddr >= imageEnd)
        return false;

    const size_t cmpLimit = entryLen < kNativeStubCompareWindow ? entryLen : kNativeStubCompareWindow;
    size_t cmpPos = 0;
    bool foundCmp = false;
    for (size_t i = 0; i + 4u <= cmpLimit; ++i) {
        if (entry[i] == 0x83u && entry[i + 1u] == 0x79u &&
            entry[i + 2u] == 0x10u && entry[i + 3u] == 0x00u) {
            cmpPos = i + 4u;
            foundCmp = true;
            break;
        }
    }
    if (!foundCmp)
        return false;

    size_t jumpEnd = 0;
    int32_t disp = 0;
    const size_t jumpLimit = cmpPos + 12u < entryLen ? cmpPos + 12u : entryLen;
    for (size_t i = cmpPos; i < jumpLimit && i + 2u <= entryLen; ++i) {
        if (entry[i] == 0x78u) {
            disp = static_cast<int8_t>(entry[i + 1u]);
            jumpEnd = i + 2u;
            break;
        }
        if (i + 6u <= entryLen && entry[i] == 0x0Fu && entry[i + 1u] == 0x88u) {
            disp = static_cast<int32_t>(readLe32(entry + i + 2u));
            jumpEnd = i + 6u;
            break;
        }
    }
    if (jumpEnd == 0)
        return false;

    const uint64_t jumpBase = entryAddr + jumpEnd;
    if (jumpBase < entryAddr || jumpBase > imageEnd)
        return false;
    const uint64_t dist = static_cast<uint64_t>(
        disp < 0 ? -static_cast<int64_t>(disp) : static_cast<int64_t>(disp));
    if (disp < 0 ? dist > jumpBase - imageBase : dist >= imageEnd - jumpBase)
        return false;
    const uint64_t targetAddr = disp < 0 ? jumpBase - dist : jumpBase + dist;

    const uint64_t avail64 = imageEnd - targetAddr;
    const size_t avail = avail64 < 24u ? static_cast<size_t>(avail64) : 24u;
    if (avail < 10u)
        return false;

    uint8_t block[24]{};
    if (!readAt(static_cast<uintptr_t>(targetAddr), block, avail, ctx))
        return false;
    for (size_t i = 0; i + 10u <= avail; ++i) {
        if ((block[i] == 0x48u || block[i] == 0x49u) &&
            block[i + 1u] >= 0xB8u && block[i + 1u] <= 0xBFu) {
            const uint64_t imm = readLe64(block + i + 2u);
            if (imm == expectedHash)
                return true;
        }
    }
    return false;
}

struct TickGate {
    uint64_t intervalMs;
    std::atomic<uint64_t> lastTickMs{0};
    std::atomic_flag busy = ATOMIC_FLAG_INIT;

    explicit constexpr TickGate(uint64_t interval = 16u) noexcept : intervalMs(interval) {}

    bool tryEnter(uint64_t nowMs) noexcept {
        if (busy.test_and_set(std::memory_order_acquire))
            return false;
        const uint64_t prev = lastTickMs.load(std::memory_order_relaxed);
        if (prev != 0u && nowMs >= prev && (nowMs - prev) < intervalMs) {
            busy.clear(std::memory_order_release);
            return false;
        }
        return true;
    }

    void leave(uint64_t nowMs) noexcept {
        lastTickMs.store(nowMs, std::memory_order_relaxed);
        busy.clear(std::memory_order_release);
    }
};

} // namespace ifruit::standalone

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>

struct vise_host_api_v1;

// Shared internal hooks between plugin.cpp, standalone_host.cpp, and version_proxy.cpp.
void standaloneLog(const char *msg);
bool standaloneInvokeNative(uint64_t hash, const uint64_t *args, size_t n, uint64_t *out);
void standaloneStartAsync(HMODULE self);
void standaloneShutdown();

// Provided by plugin.cpp.
bool tryClaimStandaloneMode();
bool isViseActive();
bool ensureMinHookInit();
void initHostProcessName();
void runCompanionTick(bool menu, const vise_host_api_v1 *h);
void releaseCompanionRuntime(bool attached);
#endif
