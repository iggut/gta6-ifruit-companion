// SPDX-License-Identifier: GPL-3.0-or-later
#include "../standalone_host.hpp"

#include <cassert>
#include <cstdint>
#include <cstring>
#include <unordered_set>
#include <vector>

namespace {

using namespace ifruit::standalone;

std::vector<uint8_t> makePeHeader(uint16_t machine = 0x8664u,
                                  uint32_t timestamp = kRetailTimestamp,
                                  uint16_t magic = 0x20Bu,
                                  uint32_t imageSize = kRetailImageSize,
                                  uint16_t optSize = 0xF0u,
                                  uint32_t peOff = 0x80u) {
    std::vector<uint8_t> buf(4096, 0);
    buf[0] = 'M';
    buf[1] = 'Z';
    std::memcpy(buf.data() + 0x3C, &peOff, 4);
    if (peOff + 24 + 0x40 <= buf.size()) {
        buf[peOff + 0] = 'P';
        buf[peOff + 1] = 'E';
        std::memcpy(buf.data() + peOff + 4, &machine, 2);
        std::memcpy(buf.data() + peOff + 8, &timestamp, 4);
        std::memcpy(buf.data() + peOff + 20, &optSize, 2);
        std::memcpy(buf.data() + peOff + 24, &magic, 2);
        std::memcpy(buf.data() + peOff + 24 + 0x38, &imageSize, 4);
    }
    return buf;
}

struct FakeImage {
    uintptr_t base = 0x100000;
    std::vector<uint8_t> data;
};

bool readFake(uintptr_t addr, uint8_t *out, size_t len, void *ctx) noexcept {
    auto *img = static_cast<FakeImage *>(ctx);
    if (!img || addr < img->base)
        return false;
    const size_t off = addr - img->base;
    if (off > img->data.size() || len > img->data.size() - off)
        return false;
    std::memcpy(out, img->data.data() + off, len);
    return true;
}

void testPeValidation() {
    auto good = makePeHeader();
    assert(validateRetailPeHeader(good.data(), good.size()));
    assert(!validateRetailPeHeader(good.data(), 0x20));
    assert(!validateRetailPeHeader(nullptr, 4096));

    auto badTs = makePeHeader(0x8664u, 0x12345678u);
    assert(!validateRetailPeHeader(badTs.data(), badTs.size()));

    auto badSize = makePeHeader(0x8664u, kRetailTimestamp, 0x20Bu, 123456u);
    assert(!validateRetailPeHeader(badSize.data(), badSize.size()));

    auto badMachine = makePeHeader(0x014Cu);
    assert(!validateRetailPeHeader(badMachine.data(), badMachine.size()));

    auto badMagic = makePeHeader(0x8664u, kRetailTimestamp, 0x10Bu);
    assert(!validateRetailPeHeader(badMagic.data(), badMagic.size()));

    auto badOpt = makePeHeader(0x8664u, kRetailTimestamp, 0x20Bu, kRetailImageSize, 0x10u);
    assert(!validateRetailPeHeader(badOpt.data(), badOpt.size()));

    auto oobPe = makePeHeader(0x8664u, kRetailTimestamp, 0x20Bu, kRetailImageSize, 0xF0u, 0xFF0u);
    assert(!validateRetailPeHeader(oobPe.data(), oobPe.size()));
}

void testCoexistencePolicy() {
    assert(shouldRunStandalone(true, false, false, "vodka.exe"));
    assert(shouldRunStandalone(true, false, false, "Vodka.EXE"));
    assert(shouldRunStandalone(true, false, false, "victory-amd.exe"));
    assert(shouldRunStandalone(true, false, false, "suspect-native.exe"));
    assert(!shouldRunStandalone(true, false, false, "victory.exe"));
    assert(!shouldRunStandalone(true, false, false, "other.exe"));
    assert(!shouldRunStandalone(false, false, false, "vodka.exe"));
    assert(!shouldRunStandalone(true, true, false, "vodka.exe"));
    assert(!shouldRunStandalone(true, false, true, "vodka.exe"));
    assert(!shouldRunStandalone(true, true, true, "suspect-native.exe"));
}

void testNativeTable() {
    std::unordered_set<uint64_t> seen;
    for (const auto &entry : kRetailNatives) {
        assert(entry.hash != 0u);
        assert(entry.rva > 0u && entry.rva < kRetailImageSize);
        assert(seen.insert(entry.hash).second);
    }
    assert(seen.count(kPauseStateFlagsHash) == 1u);
}

void testNativeStubVerification() {
    constexpr uint64_t kHash = 0x6F9A64F38E2B40A7ULL;
    // Short js + mov rax, imm64 (48 B8).
    {
        FakeImage img;
        img.data.assign(128, 0x90);
        // cmp dword ptr [rcx+0x10], 0; js +0x20
        const uint8_t entry[] = {0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10, 0x00, 0x78, 0x20};
        std::memcpy(img.data.data(), entry, sizeof(entry));
        const size_t target = sizeof(entry) + 0x20;
        img.data[target] = 0x48;
        img.data[target + 1] = 0xB8;
        std::memcpy(img.data.data() + target + 2, &kHash, 8);
        assert(verifyNativeStubBytes(img.data.data(), 64, readFake, &img,
                                     img.base, img.base, img.data.size(), kHash));
        assert(!verifyNativeStubBytes(img.data.data(), 64, readFake, &img,
                                      img.base, img.base, img.data.size(), kHash ^ 1u));
    }
    // Near js + mov r9, imm64 (49 B9).
    {
        FakeImage img;
        img.data.assign(256, 0x90);
        const uint8_t entry[] = {0x83, 0x79, 0x10, 0x00, 0x0F, 0x88, 0x40, 0x00, 0x00, 0x00};
        std::memcpy(img.data.data(), entry, sizeof(entry));
        const size_t target = sizeof(entry) + 0x40;
        img.data[target] = 0x49;
        img.data[target + 1] = 0xB9;
        std::memcpy(img.data.data() + target + 2, &kHash, 8);
        assert(verifyNativeStubBytes(img.data.data(), 64, readFake, &img,
                                     img.base, img.base, img.data.size(), kHash));
    }
    // Out-of-bounds negative branch target must fail closed.
    {
        FakeImage img;
        img.data.assign(128, 0x90);
        const uint8_t entry[] = {0x83, 0x79, 0x10, 0x00, 0x78, 0xE0}; // -32
        std::memcpy(img.data.data(), entry, sizeof(entry));
        assert(!verifyNativeStubBytes(img.data.data(), 64, readFake, &img,
                                      img.base, img.base, img.data.size(), kHash));
    }
    // Missing compare sequence must fail closed.
    {
        FakeImage img;
        img.data.assign(128, 0x90);
        assert(!verifyNativeStubBytes(img.data.data(), 64, readFake, &img,
                                      img.base, img.base, img.data.size(), kHash));
    }
}

void testTickGate() {
    TickGate gate(16u);
    assert(gate.tryEnter(100u));
    // Reentrant entry blocked while busy.
    assert(!gate.tryEnter(200u));
    gate.leave(100u);
    // Pacing blocks before interval expires.
    assert(!gate.tryEnter(110u));
    assert(!gate.tryEnter(115u));
    // Allows entry at interval boundary.
    assert(gate.tryEnter(116u));
    gate.leave(116u);
}

} // namespace

int main() {
    testPeValidation();
    testCoexistencePolicy();
    testNativeTable();
    testNativeStubVerification();
    testTickGate();
    return 0;
}
