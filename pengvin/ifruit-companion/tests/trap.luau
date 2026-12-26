-- Offline TRAP test. The installed menu receives the SDK's real events.
-- All rendering, keyboard, controller and gameplay calls stay local.
local function exercise(scenario)
    local handlers, ticks, actions = {}, {}, {}
    local target, hand, clock = 35, "phone", 0
    local batches = 0
    local held, ack, unload, pendingSelect, pressed
    local moves = {}
    local underlay = scenario == "underlay"
    local function emit(name, value)
        if name == "ifruit:page_v1" then
            if value.scroll_seq then table.insert(moves, value) else ack = value end
        end
        if name == "drug_cmd" then table.insert(actions, value) end
        if name == "drug_gfx" and string.sub(value, 1, 6) == "B 321 " then batches += 1 end
        if handlers[name] then handlers[name](value) end
        return 1
    end
    local function call(name, _signature, a, b, c)
        if name == "PLAYER::PLAYER_PED_ID" then return "player" end
        if name == "PED::IS_PED_RUNNING_MOBILE_PHONE_TASK" or name == "PED::IS_PED_ON_FOOT" then return true end
        if name == "MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED" then return 9 end
        if name == "GRAPHICS::GET_ACTUAL_SCREEN_RESOLUTION" then
            buffer.writei32(a,0,1280)
            buffer.writei32(b,0,720)
        end
        if name == "MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED" or name == "ENTITY::GET_ENTITY_MODEL" then return 111 end
        if name == "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" then return hand end
        if name == "ENTITY::GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS" then return 1,2,3 end
        if name == "GRAPHICS::_ALLOCATE_RENDER_TARGET" then return 321 end
        if name == "GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY" then target = c return c end
        if name == "HUD::_GET_ENTITY_RENDER_TARGET_ID" then return if underlay then 35 else target end
        if name == "MISC::GET_GAME_TIMER" then return clock * 30 end
    end
    local vise = {
        events = { on=function(name,f) handlers[name] = f end, emit=emit },
        ui = { available=function() return true end, on_hud=function() end },
        log = function(s) if string.find(s,"drawing failed",1,true) then error(s) end end,
        input = { is_key_down=function(k) return k == pressed or (k == 0x5E and scenario ~= "slow") end },
        native = { handle_valid=function(e) return e ~= nil end, call=call },
        on_unload = function(f) unload = f end,
        on_tick = function(f) table.insert(ticks,f) end,
        gameui = { phone={ is_open=function() return true end } },
    }
    local function sdk()
-- INSERT SDK
    end
    -- A Select polled separately from the physical key state.
    local selector = {
        hold=function(want) held = want end,
        off=function() held = false end,
        take=function(key)
            local result = key or pendingSelect
            pendingSelect = false
            return result
        end,
    }
    -- Mock the optional LINE helper with a two-press destructive action.
    local armed = false
    local function confirm()
        return {
            row=function(add, icons)
                add(icons.dot, armed and "Confirm" or "Review", "", armed and "ui|burn2" or "ui|burn")
            end,
            press=function(cmd, _, send)
                if armed and cmd == "ui|burn2" then send("confirmed") end
                armed = not armed
            end,
        }
    end
    local function require(name)
        if name == "ifruit_phone" and scenario ~= "missing" then return sdk() end
        if name == "drug_select" then return selector end
        if name == "drug_burner" then return {menu=confirm} end
        error("unavailable in replay: "..name)
    end
    local function menu()
