-- SPDX-License-Identifier: GPL-3.0-or-later
-- Optional Companion integration. All actions stay inside the wallpaper
-- script. The normal input loop still owns transitions and the quiet period.
local remote: any = { revision = 0, published = -1, sent = -1 }
local function report_screen()
    local current = if state then state .. ":" .. tostring(roll.page) .. ":" .. tostring(view.busy) else nil
    if current ~= remote.screen then
        remote.screen, remote.pending = current, nil
        remote.revision += 1
    end
    if current and (remote.published ~= remote.revision or clock - remote.sent >= 0.25) then
        remote.published, remote.sent = remote.revision, clock
        pcall(vise.events.emit, "ifruit:wallpaper_v1", { revision = remote.revision })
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
    if p.key == "A" or p.key == "LB" or p.key == "RB" or p.key == "X" then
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
        elseif state == "edit" and clock - view.touched > 0.6 then
            if y >= 1070 and y < 1140 then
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
