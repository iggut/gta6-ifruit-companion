-- SPDX-License-Identifier: GPL-3.0-or-later
-- Exercise the actual adapted 1.0.0 script in a local Luau interpreter.
local handlers = {}
local revision = 0
local function noop() end
local vise = {
    gameui = {}, input = {}, log = noop, on_tick = noop, on_unload = noop,
    storage = {get = noop}, joaat = function() return 1 end,
    events = {
        on = function(name, cb) handlers[name] = cb end,
        emit = function(name, p)
            assert(name == "ifruit:wallpaper_v1")
            revision = p.revision
        end,
    }
}

-- INSERT_LOCAL_SCRIPT

local function press(key, x, y, rev)
    handlers["ifruit:wallpaper_input_v1"]({revision=rev or revision, key=key, x=x, y=y})
    remote_input()
    read_input(0.02)
    report_screen()
    clock += 0.3
end
clock = 5
open()
report_screen()
clock += 1
press("tap", 350, 323)
assert(#orders == 0)
press("tap", 350, 272)
assert(orders[1][1] == PAGE)
go("roll")
roll.n, roll.page = 5, 1
clock += 1
report_screen()
local previous = revision
press("tap", 236, 300) -- gutter
press("tap", 550, 500) -- missing sixth tile
assert(#orders == 1)
press("down")
assert(roll.i == 3 and #orders == 1)
press("tap", 560, 300)
assert(orders[2][1] == PHOTO and orders[2][2] == 14)
go("edit")
clock += 1
report_screen()
press("tap", 396, 1104, previous)
press("tap", 350, 350)
assert(#orders == 2)
press("tap", 230, 1104)
assert(view.whole)
clock += 1
press("tap", 380, 1104)
assert(orders[3][1] == SAVE and view.busy)
press("tap", 380, 1104)
assert(#orders == 3)

-- The stock script keeps view.busy after a successful save until it gets
-- the next page. It must not disable the menu on the next open.
handlers.phone_background({kind="saved",file="test.jpg"})
report_screen()
clock += 1
open()
report_screen()
clock += 1
press("tap", 320, 271)
assert(state == "load" and orders[#orders][1] == PAGE)
