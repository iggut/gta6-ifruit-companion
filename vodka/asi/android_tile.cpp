// SPDX-License-Identifier: GPL-3.0-or-later
#include "android_tile.hpp"
#include <windows.h>
#include <cwchar>

static ifruit::BackLetters vodka_back_letters() {
    wchar_t path[MAX_PATH]{};
    const auto n = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!n || n >= MAX_PATH) return {};
    auto base = std::wcsrchr(path, L'\\');
    if (!base || _wcsicmp(base + 1, L"vodka.exe") != 0) return {};
    if (wcscpy_s(base + 1, MAX_PATH - (base + 1 - path), L"bindings.ini")) return {};
    auto *file = _wfopen(path, L"rb");
    if (!file) return {};
    char text[16384];
    const auto size = std::fread(text, 1, sizeof text, file);
    const bool complete = std::feof(file) && !std::ferror(file);
    std::fclose(file);
    return complete ? ifruit::back_letters({text, size}) : ifruit::BackLetters{};
}

// Only the script tick calls GameUI. Plugin shutdown runs on a different
// thread, where VISE rejects all game natives. This ASI is process-pinned.
extern "C" const vise_host_api_v1 *android_host();
extern "C" bool folder_input(uint32_t route, bool returning, bool app, uint8_t input) {
    static ifruit::FolderSelect select;
    if (select.block(GetTickCount64(), app, route && !returning, input == 13)) {
        if (auto host = android_host()) {
            ifruit::NativeInvoker game;
            game.bind(host);
            for (auto action : ifruit::accept)
                game.invoke_void(vise::natives::PAD::DISABLE_CONTROL_ACTION, 0, action, false);
            game.invoke_void(vise::natives::PAD::DISABLE_CONTROL_ACTION, 0,
                             ifruit::joaat32("INPUT_CELLPHONE_SELECT"), false);
        }
    }
    static ifruit::FolderBack guard;
    static ifruit::BackLetters letters;
    if (returning && (input || route != guard.owner)) {
        guard = {};
        return false;
    }
    if (route && route != guard.owner) letters = vodka_back_letters();
    const auto held = [](int vk) { return (GetAsyncKeyState(vk) & 0x8000) != 0; };
    const bool mapped = route && letters.held(held);
    const bool backspace = route && held(VK_BACK);
    const auto now = GetTickCount64();
    const auto result = returning
        ? ifruit::FolderBack::Result{false, guard.returning(route, now, mapped, backspace)}
        : guard.tick(route, now, mapped, backspace, input);
    if (!result.block) return false;
    const auto host = android_host();
    if (!host) return false;
    ifruit::NativeInvoker game;
    game.bind(host);
    // Only the three cancel actions from the folder's own block list.
    // Leave pause, navigation and the raw controller state alone.
    for (auto action : {0x308588E6u, 0x22A3B800u, 0x156F7119u})
        if (!game.invoke_void(vise::natives::PAD::DISABLE_CONTROL_ACTION, 0, action, false))
            return false;
    return result.relay;
}

extern "C" bool android_tick(bool playable) {
    static ifruit::AndroidTile tile;
    const auto host = android_host();
    if (!host) return false;
    const auto get = tile.id ? nullptr : std::bit_cast<ifruit::AndroidTile::GetUI>(
        GetProcAddress(GetModuleHandleW(L"vise_core.dll"), "vise_core_get_gameui_api"));
    const auto held = [](int vk) { return (GetAsyncKeyState(vk) & 0x8000) != 0; };
    // Reload on entry only. The runner allows editing bindings while playing.
    static ifruit::BackLetters letters;
    static bool opened = false;
    const bool keys = playable && tile.session.owner;
    if (keys && !opened) letters = vodka_back_letters();
    opened = keys;
    return tile.tick(host, get, GetTickCount64(), playable, keys && held(VK_RETURN),
                     playable && (tile.session.owner || tile.back_until) &&
                         (held(VK_ESCAPE) || held(VK_BACK) || letters.held(held)));
}
