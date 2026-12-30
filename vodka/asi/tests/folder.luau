-- SPDX-License-Identifier: GPL-3.0-or-later
-- Exercise the locally supplied folder module, including its real layout.
local handlers, launches, tiles, keys = {}, {}, {}, {}
local revision, chosen, out, fail = 0, true, true, false
local function noop() end
local function yes() return true end
local function require(name)
    assert(name == "ui_kit_draw")
    return {
        set_screen=noop, begin_frame=noop, end_frame=noop, text=noop,
        width=function() return 1080 * 690 / 1206 end,
        rect=noop, round_rect=noop, image=noop,
        shape=function(shape,x,y,w,h)
            assert(not fail)
            if shape=="circle" and w < 122 then
                table.insert(tiles, {x=(x+w/2)*1206/1080, y=(y+h/2)*1206/1080})
            end
        end,
    }
end
local vise = {
    joaat=function() return 1 end, log=noop,
    native = {
        available=yes, handle_valid=yes,
        call=function(name)
            if name=="PLAYER::PLAYER_PED_ID" then return "ped" end
            if name=="ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" then return "phone" end
            if name=="ENTITY::DOES_ENTITY_EXIST" then return true end
            if name=="0x1C97BB4B57671734" then return 12 end
            return 7
        end,
    },
    gameui = {
        available=yes, picture_load=function() return "picture" end,
        phone = {
            is_open=function() return out end,
            app_add=function() return 22 end,
            app_poll=function() if chosen then chosen=false return 1 end return 0 end,
        },
    },
    input = {pad_connected=yes, pad_is_down=noop, pad_axis=noop,
        is_key_down=function(k) return keys[k] end},
    events = {
        on=function(topic, cb) handlers[topic] = cb end,
        emit=function(topic, msg)
            if topic=="ifruit:folder_v1" then revision=msg.revision end
            if topic=="vise-phone-folder:open" then table.insert(launches, msg.id) end
        end,
    },
}
local Folder = (function()
-- INSERT_LOCAL_SCRIPT
end)()
local f = Folder.new()
local function tick(n, dt)
    for _=1,n or 1 do
        table.clear(tiles)
        f.tick(dt or 0.04)
    end
end
local function list(entries) handlers["vise-phone-folder:apps"]({apps=entries}) end
local function send(k, pos, rev)
    handlers["ifruit:folder_input_v1"]({key=k,x=pos and pos.x,y=pos and pos.y,revision=rev or revision})
end
local a,b,c,d = {id=11,label="A"},{id=12,label="B"},{id=13,label="C",locked=true},{id=14,label="D"}
list({a,b,c,d})
tick(6)
assert(#tiles==4 and revision>0 and f.folder.open and f.folder.sel==1)
send("tap", {x=2,y=3})
tick()
send("tap",tiles[3])
tick()
assert(f.folder.sel==1 and #launches==0)
local old=revision
send("tap",tiles[2])
list({b,a,c,d})
tick()
assert(revision~=old)
send("tap",tiles[2],old)
tick()
send("tap",tiles[2])
keys[0x27]=true
tick()
keys[0x27]=false
tick()
assert(f.folder.sel==2 and #launches==0)
send("tap",tiles[1])
fail=true
-- The draw fails before an old touch is delivered.
handlers["vise-phone-folder:apps"]({apps={a,b,c,d}})
tick()
send("tap",tiles[1])
fail=false
tick()
assert(#launches==0)
send("tap",tiles[1])
tick(1,0.36)
assert(#launches==0)
send("tap",tiles[1])
tick(1,0.25)
assert(#launches==1 and launches[1]==11)
send("A")
tick(4)
assert(#launches==1)
chosen=true
tick(7)
send("right")
tick()
assert(f.folder.sel==2)
send("B")
tick(1,0.25)
assert(not f.folder.open and #launches==1)
chosen=true
tick(6)
send("tap",tiles[4])
out=false
tick()
assert(#launches==1)
print("Folder touch, locked tiles, reorder, physical priority, detach and Back passed")
