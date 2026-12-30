-- Replay the installed order script in a disposable VM. Only its own
-- simulated contacts, timer, input handlers and in-memory saves are used.
local token = 0
local function replay(scenario)
    local clock, tick, rings, faded = 0, 0, 0, false
    local handlers, unloads, reports, storage = {}, {}, {}, {line="Harbor|model|Weed|4|0|"}
    local onTick, text, queue
    local minute, started = 23 * 60 + 30, {}
    local function emit(topic, payload)
        if topic == "ifruit:offer_v1" then
            table.insert(reports, payload)
        elseif topic == "drug_state" and payload:sub(1,2) == "O|" then
            text = payload
        elseif topic == "drug_state" and payload:sub(1,2) == "Q|" then
            queue = payload
        elseif topic == "drug_job" then
            table.insert(started, payload)
        end
        if handlers[topic] then handlers[topic](payload) end
        return 1
    end
    local function on(topic, callback)
        if topic == "ifruit:offer_input_v1" and scenario == "full" then error("subscription limit") end
        handlers[topic] = callback
        token += 1
        return token
    end
    local function native(name, _, x, y, z)
        if name == "CLOCK::GET_CLOCK_HOURS" then return minute // 60 end
        if name == "CLOCK::GET_CLOCK_MINUTES" then return minute % 60 end
        if name == "PLAYER::PLAYER_PED_ID" then return "ped" end
        if name == "ENTITY::GET_ENTITY_COORDS" then return 10, 20, 1 end
        if name == "PATH::_FIND_CLOSEST_NAVMESH_POINT" then return x, y, z end
        if name == "CAMERA::IS_SCREEN_FADED_OUT" then return faded end
    end
    local vise = {
        log=function() end, joaat=function() return 7 end,
        on_tick=function(f) onTick=f end,
        on_unload=function(f) table.insert(unloads,f) end,
        native={call=native, available=function() return true end,
            handle_valid=function(v) return v=="ped" end},
        events={emit=emit, on=on}, time={clock=function() return clock end},
        input={is_key_down=function() return false end},
        storage={get=function(k) return storage[k] end, set=function(k,v) storage[k]=v return true end},
        audio={play=function() rings += 1 return true end},
    }
    local function sdk()
