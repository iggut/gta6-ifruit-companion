// SPDX-License-Identifier: GPL-3.0-or-later
// A single native VISE app on the script thread. The render target belongs
// to this app. Only the verified private target accepts render-thread updates.
#pragma once

#include <vise_game.hpp>
#include <vise/game_ui.hpp>
#include "phone_surface.hpp"
#include <array>
#include <string_view>

extern "C" bool android_direct(uint64_t owner);
extern "C" bool android_draw_due(uint64_t owner, uint64_t now, phone_surface::DrawBudget *budget);
#include <cstdio>

extern "C" void report(const char *);
extern "C" uint64_t android_open();
extern "C" void android_setup(uint64_t);
extern "C" void android_close(uint64_t);
extern "C" bool android_icon(uint8_t *, size_t);
using Upload = bool (*)(void *, const uint8_t *, size_t);
extern "C" uint64_t android_frame(uint64_t, uint64_t, void *, Upload);

namespace ifruit {
using namespace vise::natives;
using vise::NativeHandle;
using vise::game::NativeInvoker;
using vise::game::joaat32;

// Same menu families as VISE's scripts/lib/ui_kit_game.luau. Sample before
// consuming input so a physical Accept can display setup without drilling
// through to the stock phone. Never relay keyboard/controller input to Android.
constexpr uint32_t navigation[] = {
    0x911CB09E, 0x0DC15ADD, 0x6319DB71, 0x4403F97F, 0xB1DA5574, 0x05CA7C52,
    0xAD7FCC5B, 0x1AF81D9E, 0xA65EBAB4, 0x65F9EC5B, 0x82A9B758, 0xDEB34313,
};
constexpr uint32_t accept[] = {0x43DBF61F, 0x37933367, 0xC7B5340A};
// A single B/Backspace press can also be routed to the underlying phone.
// Escape is a separate pause action in the stock Vodka bindings.
constexpr uint32_t back[] = {
    0x308588E6, 0x22A3B800, 0x156F7119, joaat32("INPUT_CELLPHONE_CANCEL"),
    joaat32("INPUT_FRONTEND_PAUSE"), joaat32("INPUT_FRONTEND_PAUSE_ALTERNATE"),
};

// The folder reads the virtual pad directly. Keep its Select out of the
// native phone's delayed Select queue, including during app handoff.
struct FolderSelect {
    uint64_t until{};
    bool held{};
    bool block(uint64_t now, bool eligible, bool folder, bool pressed) {
        if (!eligible || (pressed && !folder && !held)) until = 0;
        else if (pressed && (folder || (held && now < until))) until = now + 160;
        held = eligible && pressed;
        return now < until;
    }
};

// The Apps folder reads the pad itself. After it closes, the game can
// still see the tail of the same Back press. Never carry it to a new page.
struct FolderBack {
    uint32_t owner{};
    uint64_t until{};
    uint64_t pulse{};
    bool held{}, backspace_held{};
    struct Result { bool relay, block; };

    // With a pad attached, VISE Apps ignores the runner's menu bindings.
    // Reflect only a new mapped Back press into the existing virtual pad.
    // Never repeat a held letter or carry a press across focus or routes.
    Result tick(uint32_t route, uint64_t now, bool mapped, bool backspace, uint8_t input) {
        if (!route || route != owner || !mapped || input || backspace) pulse = 0;
        else if (!held) pulse = now + 55;
        held = mapped;
        backspace_held = backspace;
        return {now < pulse, consume(route, now, backspace || mapped || input == 27)};
    }

    // The game may still sample a physical key after the home image is
    // restored. Only finish the original press. Never relay it on home or
    // suppress a new one, even during the short release interval.
    bool returning(uint32_t folder, uint64_t now, bool mapped, bool backspace) {
        pulse = 0;
        if (!folder || folder != owner || (mapped && !held) ||
            (backspace && !backspace_held) || (!held && !backspace_held && now >= until)) {
            *this = {};
            return false;
        }
        if (held || backspace_held) until = now + 160;
        held = mapped;
        backspace_held = backspace;
        return true;
    }

