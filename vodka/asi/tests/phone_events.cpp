// SPDX-License-Identifier: GPL-3.0-or-later
#include "../phone_events.hpp"
#include <cassert>
#include <set>
#include <string>
#include <vector>

namespace {
struct Entry {
    std::string name;
    vise_event_fn callback;
    void *user;
    bool removed = false;
};
std::vector<Entry> entries;
std::string fail;
unsigned received;

vise_status_t VISE_CALL subscribe(void *, vise_str_view_t name, vise_event_fn cb, void *user,
                                 vise_handle_t *out) {
    std::string topic(name.data, name.len);
    if (topic == fail) return VISE_ERR_UNAVAILABLE;
    entries.push_back({topic, cb, user});
    *out = {static_cast<uint32_t>(entries.size()), 7};
    return VISE_OK;
}

vise_status_t VISE_CALL unsubscribe(void *, vise_handle_t handle) {
    assert(handle.generation == 7);
    auto &entry = entries.at(handle.id - 1);
    assert(!entry.removed);
    entry.removed = true;
    return VISE_OK;
}
}

extern "C" void companion_phone_event(const char *topic, size_t len, const char *data, size_t size) {
    assert(std::string_view(topic, len) == "vise.phone.notify");
    assert(std::string_view(data, size) == "{}");
    ++received;
}

int main() {
    vise_host_api_v1 api{};
    PhoneEvents events;
    assert(!events.start(&api));
    api.subscribe_event = subscribe;
    assert(!events.start(&api));
    assert(entries.empty());
    api.unsubscribe_event = unsubscribe;
    for (const char *topic : {"vise.phone.notify", "ifruit:notice_v1",
                              "vise.phone.call_started", "vise.phone.call_ended"}) {
        entries.clear();
        fail = topic;
        assert(!events.start(&api));
        for (const auto &e : entries) assert(e.removed);
        events.stop(&api);
    }
    fail.clear();
    entries.clear();
    assert(events.start(&api));
    assert(entries.size() == 4);
    assert(!events.start(&api));
    std::set<std::string> expected{"vise.phone.notify", "ifruit:notice_v1",
                                   "vise.phone.call_started", "vise.phone.call_ended"};
    for (const auto &e : entries) assert(expected.erase(e.name) == 1);
    assert(expected.empty());
    const auto &e = entries.front();
    assert(e.name == "vise.phone.notify");
    const vise_str_view_t name{e.name.data(), e.name.size()};
    e.callback(e.user, name, {nullptr, 1});
    e.callback(e.user, name, {"", 0});
    e.callback(e.user, {nullptr, 1}, {"{}", 2});
    e.callback(e.user, name, {"{}", 2049});
    assert(!received);
    e.callback(e.user, name, {"{}unused", 2});
    assert(received == 1);
    events.stop(&api);
    for (const auto &entry : entries) assert(entry.removed);
    e.callback(e.user, name, {"{}", 2});
    assert(received == 1);
    events.stop(&api);
}
