// SPDX-License-Identifier: GPL-3.0-or-later
// Host-side lifecycle tests using the pinned public VISE ABI. No game required.
#include "../android_tile.hpp"
#include <cassert>
#include <cstring>

namespace {
constexpr unsigned app = 42;
constexpr int home = 7, screen = 8;
struct {
    unsigned opens, closes, setup, uploads, draws, releases, freed, restores;
    uint32_t overlay, pressed;
    bool phone_cancel, pause;
    bool launch, call, original_slot, fail_upload, fail_restore, busy, missing, unsupported;
    bool unavailable, fail_free;
    uint64_t revision = 1;
    int current = home, drawing;
} sim;

vise_status_t native(void *, uint64_t hash, vise_native_ctx_v1 *ctx) {
    using namespace vise::natives;
    auto &value = ctx->returns[0];
    ctx->return_count = 4;
    switch (hash) {
    case PLAYER::PLAYER_PED_ID: value = 1; break;
    case ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND: value = !sim.missing ? 2 : 0; break;
    case ENTITY::_GET_ENTITY_ATTACHED_TO_PED_LEFT_HAND: value = 0; break;
    case ENTITY::GET_ENTITY_MODEL:
    case MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED: value = 123; break;
    case ENTITY::DOES_ENTITY_EXIST: value = !sim.missing; break;
    case HUD::GET_DEFAULT_SCRIPT_RENDERTARGET_RENDER_ID: value = 0; break;
    case HUD::_GET_ENTITY_RENDER_TARGET_ID:
        assert(ctx->arg_count == 3 && ctx->args[0] == 2 && ctx->args[2] == 0);
        value = sim.original_slot ? home : sim.current;
        break;
    case GRAPHICS::_ALLOCATE_RENDER_TARGET:
        assert(ctx->args[0] == 512 && ctx->args[1] == 1056);
        value = screen;
        break;
    case GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY:
        assert(ctx->arg_count == 4 && ctx->args[0] == 2 && ctx->args[2] == 0);
        if (sim.fail_restore && ctx->args[3] == home) return VISE_ERR_UNAVAILABLE;
        sim.current = static_cast<int>(ctx->args[3]);
        if (sim.current == home) ++sim.restores;
        value = 1;
        break;
    case HUD::SET_TEXT_RENDER_ID:
        sim.drawing = static_cast<int>(ctx->args[0]);
        break;
    case GRAPHICS::_DRAW_SCRIPT_SPRITE_WITH_UV:
        assert(sim.drawing == screen && ctx->arg_count == 15 && ctx->args[0] && ctx->args[1]);
        ++sim.draws;
        break;
    case GRAPHICS::_DEALLOCATE_RENDER_TARGET:
        assert(ctx->args[0] == screen && (sim.current != screen || sim.missing));
        if (sim.fail_free) return VISE_ERR_UNAVAILABLE;
        ++sim.freed;
        break;
    case PAD::IS_CONTROL_PRESSED: value = ctx->args[1] == sim.pressed; break;
    case PAD::DISABLE_CONTROL_ACTION:
        if (ctx->args[1] == 0xDD833287) sim.phone_cancel = true;
        if (ctx->args[1] == 0xD82E0BD2) sim.pause = true;
        break;
    default: assert(false);
    }
    return VISE_OK;
}

int get_ui(void *out, uint32_t size) {
    auto &ui = *static_cast<vise_gameui_api_v1 *>(out);
    assert(size == sizeof ui);
    ui.size = sim.unsupported ? offsetof(vise_gameui_api_v1, phone_overlay_set) : size;
    ui.version = VISE_GAMEUI_API_VERSION;
    ui.available = 1;
    ui.phone_app_add = [](void *, const char *, const char *label, uint64_t key, uint32_t *id) {
        assert(std::strcmp(label, "Android") == 0 && key != 0);
        *id = app;
        return VISE_ERR_UNAVAILABLE; // registered, waiting for the next home grid
    };
    ui.phone_app_poll = [](void *, uint32_t id, uint32_t *opened) {
        assert(id == app);
        *opened = sim.launch ? app : 0;
        sim.launch = false;
        return VISE_OK;
    };
    ui.picture_rgba = [](void *, const char *name, uint32_t w, uint32_t h, const uint8_t *p,
                         size_t len, uint64_t *key) {
        assert(p && len == w * h * 4);
        if (w != 128) {
            assert(w == 512 && h == 1024);
            if (sim.fail_upload) return VISE_ERR_UNAVAILABLE;
            ++sim.uploads;
        }
        *key = vise::game::joaat32(name);
        return VISE_OK;
    };
    ui.picture_release = [](void *, uint64_t key) {
        assert(key && key != vise::game::joaat32("ifruit_android_tile"));
        if (sim.busy) return VISE_ERR_UNAVAILABLE;
        ++sim.releases;
        return VISE_OK;
    };
    ui.phone_call_state = [](void *, vise_gameui_phone_call_info_t *s) {
        assert(s->size == sizeof *s);
        s->screen_registered = sim.call;
        return VISE_OK;
    };
    ui.phone_screen_state = [](void *, vise_gameui_phone_state_v1 *s) {
        assert(s->size == sizeof *s);
        if (sim.unavailable) return VISE_ERR_UNAVAILABLE;
        s->home_active = 1;
        s->overlay_token = sim.overlay;
        s->native_overlay_busy = sim.overlay != 0;
        return VISE_OK;
    };
    ui.phone_overlay_set = [](void *, uint32_t id, int32_t claim, const char *) {
        assert(id == app);
        if (sim.overlay && sim.overlay != id) {
            assert(!claim);
            return VISE_ERR_NOT_FOUND;
        }
        sim.overlay = claim ? id : 0;
        return VISE_OK;
    };
    return 1;
}

struct Fixture {
    ifruit::AndroidTile tile;
    vise_host_api_v1 host{};
    uint64_t now = 0;
    explicit Fixture(bool unsupported = false) {
        sim = {};
        sim.unsupported = unsupported;
        host.size = sizeof host;
        host.abi_major = VISE_ABI_MAJOR;
        host.abi_minor = VISE_ABI_MINOR;
        host.invoke_native = native;
        host.query_capability = [](void *, vise_str_view_t, int32_t *out) {
            *out = 1;
            return VISE_OK;
        };
        assert(!tick() && tile.id == (unsupported ? 0 : app));
        sim.launch = true;
    }
    bool tick(bool select = false, bool cancel = false, bool play = true) {
        sim.phone_cancel = sim.pause = false;
        now += 20;
        const auto active = tile.tick(&host, get_ui, now, play, select, cancel);
        assert(sim.drawing == 0);
        return active;
    }
    void detached() {
        for (int i = 0; i < 20 && !sim.freed; ++i) assert(tick());
        assert(!tick() && sim.current == home && sim.freed == 1 && sim.closes == 1);
    }
    void attach() {
        assert(tick(true) && tick(true) && sim.current == home);
        assert(tick(true) && sim.current == screen && sim.overlay == app);
        assert(sim.uploads == 1 && sim.draws == 3 && sim.opens == 1);
    }
};
} // namespace

