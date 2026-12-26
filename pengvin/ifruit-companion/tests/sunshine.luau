-- Replay each renderer in a fresh VM scope with the installed controller,
-- physical input reader and button debouncer. Only the VISE boundary is fake.
local function exercise(direct)
    local listeners, commands, events = {}, {}, {}
    local tick, page, held, duringDraw
    local now, surface, launch, open = 0, 35, true, true
    local function yes() return true end
    local function noop() end
    local function call(name, _sig, _entity, _slot, id)
        if name == "PLAYER::PLAYER_PED_ID" then return "player" end
        if name == "MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED" or name == "ENTITY::GET_ENTITY_MODEL" then return 53 end
        if name == "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" then return "phone" end
        if name == "GRAPHICS::_ALLOCATE_RENDER_TARGET" then return 321 end
        if name == "GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY" then surface = id return id end
        if name == "HUD::_GET_ENTITY_RENDER_TARGET_ID" then return surface end
        if name == "HUD::GET_DEFAULT_SCRIPT_RENDERTARGET_RENDER_ID" then return 1 end
    end
    local function emit(topic, msg)
        if topic == "ifruit:page_v1" then page = msg end
        if topic == "rgvi_phone.to_host" then
            events[msg.t] = msg
            if msg.t == "pad" or msg.t == "ifruit" then table.insert(commands, msg) end
        end
    end
    local vise = {
        native = { call=call, available=yes, handle_valid=yes },
        input = { pad_is_down=function(key) return held == key end },
        time = { clock=function() return now end },
        events = { on=function(topic, fn) listeners[topic] = fn end, emit=emit },
        gameui = { phone = {
            app_add=function() return 17 end,
            app_poll=function() if launch then launch = false return 1 end return 0 end,
            is_open=function() return open end,
        }},
        log=function(s) if string.find(s, "error:", 1, true) then error(s) end end,
        joaat=function() return 888 end,
        on_tick=function(fn) tick = fn end,
        on_unload=noop,
    }
    local draw = {
        width=function() return 690 end, height=function() return 1206 end,
        backend=function() return "game" end,
        begin_frame=noop, end_frame=noop, set_screen=noop, rect=noop,
        image=function()
            if duringDraw then duringDraw() duringDraw = nil end
        end,
    }
    local function sdk()
-- INSERT SDK
    end
    local function buttons()
-- INSERT BUTTONS
    end
    local function input()
-- INSERT INPUT
    end
    local function require(name)
        if name == "ifruit_phone" then return sdk() end
        if name == "ui_kit_draw" then return draw end
        if name == "real_garages_buttons" then return buttons() end
        if name == "real_garages_input" then return input() end
        error("unexpected module "..name)
    end
    local function app()
-- INSERT SCRIPT
    end
    app()
    local host = listeners["rgvi_phone.host"]
    local function frame(n, conflict)
        local touch = if conflict then not direct else direct
        host({t="frame", seq=n, key="texture"..n, name="page", w=690, h=1206, ifruit=if touch then 1 else nil})
    end
    local function step(dt)
        now += dt or 0.03
        tick(dt or 0.03)
    end
    local challenge, seq = 0, 0
    local function probe()
        challenge += 1
        listeners["ifruit:handset_v1"]({kind="probe", target=321, challenge=challenge})
        step()
    end
    local function active()
        assert(page.open and page.app == "sunshine" and page.target == surface and page.challenge == challenge)
        assert(page.tap_select == not direct and not page.back_only)
    end
    local function press(kind, route, duration)
        seq += 1
        route = route or page
        listeners["ifruit:handset_v1"]({
            app=route.app, target=route.target, revision=route.revision, challenge=route.challenge,
            kind=kind, seq=seq, x=0.37, y=0.56, held_ms=duration,
        })
    end
    local function expect(n, expected)
        assert(#commands == 1, "expected one host command for "..expected)
        local msg = table.remove(commands)
        assert(msg.t == (if direct then "ifruit" else "pad"))
        assert(msg.seq == (if direct then n else nil))
        if direct and expected == "tap" then
            assert(msg.b == "tap" and msg.x == 0.37 and msg.y == 0.56)
        else
            assert(msg.b == (if expected == "tap" then "a" else expected) and not msg.x and not msg.y)
        end
    end

    host({t="apps", list={{id="sunshine", label="Sunshine"}}})
    step()
    assert(events.open.app == "sunshine")
    frame(1)
    for _ = 1, 5 do step() end
    assert(surface == 321)
    probe() active()
    press("tap") step() expect(1, "tap")
    press("accept") step()
    assert(#commands == 0, "a second press could confirm without a redraw")

    frame(2) step()
    local old = page
    press("tap") frame(3) step()
    assert(page.revision ~= old.revision)
    press("accept", old) step()
    press("tap", nil, 900) step()
    assert(#commands == 0, "stale or held input reached the new frame")
    frame(2, true) -- a late, older packet cannot switch modes or revoke a valid route
    press("accept") step() expect(3, "a")

    frame(4) step()
    press("tap")
    duringDraw = function() frame(5) end
    step()
    assert(not page.open and #commands == 0, "frame changed during render")
    step() probe() active()
    old = page
    press("tap") probe() active()
    press("accept", old) step()
    assert(#commands == 0, "expired probe still authorized input")
    press("back") step() expect(5, "b")

    frame(6) step()
    press("tap") frame(7, true) step() probe()
    assert(not page.open and #commands == 0, "capability change must revoke the route")
    frame(8) step() probe() active()
    press("down") step() expect(8, "down")

    frame(9) step()
    press("tap")
    held = "A"
    step()
    assert(not page.open and #commands == 1 and commands[1].t == "pad" and commands[1].b == "a")
    table.clear(commands)
    frame(10) step() probe()
    assert(not page.open and #commands == 0, "a physical hold owns input even between presses")
    held = nil
    step() probe() active()
    press("tap")
    listeners["rgvi_phone.to_page"]({name="ssr.stick", v=0.8})
    step() probe()
    assert(events.event.name == "ssr.stick" and not page.open and #commands == 0)
    step(0.5) probe() active()

    press("tap")
    open = false
    step()
    assert(events.close and not page.open)
    step() step(0.6) probe()
    assert(events.free and surface == 35 and not page.open and #commands == 0)
end

exercise(false)
exercise(true)
print("Sunshine direct taps, stock Select, stale frames, input priority and closing passed")
