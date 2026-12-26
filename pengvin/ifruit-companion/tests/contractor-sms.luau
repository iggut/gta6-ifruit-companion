-- Replay the installed Contractor's notice functions with a local UI and bus.
local CONFIG = {app_name = "CONTRACTOR", texts = "tip"}
local clock, sent, shown, cancelled = 0, {}, {}, {}
local accept = {tip = true, card = true}
local function log() end
local vise = {events = {emit = function(topic, payload)
    table.insert(sent, {topic, payload})
end}}
local G = {
    notice = function(kind, title, body, _, secs)
        if not accept[kind] then return false end
        table.insert(shown, {kind, title, body, secs})
        return #shown
    end,
    cancel = function(id) table.insert(cancelled, id) end,
}
-- INSERT NOTICES

local function step()
    clock += 4
    tip_step()
end
local function check(index, body)
    assert(#sent == index and sent[index][1] == "ifruit:notice_v1")
    local p = sent[index][2]
    assert(p.id == "contractor" and p.name == CONFIG.app_name and p.body == body)
end

sms("Contract complete", 12)
tell("CONTRACTOR: ordinary tip", 8)
assert(#sent == 0)
step()
check(1, "Contract complete")
assert(shown[1][3] == "CONTRACTOR: Contract complete" and shown[1][4] == 12)
tip_step()
assert(#shown == 1)
step()
assert(#sent == 1 and #shown == 2 and cancelled[1] == 1)

-- The original four-slot queue discards the oldest item on overflow.
sms("Dropped")
for i = 1, 4 do tell("Hint " .. i) end
for i = 1, 4 do step() end
assert(#sent == 1 and #shown == 6)

CONFIG.texts = "card"
sms("Card")
check(2, "Card")
assert(shown[7][1] == "card" and shown[7][2] == CONFIG.app_name)
accept.card = false
sms("Fallback")
assert(#sent == 2)
step()
check(3, "Fallback")
accept.tip = false
sms("Both failed")
step()
assert(#sent == 3 and #shown == 8)

-- The game still gets its notices without a working companion.
accept.card = true
vise.events = nil
sms("No bus")
vise.events = {emit = function() error("bus offline") end}
sms("Broken bus")
assert(#sent == 3 and #shown == 10)
print("Contractor confirmed SMS, queue overflow, card fallback and missing bus passed")