extern "C" void report(const char *) {}
extern "C" bool android_icon(uint8_t *, size_t n) { return n == 128 * 128 * 4; }
extern "C" uint64_t android_open() { ++sim.opens; return 97; }
extern "C" void android_setup(uint64_t owner) { assert(owner == 97); ++sim.setup; }
static bool direct;
static bool due = true;
extern "C" bool android_draw_due(uint64_t owner, uint64_t, phone_surface::DrawBudget *) {
    assert(owner == 97);
    return due;
}
extern "C" bool android_direct(uint64_t owner) {
    if (!owner) direct = false;
    return direct;
}
extern "C" void android_close(uint64_t owner) { assert(owner == 97); ++sim.closes; }
extern "C" uint64_t android_frame(uint64_t owner, uint64_t previous, void *ctx, Upload upload) {
    assert(owner == 97 && sim.overlay == app);
    static const uint8_t frame[512 * 1024 * 4]{};
    if (previous == sim.revision) return previous;
    return upload(ctx, frame, sizeof frame) ? sim.revision : 0;
}

int main() {
    {
        ifruit::FolderSelect guard;
        assert(!guard.block(0, false, false, true)); // native Select
        assert(!guard.block(20, true, false, true)); // unrelated menu
        assert(guard.block(80, true, true, true)); // folder reads the pad
        assert(guard.block(120, true, false, true)); // app took over
        assert(guard.block(200, true, false, false)); // late game Select
        assert(!guard.block(230, true, false, true)); // new press
        assert(guard.block(300, true, true, true));
        assert(guard.block(459, true, false, false));
        assert(!guard.block(460, true, false, false));
        assert(guard.block(500, true, true, true));
        assert(!guard.block(505, false, false, true)); // focus lost
        assert(!guard.block(515, true, false, true));
    }
    for (bool mapped : {true, false}) {
        ifruit::FolderBack guard;
        guard.tick(3, 0, false, false, 0);
        guard.tick(3, 20, mapped, !mapped, 0);
        assert(guard.tick(3, 490, mapped, !mapped, 0).block);
        // The same held key can reach the retail phone after the folder closes.
        assert(guard.returning(3, 510, mapped, !mapped));
        assert(guard.returning(3, 1240, mapped, !mapped));
        assert(guard.returning(3, 1250, false, false));
        assert(!guard.returning(3, 1420, false, false));
        assert(!guard.returning(3, 1430, mapped, !mapped));
    }
    {
        ifruit::FolderBack guard;
        guard.tick(4, 10, true, false, 0);
        assert(!guard.returning(5, 20, true, false));
        assert(!guard.returning(4, 30, true, false));
        guard.tick(6, 50, true, false, 0);
        assert(guard.returning(6, 60, false, false));
        // Even within the release window, a new Back is a separate action.
        assert(!guard.returning(6, 80, true, false));
        guard.tick(7, 100, false, true, 0);
        assert(!guard.returning(7, 120, true, false));
        guard.tick(8, 140, false, true, 0);
        guard.tick(0, 155, false, false, 0);
        assert(!guard.returning(8, 160, false, true));
    }
    {
        ifruit::FolderBack guard;
        // Held across open or focus change. Release before a new press.
        assert(!guard.tick(4, 1, true, false, 0).relay);
        assert(!guard.tick(4, 5, false, false, 0).relay);
        auto mapped = guard.tick(4, 12, true, false, 0);
        assert(mapped.relay && mapped.block);
        assert(guard.tick(4, 45, true, false, 0).relay);
        assert(!guard.tick(4, 98, true, false, 0).relay);
        assert(!guard.tick(5, 100, true, false, 0).relay);
        assert(!guard.tick(5, 120, false, false, 0).relay);
        // Simultaneous Select must never turn into Back on the next tick.
        assert(!guard.tick(5, 140, true, false, 13).relay);
        assert(!guard.tick(5, 150, true, false, 0).relay);
        assert(!guard.tick(0, 152, true, false, 27).block);
        assert(guard.tick(7, 160, false, true, 0).block);
        assert(guard.tick(7, 330, false, false, 27).block);
    }
    {
        ifruit::FolderBack guard;
        assert(!guard.consume(0, 1, true));
        assert(!guard.consume(3, 10, false));
        assert(guard.consume(3, 20, true));
        assert(guard.consume(3, 40, true));
        assert(guard.consume(3, 199, false));
        assert(!guard.consume(3, 200, false));
        assert(guard.consume(3, 210, true));
        assert(!guard.consume(4, 220, false));
        assert(guard.consume(4, 230, true));
        assert(!guard.consume(0, 240, true));
        assert(!guard.consume(4, 250, false));
    }
    {
        using ifruit::back_letters;
        const auto r = [](int key) { return key == 'R'; };
        assert(back_letters("# Example\r\nA = Shift, Enter\r\nB = R, Backspace\r\n").held(r));
        assert(!back_letters("RB = R\nB = none\n").held(r));
        assert(!back_letters("B = Right, Backspace # R\n").held(r));
        assert(!back_letters("A = R\nB = G").held(r));
        assert(back_letters("B = Backspace, g  # remapped").held([](int k) { return k == 'G'; }));
        assert(!back_letters("B = R\nB = G").held(r)); // ambiguous
    }
    // Back must not also stow the phone or open the pause menu. Continue
    // consuming the same press across detach, then give the game control.
    for (uint32_t button : {0xDD833287u, 0xD82E0BD2u, 0x156F7119u}) {
        Fixture f;
        f.attach();
        assert(sim.phone_cancel && sim.pause);
        sim.pressed = button;
        assert(f.tick() && sim.closes == 1 && !sim.overlay && sim.current == home);
        for (int i = 0; i < 20; ++i) {
            const bool detaching = !sim.freed;
            assert(f.tick() == detaching);
            assert(sim.phone_cancel && sim.pause);
        }
        sim.pressed = 0;
        assert(!f.tick() && sim.phone_cancel);
        f.now += 300;
        assert(!f.tick() && !sim.phone_cancel && !sim.pause);
    }
    {
        Fixture f;
        f.attach();
        assert(f.tick(false, true));
        assert(f.tick(false, false, false) && !sim.phone_cancel && !sim.pause);
        f.detached();
        assert(!f.tick() && !sim.phone_cancel && !sim.pause);
    }
    {
        phone_surface::DrawBudget budget;
        assert(budget.due(100, 1, 0, 0));
        assert(budget.due(110, 2, 1, 0));
        assert(!budget.due(120, 2, 1, 1));
        assert(!budget.due(140, 3, 0, 2));
        assert(budget.due(160, 4, 0, 1));
        assert(budget.due(240, 4, 1, 2)); // Abandoned list watchdog.
        assert(!budget.due(280, 4, 0, 0));
        assert(budget.due(290, 5, 0, 0)); // Resume immediately.
        // Stop and lease expiry advance the revision while keeping the
        // Android app open. Do not wait for the 80 ms watchdog to hide it.
        assert(budget.due(291, 6, 1, 1, true));
        assert(!budget.due(292, 6, 1, 1, true)); // Still idle.
        assert(!budget.due(293, 7, 1, 1, false)); // Replacement video is paced.
        assert(budget.due(294, 8, 0, 2, true));
        assert(budget.due(300, 0, 1, 2)); // Revocation always clears.
    }
    {
        using namespace phone_surface;
        static uint8_t source[512 * 1024 * 4]{}, target[pitch * height]{};
        // Verify every duplicate and boundary against the original
        // per-row nearest-center sampler, including the final row.
        for (unsigned i = 0; i < sizeof source; ++i) source[i] = i % 251;
        fill(target, source);
        for (unsigned y = 0; y < height; ++y)
            assert(!std::memcmp(target + y * pitch, source + ((2 * y + 1) * 512 / height) * pitch, pitch));
        auto image = std::fopen("tests/setup.rgba", "rb");
        assert(image && std::fread(source, 1, sizeof source, image) == sizeof source);
        std::fclose(image);
        source[sizeof source - 1] = 42;
        fill(target, source);
        assert(matches(target + probeRow * pitch) && target[sizeof target - 1] == 42);
        target[probeRow * pitch + 256 * 4] ^= 255;
        assert(!matches(target + probeRow * pitch));
        assert(!matches(target + 12 * pitch));
        uint64_t owner = 8, latest = 42;
        auto current = [&] { return owner; };
        struct TestSlot {
            bool mapped = true, staging = false, inFlight = true;
            uint64_t generation = 8, revision = 41;
            bool available() const { return !staging && !inFlight; }
        } slot;
        std::mutex guard;
        std::unique_lock lock(guard);
        auto worker = [&](uint64_t rev) {
            assert(!lock.owns_lock() && !slot.available() && rev == 41);
            return latest;
        };
        assert(!stage(lock, slot, owner, current, worker)); // GPU fence incomplete.
        slot.inFlight = false;
        assert(!stage(lock, slot, owner + 1, current, worker));
        assert(stage(lock, slot, owner, current, worker));
        assert(lock.owns_lock() && slot.available() && slot.revision == latest);
        assert(stage(lock, slot, owner, current, [&](uint64_t) {
            ++owner;
            return latest;
        }));
        assert(slot.available() && !slot.revision); // Closed during the copy.
        owner = 8;
        auto select = [&](uint64_t prev) {
            if (prev != latest) fill(target, source);
            return latest;
        };
        assert(latch(target, 8, 41, current, select) == 42);
        assert(target[sizeof target - 1] == 42);
        source[sizeof source - 1] = 43;
        assert(latch(target, 8, 42, current, select) == 42);
        assert(target[sizeof target - 1] == 42); // No change to this slot.
        ++latest;
        assert(latch(target, 8, 42, current, select) == 43);
        assert(target[sizeof target - 1] == 43);
        assert(!latch(target, 8, 43, current, [&](uint64_t rev) {
            ++owner; // Close raced selection.
            return rev;
        }));
        assert(!target[sizeof target - 1]);
        assert(!latch(target, 8, 0, current, select));
        assert(!target[sizeof target - 1]);
    }
    {
        Fixture f;
        f.attach();
        direct = true;
        sim.fail_upload = true;
        ++sim.revision;
        assert(f.tick() && sim.uploads == 1 && sim.draws == 4);
        due = false;
        assert(f.tick() && sim.draws == 4);
        due = true;
        direct = false;
        sim.fail_upload = false;
        assert(f.tick() && sim.uploads == 2);
        assert(f.tick(false, true) && sim.closes == 1);
        f.detached();
    }
    {
        Fixture f;
        f.attach();
        assert(f.tick() && sim.uploads == 2); // remove probe strip
        for (int i = 0; i < 7; ++i) assert(f.tick());
        assert(sim.uploads == 2 && sim.draws == 4);
        assert(f.tick() && sim.draws == 5 && sim.uploads == 2);
        ++sim.revision;
        assert(f.tick() && sim.draws == 6 && sim.uploads == 3);
        assert(f.tick(false, true) && sim.closes == 1);
        f.detached();
    }
    {
        Fixture f(true);
        assert(!f.tick() && !sim.opens);
    }
    {
        Fixture f;
        sim.overlay = 999;
        assert(!f.tick() && sim.overlay == 999 && !sim.opens);
    }
    {
        Fixture f;
        f.attach();
        assert(f.tick(true) && !sim.setup); // launch press is never consent
        assert(f.tick() && f.tick(true) && f.tick(true) && sim.setup == 1);
        for (int i = 0; i < 16; ++i) {
            ++sim.revision;
            assert(f.tick());
        }
        assert(f.tick(false, true) && sim.current == home && !sim.overlay);
        f.detached();
        sim.busy = true;
        for (int i = 0; i < 10; ++i) assert(!f.tick());
        assert(!sim.releases);
        sim.busy = false;
        for (int i = 0; i < 20; ++i) assert(!f.tick());
        assert(sim.releases == 8 && sim.closes == 1);
    }
    {
        Fixture f;
        f.attach();
        sim.fail_upload = true;
        ++sim.revision;
        assert(f.tick() && sim.current == home && sim.closes == 1 && sim.draws == 4);
        f.detached();
    }
    {
        Fixture f;
        f.attach();
        sim.overlay = 999;
        sim.current = 22;
        assert(f.tick() && sim.closes == 1 && sim.current == 22 && sim.overlay == 999);
    }
    {
        // Another VISE overlay can paint the same handset without changing
        // the HUD slot. Cover our private surface and defer rebinding.
        Fixture f;
        sim.original_slot = true;
        f.attach();
        sim.overlay = 999;
        for (int i = 0; i < 10; ++i) assert(f.tick());
        assert(sim.overlay == 999 && sim.closes == 1 && sim.draws == 4);
        assert(!sim.restores && !sim.freed);
        sim.overlay = 0;
        f.detached();
        assert(sim.restores == 1);
    }
    {
        // Failed ownership query and failed release must never rewrite
        // an unknown binding or close the server owner a second time.
        Fixture f;
        f.attach();
        sim.unavailable = true;
        assert(f.tick() && !sim.restores && !sim.freed);
        sim.unavailable = false;
        sim.fail_free = true;
        for (int i = 0; i < 10; ++i) assert(f.tick());
        assert(sim.restores == 1 && !sim.freed && sim.closes == 1);
        sim.fail_free = false;
        f.detached();
        assert(sim.restores == 1);
    }
    {
        Fixture f;
        f.attach();
        sim.fail_restore = true;
        assert(f.tick(false, false, false) && sim.closes == 1 && !sim.freed);
        assert(f.tick() && !sim.freed && sim.draws == 4);
        sim.fail_restore = false;
        f.detached();
    }
    {
        Fixture f;
        f.attach();
        sim.call = true;
        assert(f.tick() && sim.current == home && sim.closes == 1);
    }
    {
        Fixture f;
        f.attach();
        sim.missing = true;
        assert(f.tick() && sim.closes == 1 && sim.freed == 1);
    }
    for (bool deferred : {false, true}) {
        Fixture f;
        sim.original_slot = true;
        f.attach();
        assert(f.tick() && f.tick() && f.tick() && sim.closes == 0);
        sim.original_slot = !deferred;
        assert(f.tick() && f.tick(false, true) && !sim.freed);
        f.detached();
        assert(sim.restores == 1);
    }
    std::puts("Android tile lifecycle tests passed");
}
