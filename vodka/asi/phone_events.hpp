// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <vise.h>
#include <array>
#include <atomic>
#include <string_view>

extern "C" void companion_phone_event(const char *, size_t, const char *, size_t);

// Use only the public event bus. sms_received includes silent texts and
// duplicates notify. Never start a caller banner without its end event.
class PhoneEvents {
    static constexpr std::array<std::string_view, 4> topics{
        "vise.phone.notify", "ifruit:notice_v1", "vise.phone.call_ended", "vise.phone.call_started"
    };
    std::array<vise_handle_t, topics.size()> handles{};
    vise_handle_t calls{}, wallpaper{}, page{}, kit{}, kitControls{}, kitHost{};
    vise_handle_t alert{};
    vise_handle_t handoff{}, folder{}, folder_controls{}, palmshift{}, palm_controls{}, trap_page{}, trap_open{}, trap_controls{};
    std::atomic_bool active{false};
    std::atomic_bool controls{false};

    static void VISE_CALL receive(void *user, vise_str_view_t name, vise_str_view_t json) {
        auto *self = static_cast<PhoneEvents *>(user);
        if (!self || !self->active.load() || !name.data || !name.len || name.len > 64 ||
            !json.data || !json.len || json.len > 2048)
            return;
        companion_phone_event(name.data, name.len, json.data, json.len);
    }

public:
    bool start(const vise_host_api_v1 *h) {
        if (!h->subscribe_event || !h->unsubscribe_event || active.load()) return false;
        for (size_t i = 0; i < topics.size(); ++i) {
            const auto topic = topics[i];
            vise_handle_t handle{};
            if (h->subscribe_event(h->ctx, {topic.data(), topic.size()}, receive, this, &handle)
                    != VISE_OK || !vise_handle_valid(handle)) {
                stop(h);
                return false;
            }
            handles[i] = handle;
        }
        // Optional. A host without Phone Wallpaper still supports calls.
        constexpr std::string_view background = "phone_background";
        vise_handle_t screen{};
        if (h->subscribe_event(h->ctx, {background.data(), background.size()}, receive,
                               this, &screen) == VISE_OK)
            wallpaper = screen;
        constexpr std::string_view touch = "ifruit:wallpaper_v1";
        if (vise_handle_valid(wallpaper) && h->emit_event) {
            vise_handle_t view{};
            if (h->subscribe_event(h->ctx, {touch.data(), touch.size()}, receive, this, &view) == VISE_OK)
                page = view;
        }
        // Observe only the page lifecycle. Without the handoff, an app
        // opened from the folder could inherit the folder's close rule.
        auto observe = [&](std::string_view name, vise_handle_t &dest) {
            vise_handle_t found{};
            if (h->subscribe_event(h->ctx, {name.data(), name.size()}, receive,
                                   this, &found) == VISE_OK && vise_handle_valid(found))
                dest = found;
        };
        observe("vise-phone-folder:open", handoff);
        if (vise_handle_valid(handoff)) observe("vise-phone-folder:ask", folder);
        if (vise_handle_valid(folder) && h->emit_event)
            observe("ifruit:folder_v1", folder_controls);
        observe("Palmshift.Inventory9.command", palmshift);
        if (vise_handle_valid(palmshift) && h->emit_event)
            observe("ifruit:palmshift_v1", palm_controls);
        observe("drug_menu", trap_page);
        if (vise_handle_valid(trap_page)) observe("drug_menu_open", trap_open);
        if (vise_handle_valid(trap_open) && h->emit_event)
            observe("ifruit:trap_v1", trap_controls);
        if (h->emit_event) {
            observe("ifruit:phone_alert_ready_v1", alert);
            observe("ifruit:kit_open_v1", kit);
            if (vise_handle_valid(kit)) observe("ifruit:kit_v1", kitControls);
            if (vise_handle_valid(kitControls)) observe("ifruit:kit_host_v1", kitHost);
        }
        // Older hosts can still provide all four passive notices.
        constexpr std::string_view topic = "ifruit:call_v1";
        vise_handle_t handle{};
        if (h->emit_event && h->subscribe_event(h->ctx, {topic.data(), topic.size()}, receive,
                                                this, &handle) == VISE_OK && vise_handle_valid(handle)) {
            calls = handle;
            controls.store(true);
        }
        active.store(true);
        return true;
    }

    bool sendAlert(const vise_host_api_v1 *h) const {
        constexpr std::string_view topic = "ifruit:phone_alert_input_v1";
        return active.load() && vise_handle_valid(alert) &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {"{}", 2}, 0) == VISE_OK;
    }

    bool sendCall(const vise_host_api_v1 *h, const char *json, size_t len) const {
        constexpr std::string_view topic = "ifruit:call_input_v1";
        return active.load() && controls.load() && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    bool sendWallpaper(const vise_host_api_v1 *h, const char *json, size_t len) const {
        constexpr std::string_view topic = "ifruit:wallpaper_input_v1";
        return active.load() && vise_handle_valid(page) && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    bool sendTrap(const vise_host_api_v1 *h, const char *json, size_t len) const {
        constexpr std::string_view topic = "ifruit:trap_input_v1";
        return active.load() && vise_handle_valid(trap_controls) && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    bool sendPalmshift(const vise_host_api_v1 *h, const char *json, size_t len) const {
        constexpr std::string_view topic = "ifruit:palmshift_input_v1";
        return active.load() && vise_handle_valid(palm_controls) && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    bool sendFolder(const vise_host_api_v1 *h, const char *json, size_t len) const {
        constexpr std::string_view topic = "ifruit:folder_input_v1";
        return active.load() && vise_handle_valid(folder_controls) && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    bool sendKit(const vise_host_api_v1 *h, const char *json, size_t len, bool pageMessage) const {
        constexpr std::string_view pageTopic = "ifruit:kit_page_v1";
        constexpr std::string_view inputTopic = "ifruit:kit_input_v1";
        const auto topic = pageMessage ? pageTopic : inputTopic;
        return active.load() && vise_handle_valid(kitHost) && json && len && len <= 2048 &&
               h->emit_event(h->ctx, {topic.data(), topic.size()}, {json, len}, 0) == VISE_OK;
    }

    void stop(const vise_host_api_v1 *h) {
        active.store(false);
        for (auto *entry : {&alert, &kitHost, &kitControls, &kit, &folder_controls, &folder, &handoff, &palm_controls, &palmshift, &trap_controls, &trap_open, &trap_page}) {
            if (vise_handle_valid(*entry)) h->unsubscribe_event(h->ctx, *entry);
            *entry = {};
        }
        if (vise_handle_valid(page)) {
            h->unsubscribe_event(h->ctx, page);
            page = {};
        }
        if (vise_handle_valid(wallpaper)) {
            h->unsubscribe_event(h->ctx, wallpaper);
            wallpaper = {};
        }
        if (controls.exchange(false)) {
            h->unsubscribe_event(h->ctx, calls);
            calls = {};
        }
        for (auto &handle : handles) {
            if (vise_handle_valid(handle)) {
                h->unsubscribe_event(h->ctx, handle);
                handle = {};
            }
        }
    }
};
