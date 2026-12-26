-- Manual fixture for a disposable VISE profile only. No contact or job
-- outside this test receives a response. Open iFruit once and stow it.
local contact = assert(require("phone_comms").contact({
    id = "ifruit_test_marina", name = "Marina", callable = true,
}))
local offers = assert(require("ifruit_phone").offer("Harbor Club"))
local questions = {
    "The sunset cruise has two seats left. Want to join?",
    "The sailing lesson starts at noon. Save a spot?",
    "Join the crew for a beach cleanup on Saturday?",
}
local opened, elapsed, nextAt, index = false, 0, 4, 0
local item, deadline, interruptAt
local function note(event)
    vise.log("iFruit offer test " .. index .. " " .. event)
end
vise.on_unload(offers.close)
vise.on_tick(function(dt)
    if not opened then
        opened = vise.gameui.phone.is_open()
        return
    end
    if not item and (index >= #questions or vise.gameui.phone.is_open()) then return end
    elapsed += math.clamp(dt, 0, 0.25)
    if not item then
        if elapsed < nextAt then return end
        index += 1
        item, deadline = {}, elapsed + 60
        if index == 1 then interruptAt = elapsed + 10 end
        assert(contact:notify(questions[index], {vibrate = false}))
        note("opened")
    end
    if interruptAt and elapsed >= interruptAt then
        interruptAt = nil
        local ok = contact:call_incoming({
            timeout_ms = 25000, missed_text = false,
            on_hangup = function(_, reason) note("call ended " .. tostring(reason)) end,
        })
        note(if ok then "call ringing" else "call unavailable")
    end
    -- Floating-point cancellation can put the very first sample just over 60.
    local seconds = math.min(60, math.ceil(deadline - elapsed))
    local answer = offers.step(item, "Marina", questions[index], seconds, false)
    if answer or seconds <= 0 then
        note(answer or "expired")
        offers.close()
        item, interruptAt, nextAt = nil, nil, elapsed + 4
    end
end)
