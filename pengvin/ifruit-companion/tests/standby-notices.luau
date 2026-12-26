-- Manual fixture for a disposable PengVIn profile with VISE 0.9.10.
-- Copy to .pengvin/data/vise/user-scripts in the test mods directory.
-- Open and stow iFruit. The Android app must stay in the foreground.
-- Expect a notice, a simulated incoming call and then a clear screen.
-- This file is excluded from the installed companion package.
local comms = require("phone_comms")
local contact = comms.contact({
    id = "ifruit_test_marina",
    name = "Marina",
    callable = false,
    textable = false,
})
assert(contact, "Unable to create the temporary PhoneComms contact")

local function callEvent(topic)
    -- Exercise both events without initiating a call or answering one.
    vise.events.emit(topic, {id = "ifruit_test_marina", name = "Marina", direction = "in"})
end

local active, elapsed, phase = false, 0, 0
vise.on_tick(function(dt)
    local open = vise.gameui.phone.is_open()
    if open then
        if phase == 3 then callEvent("vise.phone.call_ended") end
        active, phase, elapsed = true, 0, 0
        return
    end
    if active then
        active, phase = false, 1
    end
    if phase == 0 then return end
    elapsed += math.clamp(dt, 0, 0.25)
    if phase == 1 and elapsed >= 3 then
        phase = 2
        assert(contact:notify("Meet me by the boats at sunset.", {sound = false, vibrate = false}))
    elseif phase == 2 and elapsed >= 10 then
        phase = 3
        callEvent("vise.phone.call_started")
    elseif phase == 3 and elapsed >= 17 then
        phase = 0
        callEvent("vise.phone.call_ended")
    end
end)
