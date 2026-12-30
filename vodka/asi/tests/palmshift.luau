-- SPDX-License-Identifier: GPL-3.0-or-later
-- Run the locally installed script with an in-memory balance and draw target.
local listeners, text, held = {}, {}, {}
local closed = false
local tick, ack, pressed, physicalAction
local balance, transfers, target = 150000, 0, 35
local db = { rt_garage_17 = "empty:empty:0:0" }
local function yes() return true end
local function noop() end
local function call(name, _signature, _entity, value, id)
    if name == "0xE224B6D0A7FBE8EF" then return value == physicalAction end
    if name == "0x6471F11FF69D8A77" or name == "PLAYER::PLAYER_PED_ID" then return "player" end
    if name == "0xC9C4698B309482AE" or name == "0x6DEF2C9A2589560C" then return 44 end
    if name == "0x562E4C2A72A20A2F" then return "phone" end
    if name == "0x1C97BB4B57671734" then return 321 end
    if name == "0x8322B5196D98C143" then target = id return id end
    if name == "0x05DB53CE80F94EE6" then return target end
    if name == "0x92C93F43E72CA7D7" then return 10 end
    if name == "INVENTORY::_INVENTORY_GET_INVENTORY_ID_FROM_PED" then return 17 end
    if name == "STREAMING::IS_MODEL_VALID" then return true end
    if name == "VISE::_ADD_CASH" then
        if value ~= 0 then
            balance += value
            transfers += 1
        end
        return balance
    end
end
local function just(k)
    assert(k~=0xDB, "Reading [ can leave VICEHUSTLING controls held")
    return k == pressed
end
local function down(k) return just(k) or held[k] == true end
local launch = true
local vise = {
    native = { call=call, available=yes, handle_valid=yes },
    input = { just_pressed=just, pad_just_pressed=just, is_key_down=down, pad_is_down=down },
    events = {
        on=function(k,f) listeners[k] = f end,
        emit=function(k,v)
            if k=="ifruit:palmshift_v1" then ack=v.revision end
        end,
    },
    gameui = { phone = {
        app_add=function() return 100 end,
        app_poll=function() if launch then launch = false return 100 end return 0 end,
        is_open=function() return not closed end,
    }},
    storage = {
        get=function(k) return db[k] end,
        set=function(k,v) db[k] = v return true end,
    },
    log=function(s) if string.find(s, "error:", 1, true) then error(s) end end,
    on_tick=function(f) tick = f end,
    on_unload=noop,
    mm3_64=function() return 888 end,
}
local width = 690 * 1080 / 1206
local draw = {
    width=function() return width end, height=function() return 1080 end,
    begin_frame=function() table.clear(text) end,
    text=function(s,x,y) text[x..":"..y] = s end,
    backend=function() return "game" end, picture=yes, image=noop,
    set_screen=noop, end_frame=noop, rect=noop, round_rect=noop,
}
local function require(name)
    assert(name=="ui_kit_draw",name)
    return draw
end
local function app()
-- INSERT_LOCAL_SCRIPT
end
app()
local function frame(n, dt)
    for _ = 1, n or 1 do tick(dt or 0.025) pressed = nil end
end
local function key(k) pressed = k frame() end
local function expect(x,y,want)
    local got = text[x..":"..y]
    assert(got == want, "expected "..want..", got "..tostring(got))
end
local function title(want) expect(28,70,want) end
frame(16)
title("Catalog")
assert(ack and ack>0)
local function send(key,x,y,rev)
    listeners["ifruit:palmshift_input_v1"]({
        key=key,revision=rev or ack,x=math.floor((x or 0)*1206/1080),y=math.floor((y or 0)*1206/1080)
    })
end
local function tap(x,y,rev) send("tap",x,y,rev) frame() end
local function back() send("B") frame() end
-- At four frames per second, a gesture can wait 250 ms for one tick.
send("tap",470,702) frame(1,0.36) title("Catalog")
send("tap",470,702) frame(1,0.25) title("Details")
send("B") frame(1,0.25) title("Catalog")
local first=ack
tap(310,300) title("Catalog")
tap(470,702) title("Details") expect(45,443,"Gauntlet Hellfire")
tap(170,770,first) title("Details")
tap(170,770) title("Catalog")
tap(100,166) expect(45,148,"<  Sports  >")
tap(50,166) expect(45,148,"<  All  >")
tap(520,160) title("Filters")
tap(180,580) title("Search")
key("X") expect(33,177,"A")
back() key(66) expect(33,177,"B")
back()
tap(200,299) expect(33,177,"C")
tap(473,409) expect(33,177,"CO")
tap(336,409) expect(33,177,"COM")
tap(290,800) expect(33,177,"CO")
tap(336,409) expect(33,177,"COM")
tap(490,800) title("Filters")
tap(180,750) title("Catalog")
assert(transfers==0)
tap(515,160) tap(100,660) tap(110,740) title("Catalog")
tap(350,300) expect(45,443,"Cavalcade XL")
tap(172,1046) title("Choose a slot")
tap(100,600) title("Purchase")
local old=ack
send("tap",150,724)
balance=142000
frame(1,1)
title("Catalog")
tap(150,724,old) title("Catalog")
tap(412,319) tap(148,1049) tap(150,638) title("Purchase")
send("tap",148,726) key("B") title("Choose a slot")
tap(51,333) title("Purchase")
send("tap",163,724)
held.DPAD_UP=true
frame()
held.DPAD_UP=nil
tap(56,808) title("Details")
tap(120,1037) tap(400,622) title("Purchase")
send("tap",140,734) frame(1,0.3)
title("Purchase")
assert(transfers==0)
send("tap",140,734) send("tap",140,734) frame(3)
title("Purchased")
assert(transfers==1 and balance==103000 and db.rt_garage_17=="empty:cavalcade3:0:39000")
tap(129,812) title("Catalog")
tap(110,930) title("Garage")
tap(377,172) expect(47,794,"Marina   Cavalcade XL")
tap(84,674) title("Details")
tap(55,1041) assert(db.rt_stars=="cavalcade3")
tap(118,688) title("Sale")
back() title("Details")
back() title("Garage")
back() title("Catalog")
send("tap",140,270) key(13)
title("Details") expect(45,443,"Cavalcade XL")
back()
send("tap",140,270)
closed=true
frame()
assert(target==35 and transfers==1)
print("Palmshift grid, search, prices, payment gates, garage, input priority and detach passed")
