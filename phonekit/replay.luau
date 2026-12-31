-- SPDX-License-Identifier: GPL-3.0-or-later
-- Run the real patched phone-kit tick with each runner's own control protocol.
local function replay(pg)
    local function noop() end
    local function yes() return true end
    local now, face = 0, 8
    local tick, unload, launch, held, opened, page
    local host, listeners, touches = {}, {}, {}
    local function emit(topic, msg)
        if topic == "ifruit:kit_host_v1" then
            if msg.t == "touch" then table.insert(touches, msg) end
            host[msg.t] = msg
        elseif topic == "ifruit:page_v1" or topic == "ifruit:kit_v1" then
            page = msg
        elseif topic == "ifruit:kit_open_v1" then
            opened = msg
        end
    end
    local function native(name, sig, x, y, id)
        if name == "PLAYER::PLAYER_PED_ID" then return "ped" end
        if name == "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" then return "handset" end
        if name == "HUD::_GET_ENTITY_RENDER_TARGET_ID" then return face end
        if name == "GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY" then face = id end
        if name == "GRAPHICS::_ALLOCATE_RENDER_TARGET" then return 75 end
        return 14
    end
    local vise = {
        on_tick = function(cb) tick = cb end,
        on_unload = function(cb) unload = cb end,
        time = {clock=function() return now end},
        input = {pad_just_pressed=noop, just_pressed=noop, pad_is_down=function(k) return held == k end},
        native = {call=native, available=yes, handle_valid=yes},
        events = {on=function(topic,fn) listeners[topic] = fn end, emit=emit},
        log = function(s) if string.find(s,"error:",1,true) then error(s) end end,
        gameui = {
            phone = {is_open=yes, app_add=function(_,_,icon) assert(icon, "VISE requires every tile to have an icon") return 8 end, app_remove=noop,
                app_poll=function() if launch then launch=false return 1 end return 0 end},
            picture_load=function(_,key) return key end, picture_release=yes
        }
    }
    local function sdk()
-- INSERT SDK
    end
    local function require(name)
        if name == "ifruit_phone" then assert(pg) return sdk() end
        assert(name == "ui_kit_draw")
        return {begin_frame=noop,end_frame=noop,backend=function() return "game" end,
                image=function(f, _, _, w, h, _, uv)
                    local index = f.seq % 8192
                    assert(w==690 and h==1206 and uv[1]==0 and uv[2]==0)
                    assert(uv[3]==690/(690+index//128) and uv[4]==1206/(1206+index%128))
                end,rect=noop,width=function() return 690 end,height=function() return 1206 end,set_screen=noop}
    end
    local function run()
-- INSERT KIT
    end
    run()
    local function step(n)
        for _=1,n or 1 do
            now += 0.03
            tick(0.03)
        end
    end
    local function message(v)
        v.app, v.session = "gallery", v.session or 1
        listeners["ifruit:kit_page_v1"](v)
    end
    local function frame(seq,rev)
        message({t="frame", path="kit.jpg",seq=seq,version=rev})
    end
    step()
    assert(host.hello)
    message({t="apps",list={{id="gallery", label="Gallery"}}})
    launch = true
    step()
    assert(host.open.session == 1 and opened == "open")
    frame(1,7)
    step(6)
    assert(face == 75)
    local function probe()
        if pg then
            listeners["ifruit:handset_v1"]({target=75, challenge=4, kind="probe"})
            step()
        end
        assert(page.revision > 0)
    end
    local seq = 0
    local function press(key)
        if pg then
            seq += 1
            listeners["ifruit:handset_v1"]({kind=key, challenge=4, seq=seq, app=page.app, target=75,
                revision=page.revision, x=0.5, y=0.5})
        else
            listeners["ifruit:kit_input_v1"]({key=key,x=345,y=603,revision=page.revision})
        end
    end
    probe()
    press("tap")
    frame(2,8)
    step()
    assert(#touches == 0)
    probe()
    press("tap")
    step(2)
    assert(#touches == 1 and touches[1].key=="tap" and touches[1].revision==8)
    assert(touches[1].x==345 and touches[1].y==603 and touches[1].session==1)
    held = "A"
    press("tap")
    step()
    held = nil
    step()
    probe()
    press(if pg then "back" else "B")
    step()
    assert(#touches == 2 and touches[2].key=="b")
    message({t="exit",session=9})
    step()
    assert(not host.close)
    press("tap")
    message({t="exit"})
    step(20)
    assert(host.close and face == 8 and #touches == 2)
    unload("shutdown")
end
replay(true)
replay(false)
print("phone-kit touch passed on both protocols")
