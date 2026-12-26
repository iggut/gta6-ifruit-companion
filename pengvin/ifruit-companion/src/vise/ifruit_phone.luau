-- Local to an app's VM. All coordinates refer to the streamed handset.
-- Call step or poll once per active menu tick and close on every exit.
local API = {}
local buttons = {
    up = true, down = true, left = true, right = true,
    accept = true, back = true, tab_left = true, tab_right = true,
}
local function normalized(n)
    return type(n) == "number" and n >= 0 and n <= 1
end
-- Rebuild alongside the artwork, using the app's own drawing coordinates.
-- A gap or an overlapping pair never resolves to a default selection.
function API.layout()
    local regions, width, height = {}, 0, 0
    local landscape = false
    local function begin(w, h, wideTarget)
        table.clear(regions)
        width, height = w, h
        -- Use the physical target's orientation when the menu uses a
        -- different aspect ratio for its own drawing coordinates.
        landscape = if wideTarget == nil then w > h else wideTarget == true
    end
    local function add(x, y, w, h, kind, item)
        if w > 0 and h > 0 and buttons[kind] then
            table.insert(regions, {x, y, x + w, y + h, kind, item})
        end
    end
    local function hit(x, y)
        if not normalized(x) or not normalized(y) or width <= 0 or height <= 0 then return nil end
        if landscape then x, y = y, 1 - x end
        x, y = x * width, y * height
        local found
        for _, r in ipairs(regions) do
            if x >= r[1] and y >= r[2] and x < r[3] and y < r[4] then
                if found then return nil end
                found = r
            end
        end
        if found then return found[5], found[6] end
        return nil
    end
    return { begin = begin, add = add, hit = hit }
end
function API.bind(name, options)
    local tapSelect = type(options) == "table" and options.tap_select == true
    local settleHomeBack = type(options) == "table" and options.settle_home_back == true
    local target, page, challenge, revision = -1, nil, 0, 0
    local inbox, seq, age, reply = {}, 0, 0, false
    local repaint, restricted, paging = false, false, false
    -- A static page can need another draw before the first input probe.
    -- Consume the request only when the active menu is ready to repaint.
    local function needs_paint()
        local requested = repaint
        repaint = false
        return requested
    end
    local function report(open)
        if challenge ~= 0 then
            pcall(vise.events.emit, "ifruit:page_v1", {
                app = name, target = target, challenge = challenge, revision = revision, open = open,
                tap_select = tapSelect and not restricted, back_only = restricted,
                swipe_pages = paging,
                settle_home_back = settleHomeBack,
            })
        end
    end
    local function close()
        if target >= 0 then report(false) end
        target, page, challenge, seq, reply = -1, nil, 0, 0, false
        repaint, restricted, paging = false, false, false
        table.clear(inbox)
    end
    local function receive(d)
        if type(d) ~= "table" or target < 0 or d.target ~= target then return end
        if d.kind == "repaint" then
            repaint = true
            return
        end
        if type(d.challenge) ~= "number" then return end
        if d.kind == "probe" then
            if d.repaint == true then repaint = true end
            if challenge ~= d.challenge then
                challenge, seq = d.challenge, 0
                table.clear(inbox)
            end
            age, reply = 0, true
        elseif challenge ~= 0 and d.challenge == challenge and d.app == name
            and d.revision == revision and type(d.seq) == "number"
            and d.seq > seq and #inbox < 4 then
            seq = d.seq
            if not restricted or d.kind == "back" then table.insert(inbox, d) end
        end
    end
    pcall(vise.events.on, "ifruit:handset_v1", receive)
    -- A change in the available controls invalidates queued actions even
    -- when a loading screen and its menu use the same token.
    local function poll(rt, token, backOnly)
        if type(rt) ~= "number" or rt < 0 or rt > 2147483647 or rt % 1 ~= 0 or token == nil then
            if target >= 0 then close() end
            return nil
        end
        if target ~= rt then close() end
        backOnly = backOnly == true
        local pages = not backOnly and type(options) == "table" and options.swipe_pages == true
        if target ~= rt or token ~= page or restricted ~= backOnly or paging ~= pages then
            target, page, revision, reply = rt, token, revision + 1, true
            restricted, paging = backOnly, pages
            table.clear(inbox)
        end
        age += 1
        if age > 45 then
            challenge = 0
            table.clear(inbox)
        end
        if reply then
            reply = false
            report(true)
        end
        if #inbox > 0 then return table.remove(inbox, 1) end
        return nil
    end
    -- Merge one press only at the owning menu's dispatch point. Closing
    -- revokes the host queue and any held gesture as well as our inbox.
    local function step(rt, drawn, current, blocked, allowed, hit)
        if blocked ~= false or drawn == nil or drawn ~= current or type(allowed) ~= "table" then
            close()
            return nil
        end
        local action = poll(rt, drawn)
        if not action then return nil end
        local kind, item, held = action.kind, nil, 0
        if kind == "tap" then
            if type(hit) ~= "function" or not normalized(action.x) or not normalized(action.y) then
                return nil
            end
            kind, item = hit(action.x, action.y)
            if type(action.held_ms) == "number" and action.held_ms >= 800
                and action.held_ms <= 30000 then held = action.held_ms end
        end
        if buttons[kind] and allowed[kind] == true then return kind, item, held end
        return nil
    end
    return { poll = poll, close = close, step = step, needs_paint = needs_paint }
end
return API
