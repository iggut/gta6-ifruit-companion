-- SPDX-License-Identifier: GPL-3.0-or-later
-- Optional Companion integration. All actions stay inside the wallpaper
-- script. The normal input loop still owns transitions and the quiet period.
local remote: any = { revision = 0, published = -1, sent = -1 }
-- Draw on the editor canvas only. The original Save path reads part()
-- from the source picture, so the controls never enter a wallpaper file.
local railLeft, railRight, railTop = 115, 575, 900
local function zoom_bar()
    local blue, grey = 0x193EA8, 0xBBC5DA
    local scale = if view.whole then 1 else view.zoom
    local position = math.floor(railLeft + (railRight - railLeft) * math.log(scale) / math.log(ZOOM_MAX) + 0.5)
    box(0, railTop, W, 102, 0xF3F3F5)
    box(railLeft, 946, railRight - railLeft, 8, grey)
    if position > railLeft then box(railLeft, 946, position - railLeft, 8, blue) end
    for _, x in { 56, W - 56 } do
        local color = if (x < W / 2 and scale <= 1) or (x > W / 2 and scale >= ZOOM_MAX) then 0x737D93 else blue
        box(x - 21, 946, 42, 8, color)
        if x > W / 2 then box(x - 4, 929, 8, 42, color) end
    end
    box(position - 15, 925, 30, 50, blue)
    box(position - 3, 937, 6, 26, 0xFFFFFF)
end

local function zoom_to(value: number)
    view.whole, view.zoom = false, math.clamp(value, 1, ZOOM_MAX)
    part()
end

local function slide(x: number)
    zoom_to(ZOOM_MAX ^ math.clamp((x - railLeft) / (railRight - railLeft), 0, 1))
end

local function drag_picture(p: any)
    if type(p.gesture) ~= "number" or type(p.x) ~= "number" or type(p.y) ~= "number"
        or type(p.to_x) ~= "number" or type(p.to_y) ~= "number"
        or not (p.x >= 0 and p.x <= W and p.y >= 0 and p.y <= H
            and p.to_x >= 0 and p.to_x <= W and p.to_y >= 0 and p.to_y <= H) then return end
    if remote.gesture ~= p.gesture then
        remote.gesture, remote.drag = p.gesture, nil
        if remote.hidden or p.y < railTop then
            view.whole = false
            part()
            remote.drag, remote.x, remote.y = "pan", view.x, view.y
        elseif p.y < 1000 and clock - view.touched > 0.6 then
            remote.drag = "zoom"
        end
    end
    if remote.drag == "zoom" then
        slide(p.to_x)
    elseif remote.drag == "pan" then
        local _, _, w, h = part()
        view.x = remote.x - (p.to_x - p.x) * w / W
        view.y = remote.y - (p.to_y - p.y) * h / H
        view.touched = clock
        part()
    end
end

local function report_screen()
    local current = if state then state .. ":" .. tostring(roll.page) .. ":" .. tostring(view.busy) else nil
    if current ~= remote.screen then
        remote.screen, remote.pending = current, nil
        remote.hidden, remote.gesture = false, nil
        remote.revision += 1
    end
    local full = state == "edit" and (remote.hidden or clock - view.touched <= 0.6)
    if current and (remote.published ~= remote.revision or remote.full ~= full or clock - remote.sent >= 0.25) then
        remote.full = full
        remote.published, remote.sent = remote.revision, clock
        pcall(vise.events.emit, "ifruit:wallpaper_v1", { revision = remote.revision, editor = state == "edit", full = full })
    end
end

vise.events.on("ifruit:wallpaper_input_v1", function(p: any)
    if type(p) ~= "table" or not state or p.revision ~= remote.revision or remote.pending then return end
    if clock < quiet or (state ~= "menu" and view.busy) then return end
    remote.pending, remote.time = p, clock
end)

local function remote_input()
    remote.key, remote.step = nil, nil
    local p = remote.pending
    remote.pending = nil
    if not p or p.revision ~= remote.revision or clock - remote.time > 0.2
        or clock < quiet or (state ~= "menu" and view.busy) or not state then return end
    if p.key == "B" then
        remote.key = "B"
        return
    end
    if state ~= "menu" and state ~= "roll" and state ~= "edit" then return end
    if state == "edit" and p.key == "drag" then
        drag_picture(p)
    elseif p.key == "A" or p.key == "LB" or p.key == "RB" or p.key == "X" then
        remote.key = p.key
    elseif p.key == "up" or p.key == "down" or p.key == "left" or p.key == "right" then
        remote.step = p.key
    elseif p.key == "tap" and type(p.x) == "number" and type(p.y) == "number" then
        local x, y = p.x, p.y
        if state == "roll" then
            local dx, dy, pitch = x - 27, y - TOP, TILE + GAP
            if dx < 0 or dy < 0 or dx >= pitch * 3 or dy >= pitch * 4
                or dx % pitch >= TILE or dy % pitch >= TILE then return end
            local i = dy // pitch * 3 + dx // pitch
            if i < roll.n then roll.i, remote.key = i, "A" end
        elseif state == "menu" and x >= 34 and x < W - 34 then
            local dy = y - 228
            if dy >= 0 and dy < 330 and dy % 110 < 90 then
                choice, remote.key = 1 + dy // 110, "A"
            end
        elseif state == "edit" then
            if remote.hidden then
                remote.hidden = false
            elseif clock - view.touched <= 0.6 then
                return
            elseif y < railTop then
                remote.hidden = true
            elseif y < 1000 then
                local scale = if view.whole then 1 else view.zoom
                if x < 100 then zoom_to(scale / (2 ^ (1 / 3)))
                elseif x > W - 100 then zoom_to(scale * (2 ^ (1 / 3)))
                else slide(x) end
            elseif y >= 1070 and y < 1140 then
                if x >= 100 and x < 326 then remote.key = "X"
                elseif x >= 335 and x < 455 then remote.key = "A"
                elseif x >= 466 and x < 602 then remote.key = "B" end
            elseif y >= 1010 and y < 1070 then
                if x >= 372 and x < 444 then remote.key = "LB"
                elseif x >= 445 and x < 519 then remote.key = "RB" end
            end
        end
    end
end
