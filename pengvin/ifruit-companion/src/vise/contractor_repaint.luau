-- The periodic full refresh clears an entire band before its text can fit
-- in a single frame. Instead, repair horizontal strips in painter's order.
-- Each frame includes every layer it touches, including the background.
local function repair_strips(boxes)
    local budget = M.BOXES
    if #boxes <= budget * 7 then return boxes end
    local starts, ends = {}, {}
    for i = 1, #boxes, 7 do
        local top = math.floor(boxes[i+1])
        local bottom = math.ceil(boxes[i+1] + boxes[i+3])
        if top < 0 or bottom > H or bottom <= top then return boxes end
        starts[top] = (starts[top] or 0) + 1
        ends[bottom] = (ends[bottom] or 0) + 1
    end

    -- Count a rectangle once per strip. A rectangle crossing a cut must
    -- appear in both batches. Keep the original batches for a row that
    -- cannot fit by itself.
    local cuts, strip, offsets, last = {0}, {}, {1}, {}
    local count, active = 0, 0
    for y = 0, H-1 do
        local incoming = starts[y] or 0
        active -= ends[y] or 0
        if count + incoming > budget then
            if active + incoming > budget then return boxes end
            local first = offsets[#cuts]
            last[first] = first + count*7 - 1
            table.insert(offsets, first + count*7)
            table.insert(cuts, y)
            count = active
        end
        count += incoming
        active += incoming
        strip[y] = #cuts
    end
    table.insert(cuts, H)

    local out = table.create(offsets[#offsets] + count*7 - 1)
    for i = 1, #boxes, 7 do
        local y, bottom = boxes[i+1], boxes[i+1] + boxes[i+3]
        local n = strip[math.floor(y)]
        while y < bottom do
            local edge = math.min(bottom, cuts[n+1])
            local at = offsets[n]
            table.move(boxes, i, i+6, at, out)
            out[at+1], out[at+3] = y, edge - y
            offsets[n] += 7
            y, n = edge, n + 1
        end
    end
    return out, last
end