    bool consume(uint32_t route, uint64_t now, bool pressed) {
        if (!route || route != owner) {
            until = 0;
            owner = route;
        }
        if (route && pressed) until = now + 160;
        return now < until;
    }
};

// Vodka can map a letter directly to B without reporting a menu action
// to VISE. Only consider explicit single letters on the B line.
struct BackLetters {
    std::array<char, 2> keys{};
    bool held(auto pressed) const {
        for (auto key : keys)
            if (key && pressed(key)) return true;
        return false;
    }
};

inline BackLetters back_letters(std::string_view text) {
    auto trim = [](std::string_view s) {
        s = s.substr(0, s.find_last_not_of(" \t\r") + 1);
        if (!s.empty()) s.remove_prefix(s.find_first_not_of(" \t"));
        return s;
    };
    BackLetters result;
    bool found = false;
    while (!text.empty()) {
        auto line = text.substr(0, text.find('\n'));
        text.remove_prefix(line.size() + (line.size() < text.size()));
        line = line.substr(0, line.find_first_of("#;"));
        auto eq = line.find('=');
        if (eq == line.npos || trim(line.substr(0, eq)) != "B") continue;
        if (found) return {};
        found = true;
        line.remove_prefix(eq + 1);
        for (auto &key : result.keys) {
            auto comma = line.find(',');
            auto token = trim(line.substr(0, comma));
            if (token.size() == 1) {
                char c = token.front();
                if (c >= 'a' && c <= 'z') c -= 'a' - 'A';
                if (c >= 'A' && c <= 'Z') key = c;
            }
            if (comma == line.npos) break;
            line.remove_prefix(comma + 1);
        }
    }
    return result;
}

struct AndroidTile {
    using GetUI = int(VISE_CALL *)(void *, uint32_t);
    vise_gameui_api_v1 ui{};
    NativeInvoker game;
    uint64_t icon = 0;
    uint32_t id = 0;
    uint64_t retry = 0;
    uint64_t back_until = 0;
    bool unsupported = false;

    // Hold each dictionary for several draws before replacing it. The
    // sprite queue can retain references until the GPU consumes a frame.
    struct Picture {
        uint64_t key = 0;
        uint32_t hash = 0;
    };
    std::array<Picture, 8> pictures{};
    unsigned next = 0;
    unsigned retire = 0;
    struct Session {
        uint64_t owner = 0, since = 0, revision = 0;
        NativeHandle entity{};
        int previous = -1, target = -1;
        phone_surface::DrawBudget budget{};
        unsigned draws = 0, restore_wait = 0, unchanged = 0;
        bool direct = false, attached = false, held = true, covered = false, restored = false;
        Picture picture;
    } session;

    void install(GetUI get, uint64_t now) {
        if (unsupported || now < retry) return;
        retry = now + 2000;
        if (!get || !get(&ui, sizeof ui) || !ui.available) return;
        if (ui.version != VISE_GAMEUI_API_VERSION ||
            ui.size < offsetof(vise_gameui_api_v1, phone_overlay_set) + sizeof(ui.phone_overlay_set) ||
            !ui.phone_app_add || !ui.phone_app_poll || !ui.picture_rgba || !ui.picture_release ||
            !ui.phone_call_state || !ui.phone_screen_state || !ui.phone_overlay_set) {
            report("Android tile unavailable: update VISE GameUI");
            unsupported = true;
            return;
        }
        if (!icon) {
            std::array<uint8_t, 128 * 128 * 4> pixels;
            if (!android_icon(pixels.data(), pixels.size()) ||
                ui.picture_rgba(ui.ctx, "ifruit_android_tile", 128, 128, pixels.data(),
                                pixels.size(), &icon) != VISE_OK || !icon)
                return;
        }
        uint32_t app = 0;
        const auto result = ui.phone_app_add(ui.ctx, "ifruit_android", "Android", icon, &app);
        // UNAVAILABLE with an id means queued until the next home grid fill.
        if (app && (result == VISE_OK || result == VISE_ERR_UNAVAILABLE)) {
            id = app;
            report("Android tile registered");
        }
    }

    NativeHandle handset() const {
        const auto ped = game.call<NativeHandle>(PLAYER::PLAYER_PED_ID);
        if (!ped.valid()) return {};
        const auto model = game.call<uint32_t>(MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED, ped);
        if (!model) return {};
        for (auto getter : {ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND,
                            ENTITY::_GET_ENTITY_ATTACHED_TO_PED_LEFT_HAND}) {
            const auto entity = game.call<NativeHandle>(getter, ped);
            if (entity.valid() && game.call<uint32_t>(ENTITY::GET_ENTITY_MODEL, entity) == model)
                return entity;
        }
        return {};
    }

    std::optional<int> current() const {
        return game.try_call<int>(HUD::_GET_ENTITY_RENDER_TARGET_ID, session.entity, 0);
    }

    // The HUD getter may continue reporting the original script slot while
    // the graphics substitution is live (also accepted by FruitBridge).
    // A third id means a different app owns the handset. Don't touch it.
    bool owns(int observed) const {
        return observed == session.previous || observed == session.target;
    }

    bool bind(int target) const {
        // VISE 1.0.2.1's native returns a constant 1. This confirms dispatch
        // only. Do not infer that a previously queued draw has finished.
        return game.try_call<int>(
            GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY, session.entity, 0, target).has_value();
    }

