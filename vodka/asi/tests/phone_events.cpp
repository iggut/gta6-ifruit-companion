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
unsigned sent;
bool expectAlert, expectKit, expectPage, expectCall, expectTrap, expectFolder, expectPalm;
vise_status_t VISE_CALL emit(void *, vise_str_view_t topic, vise_str_view_t payload, uint32_t flags) {
    assert(std::string_view(topic.data, topic.len) == (expectAlert ? "ifruit:phone_alert_input_v1" :
            expectPage ? "ifruit:kit_page_v1" :
            expectKit ? "ifruit:kit_input_v1" : expectCall ? "ifruit:call_input_v1" :
            expectPalm ? "ifruit:palmshift_input_v1" :
            expectFolder ? "ifruit:folder_input_v1" : expectTrap ? "ifruit:trap_input_v1" : "ifruit:wallpaper_input_v1"));
    assert(std::string_view(payload.data, payload.len) == "{}");
    assert(flags == 0);
    ++sent;
    return VISE_OK;
}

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
    assert(std::string_view(topic, len) == (expectCall ? "ifruit:call_v1" : "vise.phone.notify"));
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
    assert(entries.size() == 10);
    assert(!events.start(&api));
    std::set<std::string> expected{"vise.phone.notify", "ifruit:notice_v1",
                                   "vise.phone.call_started", "vise.phone.call_ended", "phone_background",
                                   "vise-phone-folder:open", "vise-phone-folder:ask",
                                   "Palmshift.Inventory9.command", "drug_menu", "drug_menu_open"};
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
    assert(!events.sendCall(&api, "{}", 2));
    api.emit_event = emit;
    entries.clear();
    fail = "Palmshift.Inventory9.command";
    assert(events.start(&api));
    assert(!events.sendPalmshift(&api, "{}", 2));
    events.stop(&api);
    for (const auto &entry : entries) assert(entry.removed);
    entries.clear();
    fail = "ifruit:folder_v1";
    assert(events.start(&api));
    assert(!events.sendFolder(&api, "{}", 2));
    events.stop(&api);
    entries.clear();
    fail = "ifruit:trap_v1";
    assert(events.start(&api));
    assert(!events.sendTrap(&api, "{}", 2));
    assert(events.sendWallpaper(&api, "{}", 2));
    events.stop(&api);
    entries.clear();
    fail = "drug_menu";
    assert(events.start(&api));
    for (const auto &entry : entries) assert(entry.name != "drug_menu_open");
    events.stop(&api);
    for (const auto &entry : entries) assert(entry.removed);
    entries.clear();
    fail = "vise-phone-folder:open";
    assert(events.start(&api));
    for (const auto &entry : entries) assert(entry.name != "vise-phone-folder:ask");
    events.stop(&api);
    for (const auto &entry : entries) assert(entry.removed);
    entries.clear();
    fail = "phone_background";
    assert(events.start(&api));
    assert(entries.size() == 17 && entries.back().name == "ifruit:call_v1");
    events.stop(&api);
    for (const auto &entry : entries) assert(entry.removed);
    entries.clear();
    fail = "ifruit:call_v1";
    assert(events.start(&api)); // Banners survive an unavailable optional channel.
    assert(entries.size() == 18);
    assert(!events.sendCall(&api, "{}", 2));
    events.stop(&api);
    entries.clear();
    fail.clear();
    assert(events.start(&api));
    assert(entries.size() == 19);
    const auto &call = entries.back();
    expectAlert = true;
    assert(events.sendAlert(&api));
    expectAlert = false;
    expectKit = true;
    assert(events.sendKit(&api, "{}", 2, false));
    expectKit = false;
    expectPage = true;
    assert(events.sendKit(&api, "{}", 2, true));
    expectPage = false;
    assert(events.sendWallpaper(&api, "{}", 2));
    expectPalm = true;
    assert(events.sendPalmshift(&api, "{}", 2));
    assert(!events.sendPalmshift(&api, "{}", 2049));
    expectPalm = false;
    expectFolder = true;
    assert(events.sendFolder(&api, "{}", 2));
    assert(!events.sendFolder(&api, "{}", 2049));
    expectFolder = false;
    expectTrap = true;
    assert(events.sendTrap(&api, "{}", 2));
    assert(!events.sendTrap(&api, "{}", 2049));
    expectCall = true;
    const vise_str_view_t topic{call.name.data(), call.name.size()};
    call.callback(call.user, topic, {"{}", 2});
    assert(received == 2);
    assert(!events.sendCall(&api, "{}", 0));
    assert(!events.sendCall(&api, "{}", 2049));
    assert(events.sendCall(&api, "{}", 2));
    events.stop(&api);
    call.callback(call.user, topic, {"{}", 2});
    assert(!events.sendCall(&api, "{}", 2));
    assert(!events.sendWallpaper(&api, "{}", 2));
    assert(!events.sendTrap(&api, "{}", 2));
    assert(!events.sendFolder(&api, "{}", 2));
    assert(!events.sendPalmshift(&api, "{}", 2));
    assert(!events.sendAlert(&api));
    assert(received == 2 && sent == 9);
    for (const auto &entry : entries) assert(entry.removed);
}
