-- Run each installed provider against a fake display, input and VISE event bus.
local function run(mode)
    local callbacks, reply, physical, display = {}, nil, nil, 35
    local launch, presses, lastPress = true, 0, nil
    local moves = 0
    local function noop() end
    local function down(key) return physical == key end
    local vise = {
        events = {
            on = function(event, f) callbacks[event] = f end,
            emit = function(event, value)
                if event == "ifruit:page_v1" then
                    if value.scroll_seq then moves += 1 else reply = value end
                end
                if event == "vicegarage.app.press" then presses += 1 lastPress = value end
            end,
        },
        gameui = {
            available = function() return true end,
            picture_load = function(path)
                if mode == "loading" and string.find(path, "splash") then return nil end
                return "texture"
            end,
            phone = {
                app_add = function() return 12 end,
                app_poll = function(id) if launch then launch = false return id end end,
                is_open = function() return true end,
                app_remove = noop,
            },
        },
        native = {handle_valid = function(h) return h == 1 or h == 2 end},
        on_tick = function(f) callbacks.tick = f end, on_unload = noop, log = noop,
    }
    local function sdk()
-- INSERT SDK
    end
    local function require(name)
        if name == "ifruit_phone" then return sdk() end
        assert(name == "ui_kit")
        return {
            input = {held=down, pressed=down, bind=noop, poll=noop, settle=noop, name=tostring},
            draw = {
                begin_frame=noop, end_frame=noop, set_screen=noop, rect=noop,
                image=noop, round_rect=noop, shape=noop, cap_size=noop,
                measure=function() return 32 end, text=function() return 32, 20 end, count=function() return 0 end,
            },
        }
    end