    void retire_pictures() {
        if (retire && --retire) return;
        for (auto &p : pictures) {
            if (!p.key) continue;
            const auto result = ui.picture_release(ui.ctx, p.key);
            if (result == VISE_OK || result == VISE_ERR_NOT_FOUND)
                p = {};
            else
                retire = 15; // Still held by the game. Retry on a later script tick.
        }
    }

    void cover() {
        // Blank once, with a fully opaque inset of our own icon. Never
        // depend on a successful new picture upload during cleanup.
        auto &s = session;
        if (s.covered) return;
        const auto def = game.try_call<int>(HUD::GET_DEFAULT_SCRIPT_RENDERTARGET_RENDER_ID);
        if (def && *def >= 0 && *def != s.target)
            s.covered = paint(*def, {icon, joaat32("ifruit_android_tile")}, .25f);
    }

    // Never deallocate a target while the phone might still sample it.
    // A changed id proves a handoff. An unchanged id does not prove we
    // still own the binding, so also check the VISE overlay token.
    bool detached() {
        auto &s = session;
        const auto exists = game.try_call<bool>(ENTITY::DOES_ENTITY_EXIST, s.entity);
        if (!exists) {
            cover();
            return false;
        }
        if (!*exists) return true;
        const auto observed = current();
        if (observed && *observed >= 0 && !owns(*observed)) return true;
        if (s.restore_wait && --s.restore_wait) return false;
        if (s.restored && observed == s.previous) return true;

        cover();
        if (!observed || *observed < 0) return false;
        vise_gameui_phone_state_v1 phone{};
        phone.size = sizeof phone;
        if (ui.phone_screen_state(ui.ctx, &phone) != VISE_OK ||
            (phone.native_overlay_busy && phone.overlay_token != id))
            return false;
        // Restore for either permitted id. Give the graphics thread several
        // ticks to consume the update. A refused dispatch retries later.
        s.restored = bind(s.previous);
        s.restore_wait = s.restored ? 3 : 15;
        return false;
    }

    void restore() {
        auto &s = session;
        if (s.target >= 0) {
            if (s.attached && !detached()) return;
            s.attached = false;
            if (!game.invoke_void(GRAPHICS::_DEALLOCATE_RENDER_TARGET, s.target)) return;
        }
        s = {};
    }

    bool close(const char *reason) {
        if (session.owner) {
            android_direct(0);
            android_close(session.owner);
            session.owner = 0;
            ui.phone_overlay_set(ui.ctx, id, 0, "");
            retire = 10;
            report(reason);
        }
        restore();
        return true; // Also suppress capture and pending keys for the closing tick.
    }

    static bool upload(void *ctx, const uint8_t *rgba, size_t len) {
        auto &tile = *static_cast<AndroidTile *>(ctx);
        auto &p = tile.pictures[tile.next];
        if (!rgba || len != 512 * 1024 * 4) return false;
        char name[32];
        std::snprintf(name, sizeof name, "ifruit_android_screen_%u", tile.next);
        uint64_t key = 0;
        if (tile.ui.picture_rgba(tile.ui.ctx, name, 512, 1024, rgba, len, &key) != VISE_OK || !key)
            return false;
        p = {key, joaat32(name)};
        tile.session.picture = p;
        tile.next = (tile.next + 1) % tile.pictures.size();
        return true;
    }

    // As in VISE ui_kit_draw, use normalized sprite centers, opacity in
    // [0,255] and the name hash inside the picture dictionary.
    bool paint(int default_id, Picture picture, float inset = 0.f) const {
        if (!game.invoke_void(HUD::SET_TEXT_RENDER_ID, session.target)) return false;
        const bool drawn = game.invoke_void(GRAPHICS::_DRAW_SCRIPT_SPRITE_WITH_UV,
            picture.key, picture.hash, .5f, .5f, 1.f, 1.f, 0.f, 255, 255, 255, 255,
            inset, inset, 1.f - inset, 1.f - inset);
        const bool reset = game.invoke_void(HUD::SET_TEXT_RENDER_ID, default_id);
        return drawn && reset;
    }

