-- Disposable profile only. Open Palmshift Search, tap the input and start
-- typing. Expect one PhoneComms chime and preview without losing the draft.
local comms = require("phone_comms")
local contact = assert(comms.contact({
    id = "ifruit_test_marina",
    name = "Marina",
    callable = false,
    textable = false,
}))

-- Count down from the first report. Idle redraws and new search results
-- on the same screen should never start a second timer.
local timer, sent = nil, false
vise.events.on("ifruit:page_v1", function(d)
    -- Only page reports carry open. Navigation and action receipts share
    -- the topic but must neither cancel the countdown nor rearm a sent notice.
    if type(d) ~= "table" or d.app ~= "palmshift_rt" or type(d.open) ~= "boolean" then return end
    if not d.open or not d.catalog_search then
        timer, sent = nil, false
    elseif not sent and not timer then
        timer = 6
    end
end)
vise.on_tick(function(dt)
    if not timer then return end
    timer -= math.clamp(dt, 0, 0.25)
    if timer > 0 then return end
    timer, sent = nil, true
    vise.log("Catalog preview fixture: notifying")
    contact:notify("Meet by the pier.", {vibrate = false})
end)
