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
        r#"local gestures = {swipe_pages = false}
local bound, handset = pcall(function() return require("ifruit_phone").bind("folder", gestures) end)
if not bound then handset = { poll = function() end, close = function() end } end
local content = 0
local drawn: string? = nil
local icons = {}
local dots = {}
local verified = nil
-- A script unload can evict the shared picture while ui_kit_draw still
-- caches its key. Probe only the known kit on the folder's own target.
local hasKit, kit = pcall(require, "ui_kit_font")
local knownKit = bound and hasKit and type(kit) == "table"
    and kit.file == "lib/ui_kit_atlas.png" and kit.name == "vise_ui_kit_atlas"
local atlasKey = "0xBBA10EB7CA441936"
local atlasHash = if knownKit then vise.joaat(kit.name) else nil
local atlasReady, atlasTimer = true, 0
local function atlas_present()
    local ok, present = native_call("0x42128CC45D5AE796", "u64,u32->b", atlasKey, atlasHash)
    if ok then return present end
    return nil
end
local function check_atlas(dt, pressing)
    if not knownKit then return true end
    atlasTimer -= dt
    if atlasTimer > 0 and not pressing then return atlasReady end
    atlasTimer = 0.5
    local present = atlas_present()
    if present == false then
        -- Invalidate input even if this redraw can immediately recover.
        if atlasReady then content += 1 end
        local ok, key = pcall(vise.gameui.picture_load, kit.file, kit.name)
        atlasReady = ok and key == atlasKey and atlas_present() == true
        return false
    end
    if present == true then atlasReady = true end
    return atlasReady
end
local function page_key(): string
    -- Select follows the highlight, even inside a single page.
    return tostring(content) .. ":" .. tostring(state.sel)
end

local function same_apps(list)
    if #list ~= #apps then return false end
    for i, a in list do
        local b = apps[i]
        if a.id ~= b.id or a.name ~= b.name or a.label ~= b.label or a.locked ~= b.locked
            or a.picture ~= b.picture or a.icon ~= b.icon or a.native_ui ~= b.native_ui then
            return false
        end
    end
    return true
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
        r#"        if not same_apps(list) then
            content += 1
            atlasTimer = 0
        end
        gestures.swipe_pages = #list > PAGE_SIZE
        apps = list"#,
    )?;
    edit(
        &mut s,
        "local function set_closed()\n    state.open = false",
        "local function set_closed()\n    atlasTimer = 0\n    verified = nil\n    release_handset()\n    state.open = false",
    )?;
    edit(
        &mut s,
        "        hold_select(false)",
        "        release_handset()\n        hold_select(false)",
    )?;

    // Match the icon and its single-line label in the same coordinate
    // system as Draw. Leave the gaps between neighboring cells inert.
    edit(
        &mut s,
        "        local ix = cx - icon_size / 2\n        local selected = (idx == state.sel)",
        r#"        local ix = cx - icon_size / 2
        local selected = (idx == state.sel)
        if state.mode == "phone" and not a.locked then
            local r = icon_size / 2
            local textY = iy + icon_size + 14 * s
            icons[idx] = {
                x = (cx - X) / W, y = (iy + r - Y) / H, rx = r / W, ry = r / H,
                half = (cell_w - 12 * s) / (2 * W),
                top = (textY - 4 * s - Y) / H, bottom = (textY + 30 * s - Y) / H,
            }
        end"#,
    )?;
    // Derive page targets from the same draw pass as the icons. Leave
    // a gap between tiny dots and enlarge only their outside edges.
    edit(
        &mut s,
        "            local dx = dx0 + p * dot_gap",
        r#"            local dx = dx0 + p * dot_gap
            if state.mode == "phone" then
                local center = dx + dot_sz / 2 - X
                local radius = dot_gap * 0.44
                local outer = 28 * s
                dots[p + 1] = {
                    left = (center - (if p == 0 then outer else radius)) / W,
                    right = (center + (if p == page_count - 1 then outer else radius)) / W,
                    y = (dy + dot_sz / 2 - Y) / H, half = 22 * s / H,
                }
            end"#,
    )?;
    edit(
        &mut s,
        "            Draw.set_screen(RT_W, RT_H)",
        "            check_atlas(dt, false)\n            Draw.set_screen(RT_W, RT_H)",
    )?;
    edit(
        &mut s,
        "            local ok, err = pcall(draw_folder, 0, 0, Draw.width(), 1080)",
        r#"            table.clear(icons)
            table.clear(dots)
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
    if state.mode ~= "phone" or phone.on == nil or phone.rt < 0
        or drawn == nil or drawn ~= page_key() or app_on_screen() then
        release_handset()
        return
    end
    for _, down in sig do
        if down then release_handset() return end
    end
    local action = handset.poll(phone.rt, drawn, not atlasReady)
    if action == nil then return end
    -- The HUD getter can keep reporting the saved stock ID until
    -- this phone first reports the folder's own render target.
    local shown = entity_rt_id(phone.on)
    if shown == phone.rt then verified = phone.on end
    if (shown ~= phone.rt and (verified == phone.on or phone.was_rt < 0 or shown ~= phone.was_rt))
        or find_phone_entity() ~= phone.on then
        release_handset()
        return
    end
    if action.kind ~= "back" and not check_atlas(0, true) then return end
    if action.kind == "tap" then
        if action.held_ms ~= nil or type(action.x) ~= "number" or type(action.y) ~= "number" then return end
        for number, dot in dots do
            if action.x >= dot.left and action.x < dot.right and math.abs(action.y - dot.y) < dot.half then
                -- Change only the visible page. Never set ACT_ACCEPT.
                local column = (state.sel - 1) % PAGE_SIZE
                state.sel = math.min(#apps, (number - 1) * PAGE_SIZE + column + 1)
                return
            end
        end
        local hit = nil
        for idx, icon in icons do
            local dx, dy = (action.x - icon.x) / icon.rx, (action.y - icon.y) / icon.ry
            local label = math.abs(action.x - icon.x) < icon.half
                and action.y >= icon.top and action.y < icon.bottom
            -- Join each icon to its own label without growing into the next cell.
            local under = math.abs(dx) <= 1 and dy >= 1 and action.y < icon.top
            if dx * dx + dy * dy <= 1 or under or label then
                if hit ~= nil then return end
                hit = idx
            end
        end
        if hit then
            state.sel = hit
            pressed[ACT_ACCEPT] = true
        end
    elseif action.kind == "tab_left" or action.kind == "tab_right" then
        local delta = if action.kind == "tab_left" then -1 else 1
        local page = (state.sel - 1) // PAGE_SIZE + delta
        if page >= 0 and page * PAGE_SIZE < #apps then
            state.sel = math.min(#apps, state.sel + delta * PAGE_SIZE)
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
