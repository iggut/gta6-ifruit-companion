-- Optional, for a disposable VISE profile and copied save only. Place in
-- .pengvin/data/vise/user-scripts. Open iFruit, stow, then leave Android open.
-- Answer and end the first call. Decline the second. The VISE log records
-- which callbacks actually ran. No call is answered automatically.
local contact = assert(require("phone_comms").contact({
    id = "ifruit_call_test", name = "Marina", callable = true,
}))
local opened, count, waiting, elapsed = false, 0, false, 0
local function mark(event)
    vise.log("iFruit test call " .. tostring(count) .. " " .. event)
end
vise.on_tick(function(dt)
    if count >= 2 then return end
    if not opened then
        opened = vise.gameui.phone.is_open()
        return
    end
    if waiting then return end
    if vise.gameui.phone.is_open() then elapsed = 0 return end
    elapsed += math.clamp(dt, 0, 0.25)
    if elapsed < 4 then return end
    count += 1
    elapsed, waiting = 0, true
    local ok = contact:call_incoming({
        timeout_ms = 30000, missed_text = false,
        on_answer = function() mark("answered") end,
        on_decline = function() mark("declined") end,
        on_hangup = function(_, reason)
            mark("ended " .. tostring(reason))
            waiting = false
        end,
    })
    mark(if ok then "requested" else "refused")
end)
