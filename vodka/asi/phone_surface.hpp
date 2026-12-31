// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <mutex>

// Never identify a private screen by dimensions alone. The
// renderer checks the strip through a fenced readback, then tags that exact
// resource for this opening only.
namespace phone_surface {
constexpr unsigned width = 512, height = 1056, pitch = width * 4;
// At source row 380 the setup artwork (android_setup.svg) crosses the
// phone outline twice and the upload arrow once. Check all three colors and
// the negative space between strokes. A modified or scaled UI fails closed.
constexpr unsigned probeRow = 392;
inline bool matches(const uint8_t *row) {
    auto near = [row](int x, int r, int g, int b) {
        const auto p = row + x * 4;
        auto close = [](int a, int b) { return a >= b - 6 && a <= b + 6; };
        return close(p[0], r) && close(p[1], g) && close(p[2], b);
    };
    if (!near(24, 16, 42, 43) || !near(488, 16, 42, 43)) return false;
    for (auto x : {182, 256, 330})
        if (!near(x, 140, 237, 194)) return false;
    for (auto x : {49, 128, 173, 191, 247, 265, 321, 339, 384, 462})
        if (!near(x, 32, 68, 69)) return false;
    return true;
}
inline void fill(uint8_t *dst, const uint8_t *src) {
    // Nearest-center 1024 -> 1056 repeats source row 16 of every
    // 32-row block. Copy long runs into write-combined upload memory
    // without ever reading it back or issuing 1056 small copies.
    static_assert(height == 32 * 33);
    for (unsigned block = 0; block < 32; ++block) {
        std::memcpy(dst, src, 17 * pitch);
        std::memcpy(dst + 17 * pitch, src + 16 * pitch, 16 * pitch);
        src += 32 * pitch;
        dst += 33 * pitch;
    }
}

// Admit private draws before the script queues its neutral underlay.
// A recorded list still latches the newest revision at submission. Two
// unfinished uploads are enough for overlap. Never block a game queue.
struct DrawBudget {
    uint64_t lastPaint{}, lastChange{}, revision{};

    bool due(uint64_t now, uint64_t latest, unsigned pending, unsigned inFlight, bool idle = false) {
        if (!latest) return true; // Let the renderer clear a revoked picture.
        if (latest != revision) {
            revision = latest;
            lastChange = now;
            // Stop can leave the tile open. Queue the neutral underlay
            // immediately, even when both regular uploads are occupied.
            // Slot selection still requires completed GPU fences.
            if (idle) {
                lastPaint = now;
                return true;
            }
        }
        // Refresh periodically even if a list was abandoned or the game
        // stopped sampling the target. Stay inside the 250 ms watchdog.
        if (lastPaint && now - lastPaint < 80) {
            if (pending + inFlight >= 2) return false;
            if (now - lastChange >= 120) return false;
        }
        lastPaint = now;
        return true;
    }
};

// The worker borrows a slot only while it is neither reserved by a
// command list nor in GPU use. The renderer skips staging slots instead
// of waiting for the copy. It still checks the current revision at latch.
template <typename Slot, typename Owner, typename Latest>
inline bool stage(std::unique_lock<std::mutex> &lock, Slot &slot,
                  uint64_t generation, Owner owner, Latest latest) {
    if (!slot.mapped || slot.generation != generation || !slot.available()) return false;
    slot.staging = true;
    lock.unlock();
    auto revision = latest(slot.revision);
    lock.lock();
    slot.staging = false;
    slot.revision = owner() == generation ? revision : 0;
    return true;
}

// The command list references upload storage, not its CPU contents. Select
// a revision only when that list is about to execute. A revoked owner must
// not leave a previous generation's pixels in the pending copy.
template <typename Owner, typename Latest>
inline uint64_t latch(uint8_t *dst, uint64_t generation, uint64_t previous,
                      Owner owner, Latest latest) {
    if (generation && owner() == generation) {
        auto current = latest(previous);
        if (current && owner() == generation) return current;
    }
    std::memset(dst, 0, pitch * height);
    return 0;
}
} // namespace phone_surface
