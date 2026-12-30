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
        if w > 0 and h > 0 and (buttons[kind] or kind == "adjust") then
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
    local pollReceipts = type(options) == "table" and options.poll_receipts == true
    local actionReceipts = pollReceipts or (type(options) == "table" and options.action_receipts == true)
    local settleHomeBack = type(options) == "table" and options.settle_home_back == true
    local target, page, challenge, revision = -1, nil, 0, 0
    local inbox, seq, age, reply = {}, 0, 0, false
    local repaint, restricted, paging, scrolling, adjusting = false, false, false, false, false
    local capturing, catalog = false, nil
    local localOnly, localSeq = false, 0
    local physicalCue
    local function navigation(kind)
        if challenge == 0 or not actionReceipts or restricted then return end
        if kind ~= "move" and kind ~= "select" and kind ~= "back" then return end
        localSeq += 1
        pcall(vise.events.emit, "ifruit:page_v1", {
            app=name, target=target, challenge=challenge, revision=revision,
            local_seq=localSeq, navigation=kind,
        })
    end
    local function moved() navigation("move") end
    local scrollSeq, probeSeq = nil, nil
    local pendingScroll
    local function reportScroll(id)
        pcall(vise.events.emit, "ifruit:page_v1", {
            app=name, target=target, challenge=challenge, revision=revision, scroll_seq=id,
        })
    end
    local function scrolled()
        if scrollSeq == nil then return end
        local id = scrollSeq
        scrollSeq = nil
        reportScroll(id)
    end
    -- Transfer this tick's receipt to a worker callback. Only a result
    -- for the same live page and the most recent action can play a click.
    local function defer_scroll()
        local id = scrollSeq
        if id == nil or id ~= seq then return nil end
        scrollSeq = nil
        local function accepted()
            if pendingScroll ~= accepted then return end
            pendingScroll = nil
            reportScroll(id)
        end
        pendingScroll = accepted
        return accepted
    end
    -- A static page can need another draw before the first input probe.
    -- Consume the request only when the active menu is ready to repaint.
    local function needs_paint()
        local requested = repaint
        repaint = false
        return requested
    end
    -- Rendering hint only. Poll ages out probes, and close clears them.
    local function recent_probe()
        return challenge ~= 0
    end
    local function report(open)
        if challenge ~= 0 then
            pcall(vise.events.emit, "ifruit:page_v1", {
                app = name, target = target, challenge = challenge, revision = revision, open = open,
                tap_select = tapSelect and not restricted, back_only = restricted,
                key_capture = capturing,
                catalog_search = catalog,
                swipe_pages = paging,
                swipe_rows = scrolling,
                swipe_values = adjusting,
                settle_home_back = settleHomeBack,
                action_receipts = actionReceipts or nil,
                local_only = localOnly or nil,
                probe_seq = probeSeq,
            })
        end
    end
    local function close()
        pendingScroll = nil
        physicalCue = nil
        scrollSeq = nil
        probeSeq = nil
        if target >= 0 then report(false) end
        target, page, challenge, seq, reply = -1, nil, 0, 0, false
        repaint, restricted, paging, scrolling, adjusting = false, false, false, false, false
        capturing, catalog, localOnly = false, nil, false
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
                pendingScroll = nil
                physicalCue = nil
                scrollSeq = nil
                challenge, seq = d.challenge, 0
                table.clear(inbox)
            end
            probeSeq = if type(d.probe_seq) == "number" then d.probe_seq else nil
            age, reply = 0, true
        elseif not localOnly and challenge ~= 0 and d.challenge == challenge and d.app == name
            and d.revision == revision and type(d.seq) == "number"
            and d.seq > seq and #inbox < 4 then
            pendingScroll = nil
            seq = d.seq
            if (d.kind == "adjust_left" or d.kind == "adjust_right")
                and (not adjusting or not normalized(d.x) or not normalized(d.y)) then return end
            if d.kind == "catalog_search" and (not catalog or type(d.query) ~= "string"
                or #d.query > 20 or string.find(d.query, "[^A-Z0-9 %-]")) then return end
            if d.kind == "scroll" and (not scrolling or type(d.rows) ~= "number"
                or d.rows % 1 ~= 0 or d.rows == 0 or math.abs(d.rows) > 5) then return end
            if not restricted or d.kind == "back" then
                if actionReceipts and type(d.probe_seq) == "number" then probeSeq = d.probe_seq end
                table.insert(inbox, d)
            end
        end
    end
    pcall(vise.events.on, "ifruit:handset_v1", receive)
    -- A change in the available controls invalidates queued actions even
    -- when a loading screen and its menu use the same token.
    local function poll(rt, token, backOnly, keyCapture, physical)
        physicalCue = nil
        physical = physical == true
        scrollSeq = nil
        if type(rt) ~= "number" or rt < 0 or rt > 2147483647 or rt % 1 ~= 0 or token == nil then
            if target >= 0 then close() end
            return nil
        end
        if target ~= rt then close() end
        backOnly = backOnly == true
        keyCapture = backOnly and keyCapture == true
        local pages = not backOnly and type(options) == "table" and options.swipe_pages == true
        local rows = not backOnly and type(options) == "table" and options.swipe_rows == true
        local values = not backOnly and type(options) == "table"
            and (options.swipe_values == "on_page" or (not pages and options.swipe_values == true))
        -- Fixed bounds in thousandths of the screen, reused until the
        -- painted field changes. Never opt a chat or private editor into this bus.
        local box = if actionReceipts and not backOnly and not tapSelect
            and type(options.catalog_search) == "table" then options.catalog_search else nil
        if target ~= rt or token ~= page or catalog ~= box or localOnly ~= physical
            or restricted ~= backOnly or paging ~= pages
            or scrolling ~= rows or adjusting ~= values or capturing ~= keyCapture then
            pendingScroll = nil
            target, page, revision, reply = rt, token, revision + 1, true
            restricted, paging, scrolling, adjusting = backOnly, pages, rows, values
            capturing, catalog, localOnly = keyCapture, box, physical
            table.clear(inbox)
        end
        age += 1
        if age > 45 then
            pendingScroll = nil
            challenge = 0
            table.clear(inbox)
        end
        -- An action can replace a scheduled probe on a slow frame. Report
        -- the page only after poll has checked its current token and controls.
        if reply or (actionReceipts and #inbox > 0) then
            reply = false
            report(true)
            probeSeq = nil
        end
        if #inbox > 0 then
            local action = table.remove(inbox, 1)
            if action.kind == "scroll" then scrollSeq = action.seq end
            return action
        end
        return nil
    end
    -- Use instead of step on a physical press or hold. The callback is
    -- valid for one dispatch and never acknowledges a handset gesture.
    local function physical(rt, drawn, current)
        if not actionReceipts or drawn == nil or drawn ~= current then
            close()
            return nil
        end
        poll(rt, drawn, false, false, true)
        if not localOnly or challenge == 0 then return nil end
        local function play(kind)
            if physicalCue ~= play then return end
            physicalCue = nil
            navigation(kind)
        end
        physicalCue = play
        return play
    end
    -- Opt-in menus confirm the exact hit after dispatch, before rendering.
    -- Keep the original identity even if a worker answers on a later tick.
    local function confirmation(action, resolved)
        local tap = action.kind == "tap"
        local receipt = table.freeze({
            app=name, target=target, challenge=challenge, revision=revision, action_seq=action.seq,
        })
        local sent = false
        local function confirm(hit)
            if sent or target ~= receipt.target or challenge ~= receipt.challenge
                or revision ~= receipt.revision then return end
            sent = true
            -- Raw poll users resolve the hit themselves. Keep the immutable
            -- worker receipt intact, including for older native callers.
            local report = receipt
            if tap and (resolved or hit) == "back" then
                report = table.clone(receipt)
                report.tap_back = true
                table.freeze(report)
            end
            pcall(vise.events.emit, "ifruit:page_v1", report)
        end
        return confirm, receipt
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
        if kind == "catalog_search" then
            if catalog and allowed.catalog_search == true then
                return kind, action.query, 0, confirmation(action, kind)
            end
            return nil
        end
        if kind == "scroll" then
            if allowed.scroll == true then return kind, action.rows, 0 end
            scrollSeq = nil
            return nil
        end
        if kind == "adjust_left" or kind == "adjust_right" then
            if type(hit) ~= "function" then return nil end
            local role, targetItem = hit(action.x, action.y, kind)
            if role == "adjust" then
                kind, item = if kind == "adjust_left" then "left" else "right", targetItem
            elseif paging then
                kind = if kind == "adjust_left" then "tab_right" else "tab_left"
            else
                return nil
            end
        elseif kind == "tap" then
            if type(hit) ~= "function" or not normalized(action.x) or not normalized(action.y) then
                return nil
            end
            kind, item = hit(action.x, action.y)
            if type(action.held_ms) == "number" and action.held_ms >= 800
                and action.held_ms <= 30000 then held = action.held_ms end
        end
        if buttons[kind] and allowed[kind] == true then
            if actionReceipts then return kind, item, held, confirmation(action, kind) end
            return kind, item, held
        end
        return nil
    end
    -- Raw input users do their own hit testing. Keep the one-result poll
    -- contract unless the caller opted into confirming its own dispatch.
    local function pollConfirmed(...)
        local action = poll(...)
        if not action or action.kind == "scroll" then return action end
        return action, confirmation(action)
    end
    return { poll = if pollReceipts then pollConfirmed else poll, close = close, step = step, needs_paint = needs_paint,
        recent_probe = recent_probe, scrolled = scrolled, defer_scroll = defer_scroll,
        physical = physical, navigation = navigation, moved = moved }
end

-- Bind once per app. After local input, step(liveTable, name, body, seconds,
-- localBusy) returns at most one accept / later / decline. Keep the same
-- table while the offer is live. Pass nil on withdrawal and close on unload.
-- Use a short ASCII label and UTF-8 strings of at most 64 and 240 bytes.
function API.offer(app)
    local bus, time = vise.events, vise.time
    if type(app) ~= "string" or #app > 24 or not app:match("^[A-Za-z0-9 _%-]+$")
        or app:sub(1,1) == " " or app:sub(-1) == " "
        or type(bus) ~= "table" or type(bus.on) ~= "function"
        or type(bus.emit) ~= "function" or type(time) ~= "table"
        or type(time.clock) ~= "function" then return nil end
    local function now()
        local ok, t = pcall(time.clock)
        if ok and type(t) == "number" and t >= 0 and t < math.huge then return t end
    end
    local current
    local function fresh(c, revision, t)
        if not t or t < c.seen then return false end
        local age = t - c.at
        return age <= 0.5 and (revision == c.revision
            or (age <= 0.1 and c.previousAt ~= nil and revision == c.revision - 1))
    end
    -- The host checks the revision on socket receipt. Reconstruct that
    -- instant against this exact report, never against a newer request.
    local function admitted(c, d, t)
        if not t or t < c.seen then return false end
        local renewed = d.renewed_ms ~= nil
        local ms = if renewed then d.renewed_ms else d.received_ms
        if ms == nil then return fresh(c, d.revision, t) end -- older host
        if type(ms) ~= "number" or ms % 1 ~= 0 or ms < 0 then return false end
        local previous = c.previousAt and d.revision == c.revision - 1
        local at = c.at
        if renewed then
            if not previous or d.received_ms ~= nil or ms > 100 then return false end
        else
            if ms > 500 then return false end
            if previous then
                at = c.previousAt
                if at + ms / 1000 > c.at then return false end
            elseif d.revision ~= c.revision then return false end
        end
        local delay = t - at - ms / 1000
        return delay >= 0 and delay < 0.251 -- host rounds down to milliseconds
    end
    local function receive(d)
        local c = current
        if not c or c.pending or type(d) ~= "table" or d.app ~= app or d.owner ~= c.owner
            or (d.action ~= "accept" and d.action ~= "later" and d.action ~= "decline") then return end
        local t = now()
        if admitted(c, d, t) then
            local timed = d.received_ms ~= nil or d.renewed_ms ~= nil
            c.pending = { action=d.action, revision=d.revision, at=t, timed=timed }
        end
    end
    local start = now()
    if not start then return nil end
    local ok, token = pcall(bus.on, "ifruit:offer_input_v1", receive)
    if not ok or type(token) ~= "number" or token <= 0 or token % 1 ~= 0 then return nil end
    -- VISE gives each subscription a new token. Mix in the clock across
    -- VM restarts without touching the mod's random number sequence.
    local nonce = (math.floor((start % 4096) * 1000000) + (token % 65536) * 65537) % 4294967295
    local function report(c, seconds)
        c.revision += 1
        pcall(bus.emit, "ifruit:offer_v1", {
            app=app, owner=c.owner, revision=c.revision, name=c.name, body=c.body,
            seconds=seconds, phase=if seconds == 0 then "closed" else "open",
        })
    end
    local function close()
        local c = current
        current = nil
        if c then report(c, 0) end
    end
    local function step(item, name, body, seconds, localBusy)
        if localBusy ~= false or type(item) ~= "table" or type(name) ~= "string" or #name > 64
            or type(body) ~= "string" or #body > 240 or type(seconds) ~= "number"
            or seconds < 1 or seconds > 3600 or seconds % 1 ~= 0 then
            close()
            return nil
        end
        local t = now()
        if not t then close() return nil end
        local c = current
        if not c or not rawequal(c.item, item) or c.name ~= name or c.body ~= body
            or t < c.seen or (c.pending and t < c.pending.at) then
            close()
            if not name:find("%S") or not body:find("%S") then return nil end
            nonce = nonce % 4294967295 + 1
            current = {item=item, owner=nonce, name=name, body=body, revision=0, at=t, seen=t}
            report(current, seconds)
            return nil
        end
        c.seen = t
        local p = c.pending
        c.pending = nil
        if p and t >= p.at and t - p.at <= 0.1 and (p.timed or fresh(c, p.revision, t)) then
            close()
            return p.action
        end
        if t - c.at >= 0.4 then
            c.previousAt = if t - c.at <= 0.5 then c.at else nil
            c.at = t
            report(c, seconds)
        end
        return nil
    end
    return {step=step, close=close}
end
return API
