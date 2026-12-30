-- Installed Flatbed app and Companion SDK. The fixture has no native worker.
local handlers, requests, receipts = {}, {}, {}
local shown=5 -- the HUD getter initially reports the underlying screen
local now, current, attached, opened, screen = 1, nil, true, true, 5
local pad, key, tick, unload, failure
local function noop() end
local function yes() return true end
local function call(name, _sig, _entity, _slot, id)
    if name == "PLAYER::PLAYER_PED_ID" then return "ped" end
    if name == "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" and attached then return "phone" end
    if name == "MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED" or name == "ENTITY::GET_ENTITY_MODEL" then return 77 end
    if name == "HUD::_GET_ENTITY_RENDER_TARGET_ID" then return shown or screen end
    if name == "GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY" then screen = id end
    if name == "GRAPHICS::_ALLOCATE_RENDER_TARGET" then return 9 end
end
local paints = 0
local draw = {
    begin_frame=noop, end_frame=noop, set_screen=noop, rect=function() paints+=1 end, round_rect=noop,
    image=noop, text=noop, clip=noop, picture=noop, state={},
    backend=function() return "game" end, width=function() return 420 end, height=function() return 734 end,
}
local vise = {
    time={clock=function() return now end}, joaat=function() return 1 end,
    log=function(msg) if msg:find("error") then failure=msg end end,
    native={call=call, available=yes, handle_valid=yes},
    gameui={picture_load=noop, phone={is_open=yes, app_add=function() return 2 end, app_remove=noop,
        app_poll=function() if opened then opened=false return 1 end return 0 end}},
    input={just_pressed=function(k) return key == k end, is_down=function(k) return k == key end,
        pad_is_down=function(k) return k == pad end},
    events={
        on=function(name, fn) handlers[name]=fn end,
        emit=function(name, data)
            if name == "flatphone.call" then table.insert(requests, data.fn)
            elseif name == "ifruit:page_v1" then
                if data.action_seq or data.scroll_seq then table.insert(receipts, data)
                elseif data.open ~= nil then current = if data.open then data else nil end
            end
        end,
    },
    on_tick=function(fn) tick=fn end, on_unload=function(fn) unload=fn end,
}
local function sdk()
-- INSERT SDK
end
local function depot(raw)
    return {clock=tonumber(raw) or 0,cars={},out={},garages={},places={},rival=1,bank=8000,spend=8000}
end
local sdkAvailable=true
local function require(name)
    if name == "ui_kit_draw" then return draw end
    if name == "flatbed_json" then return {decode=depot} end
    if name == "ifruit_phone" and sdkAvailable then return sdk() end
    error(name)
end
local function install()
-- INSERT SCRIPT
    return top, push_page, function(s) state=s why="" end, function() return active end, refresh_state
end
local top, push, replace, active, refresh = install()
local function run(n)
    for _=1,n or 1 do
        now+=0.01
        handlers["ifruit:handset_v1"]({target=9, challenge=101, kind="probe"})
        tick(0.01)
        assert(not failure, failure)
    end
end
local serial = 0
local function send(kind,x,y,rows)
    assert(current and current.open)
    serial+=1
    handlers["ifruit:handset_v1"]({kind=kind, target=9, challenge=101, revision=current.revision,
        app=current.app, seq=serial, x=x and x/690, y=y and y/1206, rows=rows})
end
local function action(kind,x,y,rows)
    local before=#receipts
    send(kind,x,y,rows)
    run(8)
    assert(#receipts == before+1)
end
key=0x0D
run()
key=nil
assert(top().name=="cars","the launch key also opened an item")
handlers["flatphone.reply"]({id=1,ok=true,v="snapshot"})
run(12)
assert(current and top().name=="cars")
local initial,revision=paints,current.revision
handlers["ifruit:handset_v1"]({target=9,kind="repaint"})
run(6)
assert(paints > initial and current.revision == revision, "a viewer joining a static menu needs a fresh picture")
initial=paints
run(3)
assert(paints==initial,"idle redraw loop")
send("tap",100,187) -- separator
run()
send("tap",100,438) -- Scooter Bros
run()
assert(#receipts==0 and #requests==1)
refresh()
handlers["flatphone.reply"]({id=2,ok=true,v={"snap","shot"}})
run(4)
assert(current and current.revision==revision and paints==initial, "identical refresh invalidated the page")
refresh()
handlers["flatphone.reply"]({id=3,ok=true,v="1"})
run(4)
assert(current and current.revision==revision and paints==initial, "clock-only refresh revoked touch")
send("tap",500,140)
local changed=depot()
changed.garages={{id=1,name="Added",spaces=1}}
replace(changed)
run(6)
assert(top().name=="cars" and #receipts==0)
send("tap",500,140)
send("back")
run(8)
assert(active() and top().name=="garages" and #receipts==1)
local many=depot()
for i=1,18 do many.garages[i]={id=i,name="Garage "..i,spaces=1,map=true,metres=100*i} end
replace(many)
run(8)
-- Same visible name, different destination. Never request offers using
-- the replacement ID for a tap made on the old list.
send("tap",100,220)
local swapped=table.clone(many)
swapped.garages=table.clone(many.garages)
swapped.garages[1]=table.clone(many.garages[1])
swapped.garages[1].id=999
replace(swapped)
run(8)
assert(top().name=="garages" and #receipts==1)
action("scroll",nil,nil,5)
action("scroll",nil,nil,5)
assert(top().scroll>0 and top().selected==11)
send("tap",100,1152) -- footer, below the clipped last row
run(3)
assert(top().name=="garages" and #receipts==3)
send("tab_left")
shown=12 -- ownership passes to another surface
run()
assert(not current and top().name=="garages")
shown=nil
run(8)
action("tab_left")
assert(top().name=="cars")
action("tap",190,325)
assert(top().name=="tv")
action("scroll",nil,nil,2)
assert(top().selected==3)
action("accept")
assert(top().ad==3)
action("tap",30,41)
assert(top().name=="cars" and receipts[#receipts].tap_back)
send("tap",500,140)
pad="A"
run()
pad=nil
run(7)
assert(top().name=="tv") -- original physical selection wins
send("back")
pad="LB"
run(3)
assert(not current and top().name=="tv")
pad=nil
run(8)
send("back")
attached=false
run()
assert(not current and top().name=="tv")
attached=true
run(8)
send("back")
now+=0.6
run(7)
assert(top().name=="tv")
action("back")
local data=depot()
data.out={{id=11, name="Fixture",metres=10}}
replace(data)
push({name="confirm", car=11, price=200, what="repair"})
run(8)
assert(top().name=="confirm")
local count=#receipts
send("accept")
run(3)
assert(#receipts==count and not top().busy)
action("back")
push({name="rename", car=11, text="Keep",gx=1,gy=1})
run(8)
send("accept")
run()
assert(top().text=="Keep")
action("back")
assert(top().name=="cars")
action("back")
assert(not active() and not current)
for _,fn in requests do assert(fn=="fb.state",fn) end
unload("shutdown")

-- If loading the helper fails, the original app must still accept the keyboard.
handlers, opened, screen, sdkAvailable={},true,5,false
top, push, replace, active = install()
tick(.01)
key=0x27
tick(.01)
assert(not failure and active() and top().name=="garages")
key=0x08
tick(.01)
assert(not active() and not failure)
unload("shutdown")
print("Flatbed launch, clipped rows, tabs, depot refresh, ad selection, local priority, order guards and fallback passed")
