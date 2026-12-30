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
    std::atomic_bool active{false};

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
        active.store(true);
        return true;
    }

    void stop(const vise_host_api_v1 *h) {
        active.store(false);
        for (auto &handle : handles) {
            if (vise_handle_valid(handle)) {
                h->unsubscribe_event(h->ctx, handle);
                handle = {};
            }
        }
    }
};