-- INSERT SCRIPT
        return function() return page end, function() return sel end,
            function() painted = {} p_gen = -1 end
    end
    local currentPage, selected, repaint = menu()
    local function frame(n)
        for _ = 1, n or 1 do
            clock += 1
            for _, f in ticks do f() end
            pressed = nil
        end
    end
    local function key(k) pressed = k frame() end
    local function expect(cmd)
        assert(#actions == 1 and actions[1] == cmd, "expected "..cmd..", got "..tostring(actions[1]))
        table.clear(actions)
    end
    local function state(s) emit("drug_state",s) end
    local function open(k) emit("drug_menu_open",k) end
    open("tile")
    frame(119)
    assert(not ack and target == 35)
    open("app")
    frame()
    assert(target == 321 and held)
    if scenario == "missing" then
        key(0x55) expect("o|deal")
        key(0x4C) key(0x55) expect("o|sell|0")
        key(0xC4)
        assert(target == 35 and not held and not ack)
        return
    end
    local challenge, seq = 0, 0
    local listen = handlers["ifruit:handset_v1"]
    local function probe()
        challenge += 1
        listen({target=321,kind="probe",challenge=challenge})
        frame()
    end
    local function sync()
        frame(38)
        probe()
        assert(ack and ack.open and ack.challenge == challenge and ack.target == 321 and ack.app == "vicehustling_trap")
    end
    local function queue(kind,x,y,owner,rows)
        local a = owner or ack
        seq += 1
        listen({app=a.app, target=a.target, challenge=a.challenge, revision=a.revision, seq=seq,
            kind=kind, rows=rows, x=x and (x-9)/230, y=y and (y-27)/402})
    end
    local function send(kind,x,y) queue(kind,x,y) frame() end
    local function tap(x,y) send("tap",x,y) end
    local function swipe(delta, result)
        local previous, owner, count = selected(), ack, #moves
        assert(owner.swipe_rows and owner.swipe_pages)
        queue("scroll",nil,nil,owner,delta)
        local id = seq
        frame()
        assert(selected() == result and #actions == 0, "a swipe only moves the highlight")
        if previous ~= result then
            local receipt = moves[count+1]
            assert(receipt and receipt.scroll_seq == id and receipt.revision == owner.revision
                and receipt.challenge == owner.challenge and #moves == count+1)
            frame(20)
            queue("accept",nil,nil,owner) frame()
            assert(#actions == 0, "late Select after scrolling")
        else
            assert(#moves == count, "no click at a list boundary")
        end
        sync()
    end
    probe()
    assert(not ack, "paint incomplete")
    if scenario == "attached" then
        frame(38)
        local before = batches
        assert(before > 0 and not ack)
        listen({target=320,kind="repaint"})
        frame()
        assert(batches == before)
        listen({target=321,kind="repaint"})
        listen({target=321,kind="repaint"})
        frame(6)
        assert(batches == before + 1 and not ack and #actions == 0, "missing or repeated initial redraw")
        challenge += 1
        listen({target=321,kind="probe",challenge=challenge,repaint=true})
        frame(6)
        assert(ack.open and ack.challenge == challenge and batches == before + 2 and #actions == 0,
            "a route handoff needs one redraw")
    end
    sync()
    assert(ack.swipe_pages and currentPage() == 1)
    -- A new highlight within one viewport still changes what Select does.
    local initial = ack
    send("down")
    frame(20)
    queue("accept",nil,nil,initial) frame()
    assert(#actions == 0 and selected() == 2, "old Select followed a new highlight")
    sync()
    send("up")
    sync()
    local orders = ack
    queue("tab_right") queue("accept") frame()
    sync()
    assert(ack.swipe_pages and currentPage() == 2 and #actions == 0)
    if scenario == "attached" then
        -- Reproduce the periodic full redraw with and without a recent viewer.
        local function full()
            local before = batches
            repaint()
            frame(36)
            return batches - before
        end
        local watching = full()
        frame(64)
        local idle = full()
        assert(watching > idle and idle > 0, "large STASH refresh was not split for the handset")
        probe()
        assert(full() == watching, "rejoining must restore the smaller batches")
        sync()
    end
    swipe(-5,1)
    swipe(5,6)
    swipe(5,11)
    swipe(5,12)
    swipe(1,12)
    swipe(-5,7)
    queue("scroll",nil,nil,ack,5) key(0x4B)
    assert(selected() == 8 and #moves == 4, "physical down must win")
    sync()
    queue("tab_right",nil,nil,orders) frame()
    assert(currentPage() == 2, "stale swipe")
    send("tab_left")
    sync()
    assert(currentPage() == 1 and #actions == 0)
    queue("tab_left") key(0x4C) -- a physical next page wins over a swipe
    sync()
    assert(currentPage() == 2 and #actions == 0)
    send("tab_left")
    sync()
    assert(currentPage() == 1)
    tap(10,153) tap(237,157) tap(48,83) tap(85,198) tap(36,404)
    tap(34,157) expect("o|deal")
    sync()
    state("O|Joe|All set|Delivery|50|0|1")
    tap(40,157) assert(#actions == 0, "stale order layout")
    sync()
    tap(40,157) tap(50,270) expect("o|yes")
    sync()
    queue("tap",42,270) state("O|New|Replacement|Other|50|0|1") frame()
    assert(#actions == 0, "stale customer")
    sync() tap(45,312) sync() tap(45,291) expect("o|later|3")
    state("D|1|0|500|100|1|5|Level|yes|next|1")
    state("O|")
    sync() tap(80,65)
    sync() tap(214,168) expect("o|sell|1") -- off switch
    sync() tap(40,400) send("tab_right")
    sync() tap(100,145) send("accept") -- disabled
    tap(130,170) expect("p|place")
    sync() tap(166,60)
    sync() tap(71,169)
    local old = ack
    queue("tap",180,148) queue("tap",180,148) frame(2)
    sync() queue("tap",180,148,old) frame()
    assert(armed and #actions == 0, "queued confirmation")
    send("accept") expect("confirmed")
    local turf = "C"
    for i = 1,16 do turf ..= "|#Town"..i..":5:1:"..string.char(64+i) end
    state(turf)
    sync() tap(222,62)
    sync()
    swipe(5,6)
    swipe(5,11)
    swipe(5,16)
    swipe(4,16)
    swipe(-4,12)
    swipe(5,16)
    send("down") -- explicit directions retain the original wrap
    sync() assert(selected() == 1)
    send("up")
    sync() tap(33,143) expect("p|E") -- first visible item after wrap
    sync() send("right")
    sync() queue("tap",50,180) key(0x55) expect("o|deal")
    sync() queue("tap",50,180) key(0x4B)
    sync() queue("tap",50,157) pendingSelect = true frame() expect("o|post")
    sync() queue("tap",50,157) key(0xC8)
    sync() queue("tap",50,157) hand = nil frame()
    assert(not ack.open and #actions == 0)
    hand = "phone"
    if not underlay then
        sync() queue("tap",50,157) target = 35 frame()
        assert(not ack.open and #actions == 0, "stock display restored")
        target = 321
    end
    sync() queue("tap",50,157) emit("drug_lists","o") frame()
    assert(not ack.open and #actions == 0)
    emit("drug_lists","c")
    sync()
    local late = ack
    send("back")
    assert(target == 35 and not held and not ack.open)
    state("O|Joe|All set|Delivery|50|0|1")
    queue("accept",nil,nil,late) frame(8)
    open("app") sync() queue("tap",50,270,late) frame()
    emit("drug_lists","0")
    queue("tap",50,270) open("plug") frame()
    assert(not ack.open and target == 35 and #actions == 0)
    key(0xC4) open("kitchen") frame(2)
    queue("accept",nil,nil,late) frame()
    key(0xC4) open("app") sync()
    queue("tap",50,270) unload("reload")
    assert(target == 35 and not ack.open and not held and #actions == 0)
end
for _, scenario in {"missing", "attached", "underlay", "slow"} do exercise(scenario) end
print("TRAP tabs, orders, scroll, disabled items, confirmation, input priority, fallback and handoff passed")