-- INSERT GARAGE
    vise.native.call = function(k, _, _, _, id)
        if k == NATIVE.ped then return 1 end
        if k == NATIVE.right then return 2 end
        if k == NATIVE.model or k == NATIVE.modelOf then return 3 end
        if k == NATIVE.make then return 321 end
        if k == NATIVE.put then display = id end
        if k == NATIVE.shown then return display end
    end
    local tick, dispatch = callbacks.tick, callbacks["ifruit:handset_v1"]
    local function probe()
        dispatch({target=321, kind="probe", challenge=91})
    end
    local seq = 0
    local function send(kind, prior, delta, x, y)
        seq += 1
        dispatch({target=321, kind=kind, challenge=91, app=SELF,
                  revision=(prior or reply).revision, seq=seq, x=x or 0.4, y=y or 0.18, rows=delta})
    end
    local function section()
        callbacks["vicegarage.app.section"]({v=1, mod=MOD, rows={{label="Item", select="pick"}}})
    end
    callbacks["vicegarage.app.here"]({mod=MOD})
    if mode == "splash" then section() end -- rows may already exist under the splash
    tick(.01) -- register tile
    for i = 1, 3 do
        tick(.01)
        probe()
        assert(not reply, "cannot own the target before attachment")
    end
    tick(.01)
    probe()
    tick(.01)
    assert(reply and reply.open and reply.app == SELF and display == 321, "startup must handle Back")
    assert(reply.back_only and not reply.swipe_pages, "only Back is available during startup")
    local splash = reply
    for _, key in {"tap", "accept", "left", "up", "down", "right", "tab_left", "tab_right"} do
        send(key)
        tick(.01)
        assert(open and not inside and not asking and presses == 0)
    end
    if mode == "tabs" or mode == "values" or mode == "mixed" then
        local function sync()
            tick(.01) -- dispatch and paint
            tick(.01) -- poll the new page
            probe()
            tick(.01)
            assert(reply.open and not reply.back_only)
        end
        local function add(name, order)
            callbacks["vicegarage.app.section"]({v=1, mod=name, order=order, rows={
                {label="Parking", change=true, value="Nose out"},
                {label="Lot", change=true, slider=true, value="$500", select="Claim", ask="Claim it?"},
            }})
        end
        local other = {}
        for _, name in {"ViceGarage", "ViceGarageBoats", "ViceGaragePics"} do
            if name ~= MOD then table.insert(other, name) end
        end
        add(MOD, 1)
        tick(1)
        sync()
        assert(tab == MOD and not reply.swipe_pages)
        if mode == "values" then
            assert(reply.swipe_values)
            send("down")
            sync()
            assert(at[MOD] == 2)
            send("adjust_left", nil, nil, 0.7, 0.18)
            sync()
            assert(presses == 1 and lastPress.row == 0 and lastPress.key == "left")
            assert(at[MOD] == 1 and not inside, "drag changed the wrong setting")
            send("adjust_right", nil, nil, 0.5, 0.26) -- lot opens on tap only
            send("adjust_left", nil, nil, 0.5, 0.1) -- header
            sync()
            assert(presses == 1 and at[MOD] == 1 and not inside)
            send("down")
            sync()
            send("accept")
            sync()
            assert(inside and reply.swipe_values)
            local old = reply
            send("down")
            sync()
            assert(row == 2)
            send("adjust_right", old, nil, 0.5, 0.25)
            send("adjust_left", nil, nil, 0.5, 0.36) -- Claim button
            sync()
            assert(presses == 1 and row == 2 and not asking)
            send("adjust_right", nil, nil, 0.5, 0.25)
            sync()
            assert(row == 1 and presses == 2 and lastPress.row == 1 and lastPress.key == "right")
            send("adjust_left", nil, nil, 0.5, 0.25)
            physical = "down"
            tick(.01)
            physical = nil
            sync()
            assert(presses == 2 and row == 2, "physical control lost priority")
            send("accept")
            sync()
            assert(asking and not reply.swipe_values)
            send("adjust_right", nil, nil, 0.5, 0.25)
            sync()
            assert(asking and not yes and presses == 2)
            return
        end
        local single = reply
        send("right")
        sync()
        assert(presses == 1 and lastPress.row == 0 and lastPress.key == "right")

        -- A queued adjustment must not survive the arrival of another tab.
        send("left")
        add(other[1], 2)
        add(other[2], 3)
        sync()
        assert(reply.swipe_pages and reply.swipe_values and reply.revision ~= single.revision)
        if mode == "mixed" then
            send("down")
            sync()
            assert(at[MOD] == 2)
            send("adjust_left", nil, nil, 0.7, 0.18)
            sync()
            assert(tab == MOD and at[MOD] == 1 and presses == 2 and lastPress.key == "left")
            send("adjust_left", nil, nil, 0.5, 0.26)
            sync()
            assert(tab == other[1] and not inside and presses == 2)
            send("adjust_right", nil, nil, 0.5, 0.8)
            sync()
            assert(tab == MOD and not inside and presses == 2)
            send("adjust_left", nil, nil, 0.6, 0.18)
            physical = "down"
            tick(.01)
            physical = nil
            sync()
            assert(tab == MOD and at[MOD] == 2 and presses == 2)
            return
        end
        send("right", single)
        local original = reply
        -- The host sends one tab action at lift. The highlighted option
        -- must not change, even with a queued accept from the old page.
        send("tab_right")
        send("accept")
        sync()
        assert(tab == other[1] and reply.swipe_pages and reply.revision ~= original.revision)
        send("tab_right", original)
        sync()
        assert(tab == other[1])
        send("tab_left")
        sync()
        assert(tab == MOD and at[MOD] == 1 and not inside and presses == 1)

        send("tab_right")
        physical = "down"
        tick(.01)
        physical = nil
        sync()
        assert(tab == MOD and at[MOD] == 2 and presses == 1, "physical selection wins")
        local listPage = reply
        send("accept")
        sync()
        assert(inside and not asking and row == 1 and not reply.swipe_pages)
        send("tab_left", listPage)
        send("left")
        sync()
        assert(tab == MOD and presses == 2 and lastPress.row == 1 and lastPress.key == "left")
        local slider = reply
        send("down")
        send("accept")
        sync()
        assert(inside and row == 2 and not asking and reply.revision ~= slider.revision,
            "queued slider input reached Claim")
        send("accept")
        sync()
        assert(asking and not yes and not reply.swipe_pages)
        local no = reply
        send("up")
        send("accept")
        sync()
        assert(asking and yes and presses == 2, "Select queued on No confirmed Yes")
        send("accept", no)
        sync()
        assert(asking and yes and reply.revision ~= no.revision and presses == 2)
        send("down")
        sync()
        send("tab_right")
        send("right")
        sync()
        assert(tab == MOD and asking and not yes and presses == 2, "no horizontal confirmation")
        send("back")
        sync()
        assert(inside and not asking and not reply.swipe_pages)
        send("back")
        sync()
        assert(not inside and reply.swipe_pages)
        send("tab_left")
        for _, name in other do callbacks["vicegarage.app.gone"]({mod=name}) end
        sync()
        assert(tab == MOD and not reply.swipe_pages and presses == 2)
        local rows = {}
        for i=1,12 do rows[i] = {label="Option "..i, select="Pick"} end
        callbacks["vicegarage.app.section"]({v=1, mod=MOD, rows=rows})
        sync()
        local list = reply
        send("scroll", list, 5)
        send("tap", list)
        sync()
        assert(at[MOD] == 7 and reply.revision ~= list.revision and presses == 2)
        send("scroll", reply, 5)
        sync()
        assert(at[MOD] == 12 and first[MOD] > 1 and moves == 2, "did not scroll the list")
        send("accept", list)
        send("scroll", reply, 3)
        sync()
        assert(at[MOD] == 12 and presses == 2 and moves == 2, "scroll wrapped or clicked at the end")
        send("scroll", reply, -3)
        sync()
        assert(at[MOD] == 9 and reply.swipe_rows)
        send("accept")
        sync()
        assert(lastPress.row == 8 and presses == 3, "fresh Select lost its new target")
        return
    elseif mode == "transition" then
        tick(1) -- splash expires, no provider section yet
        tick(.01)
        assert(reply.open and reply.back_only and reply.revision ~= splash.revision, "loading needs a separate token")
        local loading = reply
        send("back", splash)
        tick(.01)
        assert(open)
        section()
        send("accept")
        send("tap")
        tick(.01)
        tick(.01)
        assert(reply.open and reply.back_only == false and reply.revision ~= loading.revision, "menu needs a fresh token")
        send("accept", loading)
        tick(.01)
        assert(open and presses == 0, "startup actions must not activate the menu")
        send("tap")
        tick(.01)
        assert(presses == 1, "fresh item tap")
        return
    elseif mode == "physical" then
        physical = "down"
        send("back")
        tick(.01)
        physical = nil
        tick(.01)
        assert(open and not reply.open, "physical input must win, no delayed Back")
        physical = "back"
    elseif mode == "lost" then
        display = 987
        send("back")
        tick(.01)
        assert(open and not reply.open and display == 987, "cannot close the new owner's screen")
        return
    else
        send("back")
    end
    tick(.01)
    assert(not open and not reply.open and display == 35 and presses == 0, "restore phone on Back")
end
for _, mode in {"splash", "loading", "transition", "tabs", "values", "mixed", "physical", "lost"} do run(mode) end
print("ViceGarage startup, tab gestures, sliders, confirmation, physical priority and ownership passed")