    bool tick(const vise_host_api_v1 *host, GetUI get, uint64_t now,
              bool playable, bool select, bool cancel) {
        game.bind(host);
        auto consume = [&](const auto &actions, bool *pressed) {
            for (auto action : actions) {
                if (pressed && game.call<bool>(PAD::IS_CONTROL_PRESSED, 0, action)) *pressed = true;
                if (!game.invoke_void(PAD::DISABLE_CONTROL_ACTION, 0, action, false)) return false;
            }
            return true;
        };
        // Tile teardown can finish before the runner delivers the end of
        // the key press. Keep just the exit actions disabled through release.
        // This must not keep ownership of the display or outlive focus.
        if (back_until) {
            if (!playable || now >= back_until || !consume(back, &cancel)) {
                back_until = 0;
            } else if (cancel) {
                back_until = now + 120;
            }
        }
        auto &s = session;
        if (!s.owner && s.target >= 0) {
            restore();
            return true;
        }
        if (!s.owner && retire) retire_pictures();
        if (!id) {
            if (playable) install(get, now);
            return false;
        }
        uint32_t launch = 0;
        const auto polled = ui.phone_app_poll(ui.ctx, id, &launch);
        if (!s.owner && launch != id) {
            if (polled == VISE_ERR_NOT_FOUND) id = 0;
            return false;
        }
        vise_gameui_phone_state_v1 phone{};
        phone.size = sizeof phone;
        vise_gameui_phone_call_info_t call{};
        call.size = sizeof call;
        if (!playable || polled != VISE_OK ||
            ui.phone_call_state(ui.ctx, &call) != VISE_OK || call.screen_registered ||
            ui.phone_screen_state(ui.ctx, &phone) != VISE_OK || !phone.home_active ||
            phone.home_fill_active || (s.owner ? phone.overlay_token != id : phone.native_overlay_busy)) {
            if (!s.owner) {
                ui.phone_overlay_set(ui.ctx, id, 0, "");
                return false;
            }
            return close("Android tile closed: phone or focus changed");
        }
        if (!s.owner) {
            if (ui.phone_overlay_set(ui.ctx, id, 1, "Android") != VISE_OK) return false;
            s.owner = android_open();
            if (!s.owner) {
                ui.phone_overlay_set(ui.ctx, id, 0, "");
                report("Android tile unavailable: no sharing session");
                return false;
            }
            s.since = now;
            report("Android tile opened");
        }

        if (!consume(accept, &select) || !consume(back, &cancel) || !consume(navigation, nullptr))
            return close("Android tile closed: input unavailable");
        if (cancel) {
            back_until = now + 120;
            return close("Android tile closed: Back");
        }
        if (s.attached && select && !s.held) android_setup(s.owner);
        s.held = select || !s.attached;

        const auto entity = handset();
        if (!entity.valid() && s.target < 0 && now - s.since < 2000) return true;
        if (!entity.valid() || (s.entity.valid() && s.entity != entity))
            return close("Android tile closed: handset unavailable");
        s.entity = entity;
        const auto def = game.try_call<int>(HUD::GET_DEFAULT_SCRIPT_RENDERTARGET_RENDER_ID);
        const auto observed = current();
        if (!def || *def < 0 || !observed || *observed < 0 || *observed == *def)
            return close("Android tile closed: no previous target");
        if (s.target < 0) {
            s.previous = *observed;
            // Distinct from BOTH readback sizes (native 512x1024 and VISE
            // 690x1206), so a private frame cannot enter the MJPEG pipeline.
            auto target = game.try_call<int>(GRAPHICS::_ALLOCATE_RENDER_TARGET, phone_surface::width, phone_surface::height, 28, false);
            if (!target || *target < 0 || *target == *def || *target == s.previous)
                return close("Android tile closed: private target unavailable");
            s.target = *target;
        }
        if (!owns(*observed))
            return close("Android tile closed: another app owns the phone");

        const bool ready = android_direct(s.owner);
        if (s.attached && ready) {
            // Keep the private pass alive. A neutral underlay ensures a lost
            // device or missed upload cannot expose an old phone picture.
            if (s.direct && !android_draw_due(s.owner, now, &s.budget)) return true;
            s.direct = true;
            if (!paint(*def, {icon, joaat32("ifruit_android_tile")}))
                return close("Android tile closed: private pass failed");
            return true;
        }
        if (s.direct) {
            s.direct = false;
            s.budget = {};
            s.revision = 0; // Force a full VISE refresh on fallback.
        }
        const auto rev = android_frame(s.owner, s.revision, this, upload);
        if (!rev) return close("Android tile closed: picture unavailable");
        // This app owns a persistent target. After the three attachment
        // draws, avoid issuing the same sprite and two target switches every
        // tick. Keep checking ownership and expiry above, and periodically
        // refresh a still picture. New revisions always paint immediately.
        if (s.attached && rev == s.revision && ++s.unchanged < 8) return true;
        s.unchanged = 0;
        s.revision = rev;
        if (!paint(*def, s.picture)) return close("Android tile closed: drawing failed");
        if (!s.attached && ++s.draws == 3) {
            s.revision = 0; // Redraw after binding so the GPU can verify the setup screen.
            s.attached = true;
            if (!bind(s.target)) return close("Android tile closed: attach failed");
            report("Android tile attached");
        }
        return true;
    }
};
} // namespace ifruit
