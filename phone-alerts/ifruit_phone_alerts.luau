-- SPDX-License-Identifier: GPL-3.0-or-later
-- Optional. Install this script only if you want generic phone alerts in game.
-- No device text, app names, contact data or notification history are accepted.
local bus, ui, clock = vise.events, vise.gameui, vise.time
if not (bus and ui and clock and ui.phone
    and type(bus.on) == "function" and type(bus.emit) == "function"
    and type(clock.clock) == "function" and type(ui.available) == "function"
    and type(ui.notice) == "function" and type(ui.phone.is_open) == "function"
    and type(vise.on_tick) == "function" and type(vise.on_unload) == "function") then
    return
end

local live, pulse, last = true, nil, nil
local function time()
    local ok, now = pcall(clock.clock)
    if ok and type(now) == "number" and now >= 0 and now < math.huge then return now end
    return nil
end

local function available()
    if not live then return false end
    local ok, ready = pcall(ui.available)
    if not ok or ready ~= true then return false end
    local read, open = pcall(ui.phone.is_open)
    return read and open == false
end

local function withdraw()
    if pulse then pcall(bus.emit, "ifruit:phone_alert_ready_v1", {ready=false}) end
    pulse = nil
end

local function receive(data)
    if type(data) ~= "table" or next(data) ~= nil or not pulse then return end
    local now = time()
    if not now or now < pulse or now - pulse >= .9 or not available()
        or (last and now - last < 30) then return end
    last = now
    local ok, id = pcall(ui.notice, "tip", "", "Phone notification", nil, 3)
    if not ok or type(id) ~= "number" or not (id > 0) then
        live = false
        withdraw()
    end
end

local subscribed, handle = pcall(bus.on, "ifruit:phone_alert_input_v1", receive)
if not subscribed or type(handle) ~= "number" or handle <= 0 or handle % 1 ~= 0 then return end
vise.on_tick(function()
    local now = time()
    if not now or not available() then withdraw() return end
    if pulse and now >= pulse and now - pulse < .3 then return end
    pulse = now
    pcall(bus.emit, "ifruit:phone_alert_ready_v1", {ready=true})
end)
vise.on_unload(function()
    live = false
    withdraw()
end)
