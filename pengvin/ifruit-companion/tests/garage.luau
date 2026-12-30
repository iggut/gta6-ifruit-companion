-- Run each installed provider against a fake display, input and VISE event bus.
local function run(mode)
    local callbacks, reply, physical, display = {}, nil, nil, 35
    local launch, presses, lastPress = true, 0, nil
    local steps, cues = 0, {}
    local moves, clicks, tappedBack = 0, {}, nil
    local function noop() end
    local function down(key) return physical == key end
    local vise = {
        events = {
            on = function(event, f) callbacks[event] = f end,
            emit = function(event, value)
                if event == "ifruit:page_v1" then
                    if value.local_seq then
                        assert(reply.open and reply.local_only and not reply.back_only)
                        assert(value.target == 321 and value.challenge == 91)
                        assert(value.revision == reply.revision and value.app == reply.app)
                        assert(value.local_seq == #cues + 1)
                        table.insert(cues, value.navigation)
                        if value.navigation == "move" then steps += 1 end
                    elseif value.action_seq then
                        assert(value.target == 321 and value.challenge == 91)
                        assert(value.revision == reply.revision and value.app == reply.app)
                        if value.tap_back then tappedBack = value.action_seq end
                        table.insert(clicks, value.action_seq)
                    elseif value.scroll_seq then moves += 1 else reply = value end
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
    local function clicked()
        assert(clicks[#clicks] == seq, "missing confirmation for action " .. seq)
        assert(clicks[#clicks-1] ~= seq, "action confirmed twice")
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
    if mode == "cars" or mode == "tabs" or mode == "values" or mode == "mixed" then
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
        if mode == "cars" then
            if BUILD == 10 then return end
            local cars = "ViceGarageCars"
            local function showCars(page, title, rows, focus)
                callbacks["vicegarage.app.section"]({v=1, mod=cars, order=-1, pages=true,
                    page=page, title=title, rows=rows, focus=focus, said="Ready"})
                sync()
            end
            local function tap(x,y)
                send("tap", nil, nil, x, y)
                sync()
            end
            local garages = {{label="Taco Bomb", open=true, select="open", state="1 of 9 spaces taken"}}
            showCars(1, "", garages, 0)
            tap(.07,.104) -- Cars is first by order
            assert(tab == cars and presses == 1 and lastPress.mod == cars and lastPress.key == "open")
            clicked()
            showCars(2, "", garages, 0)
            tap(.07,.104)
            assert(presses == 1 and #clicks == 1, "reselecting the current tab reset the page")
            local root = reply
            send("tap")
            send("tap")
            sync()
            assert(presses == 2 and lastPress.key == "enter" and lastPress.row == 0)
            assert(#clicks == 2, "queued double tap reached the next page")
            tap(.4,.18)
            assert(presses == 2 and #clicks == 2, "accepted another press while the plugin was working")
            local spaces = {}
            for i=1,18 do spaces[i] = {label=i.." Empty"} end
            spaces[2] = {label="2  Stays", note="The story keeps this car here."}
            spaces[3] = {label="3  Car", open=true, select="open"}
            showCars(3, "Taco Bomb", spaces, 2)
            assert(at[cars] == 3 and not reply.swipe_pages, "hidden tabs or wrong focus")
            send("accept", root)
            sync()
            tap(.4,.14) -- empty
            tap(.1,.96) -- status bar
            assert(#clicks == 2 and presses == 2 and at[cars] == 3)
            send("adjust_left",nil,nil,.4,.3)
            sync()
            assert(at[cars] == 11 and tab == cars and presses == 2)
            clicked()
            send("adjust_right",nil,nil,.4,.3)
            sync()
            assert(at[cars] == 3 and tab == cars)
            clicked()
            send("scroll",nil,-2)
            sync()
            assert(at[cars] == 1 and first[cars] == 1 and moves == 1)
            tap(.4,.214)
            assert(inside and not asking and presses == 2, "story note became a command")
            tap(.06,.05)
            assert(not inside and presses == 2)
            tap(.4,.31)
            assert(lastPress.key == "enter" and lastPress.row == 2 and presses == 3)
            showCars(4, "Move the Car", garages, 0)
            tap(.4,.14)
            assert(presses == 4 and lastPress.row == 0)
            local choices = {{label="1  Other", select="swap them", ask="Swap with the Other?"},
                {label="2  Empty", select="move it here"}}
            showCars(5, "Taco Bomb", choices, 1)
            tap(.4,.14)
            assert(asking and not yes and presses == 4)
            tap(.4,.38) -- No
            assert(not asking and presses == 4)
            tap(.4,.14)
            local prompt = reply
            send("tap",nil,nil,.4,.27)
            showCars(6, "Taco Bomb", choices, 1)
            assert(not asking and presses == 4, "stale Yes reached a different page")
            tap(.4,.14)
            send("tap",prompt,nil,.4,.27)
            sync()
            assert(asking and presses == 4)
            tap(.4,.27) -- explicit Yes, fake bus only
            assert(not asking and presses == 5 and lastPress.row == 0 and lastPress.key == "enter")
            clicked()
            showCars(7, "Taco Bomb", choices, 0)
            tap(.4,.21)
            assert(presses == 6 and lastPress.row == 1 and lastPress.key == "enter")
            showCars(8, "Taco Bomb", spaces, 2)
            tap(.06,.05)
            assert(tappedBack == seq, "the painted arrow should sound like Back")
            assert(open and lastPress.key == "back" and lastPress.row == 0 and presses == 7)
            clicked()
            showCars(9, "", garages, 0)
            send("tap")
            physical = "tab_right"
            tick(.01)
            physical = nil
            sync()
            assert(tab == MOD and presses == 7 and steps == 1)
            send("adjust_right",nil,nil,.5,.8)
            sync()
            assert(tab == cars and lastPress.key == "open" and presses == 8)
            tick(.6) -- no changed section from provider
            sync()
            assert(open)
            send("back")
            tick(.01)
            assert(not open and presses == 8 and display == 35)
            clicked()
            return
        end
        if mode == "values" then
            assert(reply.swipe_values)
            send("down")
            sync()
            assert(at[MOD] == 2)
            clicked()
            send("adjust_left", nil, nil, 0.7, 0.18)
            sync()
            assert(presses == 1 and lastPress.row == 0 and lastPress.key == "left")
            assert(at[MOD] == 1 and not inside, "drag changed the wrong setting")
            clicked()
            local accepted = #clicks
            send("adjust_right", nil, nil, 0.5, 0.26) -- lot opens on tap only
            send("adjust_left", nil, nil, 0.5, 0.1) -- header
            sync()
            assert(presses == 1 and at[MOD] == 1 and not inside)
            assert(#clicks == accepted, "missed drag clicked")
            send("down")
            sync()
            send("accept")
            sync()
            assert(inside and reply.swipe_values)
            clicked()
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
            clicked()
            accepted = #clicks
            send("adjust_left", nil, nil, 0.5, 0.25)
            assert(steps == 0)
            physical = "down"
            tick(.01)
            assert(steps == 1 and reply.local_only)
            tick(.01) -- clamped at the last detail
            send("accept")
            physical = nil
            sync()
            assert(steps == 1 and not reply.local_only and not asking)
            assert(presses == 2 and row == 2, "physical control lost priority")
            assert(#clicks == accepted, "a physical step confirmed a remote drag")
            send("accept")
            sync()
            assert(asking and not reply.swipe_values)
            clicked()
            accepted = #clicks
            send("adjust_right", nil, nil, 0.5, 0.25)
            sync()
            assert(asking and not yes and presses == 2)
            assert(#clicks == accepted)
            send("down") -- already on No
            sync()
            assert(#clicks == accepted, "unchanged answer clicked")
            return
        end
        local single = reply
        send("right")
        sync()
        assert(presses == 1 and lastPress.row == 0 and lastPress.key == "right")

        clicked() -- provider accepted a press without a new section
        -- A queued adjustment must not survive the arrival of another tab.
        send("left")
        add(other[1], 2)
        add(other[2], 3)
        sync()
        assert(reply.swipe_pages and reply.swipe_values and reply.revision ~= single.revision)
        assert(#clicks == 1, "an unrelated provider update clicked")
        if mode == "mixed" then
            send("down")
            sync()
            assert(at[MOD] == 2)
            clicked()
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
            local accepted = #clicks
            local function keypress(key)
                physical = key
                tick(.01)
                physical = nil
                if open then sync() end
            end
            send("tab_left")
            keypress("accept")
            assert(inside and not asking and tab == MOD)
            keypress("accept") -- slider row has no action on Select
            assert(#cues == 2 and cues[2] == "select")
            keypress("back")
            assert(open and not inside and cues[3] == "back")
            keypress("back")
            assert(not open and display == 35 and #cues == 4 and cues[4] == "back")
            assert(#clicks == accepted and presses == 2)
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
        clicked()

        send("tab_right")
        physical = "down"
        tick(.01)
        assert(steps == 1 and at[MOD] == 2)
        tick(.01)
        assert(steps == 2 and at[MOD] == 1)
        tick(.01)
        assert(steps == 3 and at[MOD] == 2)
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
        clicked()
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
        clicked()
        send("tap", nil, nil, .1, .95)
        tick(.01)
        assert(#clicks == 1 and presses == 1, "blank space clicked")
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
    if mode == "physical" then assert(#clicks == 0) else clicked() end
    assert(not open and not reply.open and display == 35 and presses == 0, "restore phone on Back")
end
for _, mode in {"splash", "loading", "transition", "cars", "tabs", "values", "mixed", "physical", "lost"} do run(mode) end
print("ViceGarage startup, tab gestures, sliders, confirmation, physical priority and ownership passed")
