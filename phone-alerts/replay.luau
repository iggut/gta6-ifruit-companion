-- SPDX-License-Identifier: GPL-3.0-or-later
-- Run the actual opt-in script against synthetic VISE events, without a title.
local now, open, ready, shown, pulse = 100, false, true, 0, false
local tick, receive, unload
local vise = {
    time={clock=function() return now end},
    on_tick=function(cb) tick=cb end,
    on_unload=function(cb) unload=cb end,
    events={
        on=function(topic, cb)
            assert(topic == "ifruit:phone_alert_input_v1")
            receive=cb
            return 1
        end,
        emit=function(topic, data)
            assert(topic == "ifruit:phone_alert_ready_v1")
            pulse=data.ready
        end,
    },
    gameui={
        available=function() return ready end,
        phone={is_open=function() return open end},
        notice=function(kind, title, text, image, duration)
            assert(kind == "tip" and title == "" and text == "Phone notification")
            assert(image == nil and duration == 3)
            shown += 1
            return 1
        end,
    },
}
local function install()
-- SCRIPT
end
install()
tick()
assert(pulse and receive)
receive({body="not permitted"})
assert(shown == 0)
receive({})
receive({})
assert(shown == 1)
now += 29.99
tick()
receive({})
assert(shown == 1)
now += 1
open=true
tick()
receive({})
assert(shown == 1 and not pulse)
open=false
ready=false
tick()
receive({})
assert(shown == 1)
ready=true
now += 1
tick()
assert(pulse)
receive({})
assert(shown == 2)
now += 31
receive({})
assert(shown == 2)
tick()
vise.gameui.notice = function() return 0 end
receive({})
assert(not pulse)
now += 31
tick()
assert(not pulse)
unload()
assert(not pulse)
print("Generic phone alert: Luau replay passed")
