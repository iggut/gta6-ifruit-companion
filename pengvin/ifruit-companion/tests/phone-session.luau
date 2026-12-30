-- SPDX-License-Identifier: GPL-3.0-or-later
-- Disposable PengVIn profile and copied save only. Use one phone.
-- See VISE.md for the actions. No simulated input or automatic answers.
local contact = assert(require("phone_comms").contact({
    id = "ifruit_session_qa", name = "Companion QA", callable = false, textable = false,
}))
local missed = "Call me after the test."
local index, active, elapsed = 0, false, 0
local function mark(event)
    vise.log("CALL_QA " .. tostring(index) .. " " .. event)
end

local function finish(_, reason)
    mark(reason)
    active, elapsed = false, 0
    if index == 7 and reason == "timeout" then
        local thread = contact:get_thread()
        local ok = #thread == 1 and thread[1].from == "contact" and thread[1].text == missed
            and contact:unread_count() == 1
        mark(if ok then "unread" else "mismatch")
    end
end

vise.on_tick(function(dt)
    elapsed += math.clamp(dt, 0, 0.25)
    if active then
        if elapsed >= 32 then
            mark("watchdog")
            contact:hangup()
        end
        return
    end
    if index >= 7 then return end
    -- Four calls over the native grid, then three after a manual stow.
    if vise.gameui.phone.is_open() ~= (index < 4) then
        elapsed = 0
        return
    end
    if elapsed < (if index == 0 then 13 else 4) then return end
    index += 1
    active, elapsed = true, 0
    if index == 3 or index == 4 then
        mark("outgoing")
        assert(contact:start_call({
            connect_ms = if index == 3 then 16000 else 7000,
            on_hangup = finish,
        }))
    else
        mark("incoming")
        assert(contact:call_incoming({
            timeout_ms = if index == 7 then 8000 else 20000,
            missed_text = if index == 7 then missed else false,
            on_answer = function() mark("answered") end,
            on_decline = function() mark("declined") end,
            on_hangup = finish,
        }))
    end
end)
