//! Add input to the private VISE Apps folder copy. Its draw loop owns the
//! layout, and its normal selection code owns launch, locking and handover.
use super::edit;

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "vise_phone_folder.luau"
        || !source
            .contains("local function draw_folder(X: number, Y: number, W: number, H: number)")
        || !source.contains(r#"Draw.shape("circle", ix, iy, icon_size, icon_size,"#)
        || !source.contains("if target == nil or target.locked then")
        || !source.contains("if pressed[ACT_ACCEPT] then\n                launch_selected()")
    {
        return None;
    }
    let mut s = source.to_owned();
    // Some native apps own the home surface without attaching a separate
    // display. Observe the existing folder tick, even after it hands off.
    // Don't claim the overlay, request focus or allocate another tick.
    edit(
        &mut s,
        "local function phone_detach()",
        r#"local overlayKnown = nil
local function observeOverlay()
    local ph = phone_api()
    if not ph or type(ph.screen_state) ~= "function" or type(ph.is_open) ~= "function" then return end
    local ok, shown = pcall(ph.is_open)
    if not ok or (not shown and overlayKnown == false) then return end
    local read, screen = pcall(ph.screen_state)
    if not read or type(screen) ~= "table" then return end
    local busy = screen.native_overlay_busy
    if type(busy) == "boolean" and busy ~= overlayKnown then
        if pcall(vise.events.emit, "ifruit:page_v1", {overlay_busy=busy}) then
            overlayKnown = busy
        end
    end
end
local function phone_detach()"#,
    )?;
    edit(
        &mut s,
        "        local launched = step_registration()",
        "        if bound then observeOverlay() end\n        local launched = step_registration()",
    )?;
    edit(
        &mut s,
        "local function phone_detach()",
        r#"local bound, handset = pcall(function() return require("ifruit_phone").bind("folder") end)
if not bound then handset = { poll = function() end, close = function() end } end
local content = ""
local drawn: string? = nil
local icons = {}
local function page_key(): string
    return content .. ":" .. tostring((state.sel - 1) // PAGE_SIZE)
end

local function release_handset()
    if drawn ~= nil then
        handset.close()
        drawn = nil
    end
end

local function phone_detach()
    release_handset()"#,
    )?;
    edit(
        &mut s,
        "        apps = list",
        r#"        apps = list
        local ids = {}
        for i, app in apps do
            ids[i] = tostring(app.id) .. (if app.locked then "-" else "+")
        end
        content = table.concat(ids, ",")"#,
    )?;
    edit(
        &mut s,
        "local function set_closed()\n    state.open = false",
        "local function set_closed()\n    release_handset()\n    state.open = false",
    )?;
    edit(
        &mut s,
        "        hold_select(false)",
        "        release_handset()\n        hold_select(false)",
    )?;

    // Capture only visible icon circles, in the same coordinate system as
    // Draw. Ignore gaps, selection rings and apps on the other pages.
    edit(
        &mut s,
        "        local ix = cx - icon_size / 2\n        local selected = (idx == state.sel)",
        r#"        local ix = cx - icon_size / 2
        local selected = (idx == state.sel)
        if state.mode == "phone" and not a.locked then
            local r = icon_size / 2
            icons[idx] = { x = (cx - X) / W, y = (iy + r - Y) / H, rx = r / W, ry = r / H }
        end"#,
    )?;
    edit(
        &mut s,
        "            local ok, err = pcall(draw_folder, 0, 0, Draw.width(), 1080)",
        r#"            table.clear(icons)
            local ok, err = pcall(draw_folder, 0, 0, Draw.width(), 1080)
            if ok then drawn = page_key() else release_handset() end"#,
    )?;

    // A tap chooses a specific app, while Accept uses the current highlight.
    // A physical button always wins, even in its repeat delay.
    edit(
        &mut s,
        "local function step_handover()",
        r#"local remote_keys = {
    up = DIR_UP, down = DIR_DOWN, left = DIR_LEFT, right = DIR_RIGHT,
    accept = ACT_ACCEPT, back = ACT_BACK,
}
local function read_handset(sig, pressed)
    if state.mode ~= "phone" or phone.on == nil or phone.rt < 0 or drawn == nil or drawn ~= page_key() then
        return
    end
    local action = handset.poll(phone.rt, drawn)
    if action == nil or app_on_screen() then return end
    for _, down in sig do
        if down then return end
    end
    if action.kind == "tap" then
        for idx, icon in icons do
            local dx, dy = (action.x - icon.x) / icon.rx, (action.y - icon.y) / icon.ry
            if dx * dx + dy * dy <= 1 then
                state.sel = idx
                pressed[ACT_ACCEPT] = true
                return
            end
        end
    else
        local key = remote_keys[action.kind]
        if key ~= nil then pressed[key] = true end
    end
end

local function step_handover()"#,
    )?;
    edit(
        &mut s,
        "            held = sig\n\n            for _, dir in { DIR_UP, DIR_DOWN, DIR_LEFT, DIR_RIGHT } do",
        "            held = sig\n            if still_open then read_handset(sig, pressed) end\n\n            for _, dir in { DIR_UP, DIR_DOWN, DIR_LEFT, DIR_RIGHT } do",
    )?;
    Some(s)
}
