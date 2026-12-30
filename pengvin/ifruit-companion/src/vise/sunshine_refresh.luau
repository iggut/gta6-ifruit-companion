-- Only the stock 0.23.1 worker redraws an unchanged status here. A frame
-- number identifies a picture. The page token identifies its controls.
-- Keep at most one answered snapshot and one reply awaiting its draw.
local pageToken, statusFrame, pendingStatus
local function forgetStatus()
    statusFrame, pendingStatus = nil, nil
end

-- Events contain JSON values, including packed strings. Check both key
-- sets. Bound the work even if a mod supplies a much larger nested table.
local function sameStatus(a, b)
    local budget = 1024
    local function equal(x, y, depth)
        if type(x) ~= "table" then return x == y end
        if depth == 0 or type(y) ~= "table" then return false end
        for k, v in x do
            budget -= 1
            if budget < 0 or not equal(v, y[k], depth - 1) then return false end
        end
        for k in y do
            if x[k] == nil then return false end
        end
        return true
    end
    return equal(a, b, 8)
end

local function statusReply(msg, poll)
    if not poll or pendingStatus or next(calls) or not compatible or direct
        or msg.ok ~= true or type(msg.v) ~= "table" or msg.v.open ~= true
        or not rt.attached or rt.restoring or closing or lost_at then
        forgetStatus()
        return
    end
    pendingStatus = {value = msg.v, at = vise.time.clock()}
end

local function statusDraw(msg)
    local old, reply = statusFrame, pendingStatus
    forgetStatus()
    local now = vise.time.clock()
    -- The worker pads the same W x H canvas with 0..63 extra columns
    -- and 0..127 rows to avoid texture reuse. Validate its size sequence.
    local padding = msg.seq % 8192
    if reply and compatible and not direct and msg.seq == newest_seq + 1
        and msg.w == W + math.floor(padding / 128) and msg.h == H + padding % 128
        and now >= reply.at and now - reply.at < 0.25 then
        statusFrame = reply
        if old and reply.at - old.at >= 1 and reply.at - old.at < 2
            and sameStatus(old.value, reply.value) then return end
    end
    pageToken = msg.seq
end
