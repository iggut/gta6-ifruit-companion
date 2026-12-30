-- SPDX-License-Identifier: GPL-3.0-or-later
-- For a disposable profile with a copied save. See VISE.md.
-- Leave iFruit on standby after opening the native grid once.
local contact = assert(require("phone_comms").contact({
    id = "ifruit_session_qa", name = "Companion QA", callable = false, textable = false,
}))
local index, active, elapsed, opened = 0, false, 0, false
local function mark(event)
    vise.log("CALL_QA " .. tostring(index) .. " " .. event)
end
local function finish(_, reason)
    mark(reason)
    active, elapsed = false, 0
end
vise.on_tick(function(dt)
    local live = vise.gameui.phone.is_open()
    elapsed += math.clamp(dt, 0, 0.25)
    if active then
        if elapsed >= 35 then
            mark("watchdog")
            contact:hangup()
        end
        return
    end
    if live then opened = true; elapsed = 0; return end
    if not opened or index >= 15 or elapsed < 4 then return end
    index += 1
    active, elapsed = true, 0
    mark("incoming")
    assert(contact:call_incoming({
        timeout_ms = 20000, missed_text = false,
        on_answer = function() mark("answered") end,
        on_hangup = finish,
    }))
end)