-- INSERT SDK
    end
    local function send(p, action)
        handlers["ifruit:offer_input_v1"]({app=p.app, owner=p.owner, revision=p.revision, action=action})
    end
    if scenario == "sdk" then
        local api = sdk()
        for _, bad in {"", " App", "App ", "A.B", "ñ", string.rep("X", 25)} do
            assert(api.offer(bad) == nil)
        end
        local app = "Future App_1-2"
        local phone = assert(api.offer(app))
        local item, name, body = {}, string.rep("é", 32), string.rep("é", 120)
        local function step()
            return phone.step(item, name, body, 10, false)
        end
        phone.step(item, name .. "x", body, 10, false)
        phone.step(item, name, body .. "x", 10, false)
        phone.step(item, " ", body, 10, false)
        phone.step(item, name, "", 10, false)
        phone.step(item, name, body, 10)
        for _, bad in {0, 0.5, 3601, 0/0} do phone.step(item, name, body, bad, false) end
        assert(#reports == 0 and step() == nil)
        local original = reports[1]
        assert(original.app == app and original.name == name and original.body == body)
        send(original, "accept")
        item = {} -- same text but different object
        assert(step() == nil and reports[2].phase == "closed" and reports[3].owner ~= original.owner)
        local nextItem = reports[3]
        send(nextItem, "accept")
        body = "Updated"
        assert(step() == nil and reports[4].phase == "closed" and reports[5].owner ~= nextItem.owner)
        local updated = reports[5]
        send(nextItem, "accept")
        send({app="Other", owner=updated.owner, revision=1}, "accept")
        send({app=app, owner=updated.owner, revision=2}, "accept")
        send(updated, "unknown")
        assert(step() == nil and #reports == 5)
        send(updated, "later")
        clock = 0.11
        assert(step() == nil, "queued press outlived its tick")
        clock = 0.41
        assert(step() == nil and reports[6].revision == 2)
        clock = 0.52
        send(updated, "accept")
        assert(step() == nil, "previous revision outlived its grace")
        clock = 0.95
        send(reports[6], "accept")
        assert(step() == nil and reports[7].revision == 3, "stale prompt accepted")
        send(reports[7], "accept")
        clock = 0.94
        assert(step() == nil and reports[9].owner ~= updated.owner, "clock rollback")
        send(reports[9], "accept")
        assert(phone.step(item, name, body, 0, false) == nil and reports[10].phase == "closed")
        phone.step(nil)
        phone.close()
        assert(#reports == 10)
        clock = 0 -- fresh VM, same clock
        phone = assert(sdk().offer(app))
        assert(step() == nil and reports[11].owner ~= original.owner)
        send(original, "accept")
        send(reports[11], "decline")
        assert(step() == "decline" and reports[12].phase == "closed")
        -- Freeze the host receipt offset. Polling after the handover window
        -- must not discard a timely reply or resurrect an expired request.
        local function delayed(offset, after, want, options)
            local opts = options or {}
            clock = 0
            phone = assert(sdk().offer(app))
            assert(step() == nil)
            local r = reports[#reports]
            clock = 0.41
            assert(step() == nil)
            local event = {app=app, owner=r.owner, revision=r.revision, action="later",
                renewed_ms=offset, received_ms=opts.received}
            clock = after
            handlers["ifruit:offer_input_v1"](event)
            clock += opts.wait or 0.01
            if opts.replace then item = {} end
            local result = phone.step(item, name, body, opts.seconds or 9, opts.busy or false)
            assert(result == want, "unexpected handover at " .. tostring(after) .. " offset " .. tostring(offset))
            assert(step() == nil)
            phone.close()
        end
        delayed(99, 0.511, "later")
        delayed(100, 0.72, "later")
        delayed(nil, 0.61, "later", {received=398})
        delayed(nil, 0.61, nil)
        delayed(101, 0.49, nil)
        delayed(80, 0.48, nil)
        delayed(80, 0.55, nil, {received=0})
        delayed(80, 0.75, nil)
        delayed(80, 0.55, nil, {seconds=0})
        delayed(80, 0.55, nil, {busy=true})
        delayed(80, 0.55, nil, {replace=true})
        delayed(80, 0.55, nil, {wait=0.11})
        delayed(nil, 0.55, nil, {received=420})
        delayed("80", 0.55, nil)
        delayed(1.5, 0.55, nil)
        vise.time = nil
        assert(api.offer(app) == nil)
        return
    end
    local function require(name)
        if name=="ifruit_phone" and scenario ~= "missing" then return sdk() end
        error("optional library absent")
    end
    local function loadOrders()
-- INSERT SCRIPT
    end
    loadOrders()
    local function frame(n)
        for _ = 1, n or 1 do
            tick += 1
            clock += 1/43
            onTick()
        end
    end
    emit("drug_stash", "Weed=35")
    emit("drug_cmd", "o|deal")
    frame()
    emit("drug_admin", "text")
    frame(8)
    assert(text and text:sub(1,9) == "O|Harbor|" and rings==1, "missing original text or ringtone")
    if scenario == "missing" or scenario == "full" then
        emit("vicehustling:action", {id="order_accept"})
        frame(3)
        assert(#reports == 0 and storage.queue:match("|0$"))
        return
    end
    local first = reports[1]
    assert(first and first.app == "TRAP" and first.phase == "open" and first.revision > 0)
    assert(first.owner > 0 and first.owner <= 4294967295 and first.owner%1 == 0)
    assert(first.name == "Harbor" and first.body == text:match("^O|[^|]+|([^|]+)|"))
    assert(first.seconds == 45)
    for k in first do
        assert(({app=true,owner=true,revision=true,name=true,body=true,phase=true,seconds=true})[k])
    end
    local function closed()
        local last = reports[#reports]
        assert(last.owner == first.owner and last.phase == "closed" and last.seconds == 0)
        assert(last.name == first.name and last.body == first.body and last.revision > first.revision)
    end
    if scenario == "search_menu" then
        emit("vicehustling:action", {id="order_accept"})
        emit("ifruit:palmshift_search_v1", "active")
        emit("drug_cmd", "o|no")
        frame(2)
        closed()
        assert(not storage.queue and storage.line:match("|3|0|"))
    elseif scenario == "search" then
        -- Both event orders occur across scripts. Do not save a suppressed
        -- shortcut for a later tick or restart the offer when Search ends.
        for _, id in {"order_decline", "order_later", "order_accept", "toggle_dealing"} do
            for _, early in {true, false} do
                if early then emit("ifruit:palmshift_search_v1", "active") end
                emit("vicehustling:action", {id=id})
                if not early then emit("ifruit:palmshift_search_v1", "active") end
                frame(2)
                assert(text ~= "O|" and not storage.queue and reports[#reports].owner == first.owner
                    and reports[#reports].phase == "open", "Search leaked " .. id)
            end
        end
        for _ = 1, 2 * 43 do
            emit("ifruit:palmshift_search_v1", "active")
            frame()
        end
        assert(reports[#reports].seconds < first.seconds, "Search paused the countdown")
        emit("ifruit:palmshift_search_v1", "other")
        emit("vicehustling:action", {id="order_decline"})
        frame(2)
        closed()
        assert(not storage.queue and storage.line:match("|3|0|"))
    elseif scenario == "expiry" then
        frame(45 * 43)
        closed()
        assert(text == "O|" and not storage.queue and rings == 4)
        send(first, "accept")
        frame()
        assert(not storage.queue)
    elseif scenario == "quiet" then
        faded = true
        frame(6)
        send(first, "accept")
        frame()
        closed()
        assert(text == "O|" and not storage.queue)
    elseif scenario == "unload" then
        send(first, "accept")
        for _, f in unloads do f() end
        closed()
        send(first, "accept")
        assert(not storage.queue)
    elseif scenario == "withdraw" then
        send(first, "accept")
        emit("drug_job_alive")
        frame()
        closed()
        assert(not storage.queue)
    elseif scenario == "physical" or scenario == "menu" then
        send(first, "accept")
        if scenario == "physical" then emit("vicehustling:action", {id="order_decline"})
        else emit("drug_cmd", "o|no") end
        frame(2)
        closed()
        assert(not storage.queue and storage.line:match("|3|0|"))
    else
        frame(18)
        local second = reports[#reports]
        assert(#reports == 2 and second.owner == first.owner and second.revision > first.revision)
        send(first, scenario)
        send(second, "decline")
        frame(2)
        closed()
        assert(text == "O|" and rings == 1)
        -- A closed Android card is not proof of the mod's final action.
        -- Replay from 23:30 through midnight with the real queue scheduler.
        send(second, "accept")
        if scenario == "decline" then
            frame(86)
            assert(not storage.queue and storage.line:match("|3|0|") and #started==0)
            return
        end
        assert(storage.queue:match(if scenario=="later" then "|120$" else "|0$"))
        if scenario == "later" then
            frame(43)
            assert(queue:find("|Harbor;",1,true) and queue:find(";1:30 am;",1,true))
            for _ = 1, 119 do
                minute = (minute + 1) % 1440
                frame(43)
                assert(#started==0, "scheduled job started early")
            end
            minute += 1
        end
        frame(43)
        assert(#started==1 and started[1]:sub(1,7)=="Harbor|", "missing or duplicate job")
        frame(20) -- the menu publishes queue changes every twenty ticks
        assert(storage.queue=="" and not queue:find("|Harbor;",1,true))
        send(first, "later")
        send(second, "accept")
        frame(86)
        assert(#started==1 and storage.queue=="", "reply replayed after dispatch")
    end
end
if sharedKeys then
    replay("search")
    replay("search_menu")
end
for _, scenario in {"sdk", "missing", "full", "accept", "later", "decline", "menu",
    "physical", "quiet", "withdraw", "expiry", "unload"} do replay(scenario) end
print("TRAP offer replies, original audio, physical priority, expiry and withdrawal passed")
