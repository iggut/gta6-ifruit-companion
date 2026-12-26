-- Manual test only. Use a disposable PengVIn profile and a copy of a save.
-- Put in .pengvin/data/vise/user-scripts with VISE 0.9.10. Open iFruit,
-- stow it and leave Android in the foreground. One run per script load.
local contact = assert(require("phone_comms").contact({
    id = "ifruit_audio_test",
    name = "Marina",
    textable = true,
    callable = true,
}))

local opened, time, step = false, 0, 0
vise.on_tick(function(dt)
    if step == 0 then
        if vise.gameui.phone.is_open() then
            opened = true
        elseif opened then
            step = 1
        end
        return
    end
    if step == 6 then return end
    time += math.clamp(dt, 0, 0.25)
    if step == 1 and time >= 3 then
        step = 2
        assert(contact:notify("Quiet at the marina.", {sound = false, vibrate = false}))
    elseif step == 2 and time >= 9 then
        step = 3
        assert(contact:send_text("See you at the docks.", {vibrate = false}))
    elseif step == 3 and time >= 15 then
        step = 4
        assert(contact:call_incoming())
    elseif step == 4 and time >= 19 then
        step = 5
        assert(contact:answer())
    elseif step == 5 and time >= 22 then
        step = 6
        assert(contact:hangup())
    end
end)
