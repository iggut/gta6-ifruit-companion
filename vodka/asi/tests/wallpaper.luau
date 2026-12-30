-- SPDX-License-Identifier: GPL-3.0-or-later
-- Exercise the actual adapted 1.0.0 script in a local Luau interpreter.
local handlers = {}
local revision = 0
local full = false
local function noop() end
local vise = {
    gameui = {}, input = {}, log = noop, on_tick = noop, on_unload = noop,
    storage = {get = noop}, joaat = function() return 1 end,
    events = {
        on = function(name, cb) handlers[name] = cb end,
        emit = function(name, p)
            assert(name == "ifruit:wallpaper_v1")
            revision = p.revision
            full = p.full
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
local function drag(id, x, y, tx, ty)
    handlers["ifruit:wallpaper_input_v1"]({revision=revision, key="drag", gesture=id,
        x=x, y=y, to_x=tx, to_y=ty})
    remote_input()
    read_input(0.02)
    report_screen()
    clock += 0.05
end
view.w, view.h = 1600, 900
press("tap", 350, 350)
assert(full and remote.hidden and #orders == 2)
press("tap", 390, 1105) -- first tap reveals the hidden toolbar
assert(not full and not remote.hidden and #orders == 2)
press("tap", 230, 1104)
assert(view.whole)
clock += 1
press("tap", 620, 951)
assert(not view.whole and view.zoom > 1)
press("tap", 50, 951)
assert(math.abs(view.zoom - 1) < 0.0001)
drag(1, 170, 950, 690, 1100)
assert(view.zoom == ZOOM_MAX)
drag(1, 170, 950, 0, 380)
assert(view.zoom == 1)
drag(1, 170, 950, 345, 950)
assert(math.abs(view.zoom - math.sqrt(ZOOM_MAX)) < 0.0001)
local _, _, width, height = part()
drag(2, 345, 400, 410, 450)
drag(2, 345, 400, 483, 520)
assert(math.abs(view.x - (0.5 - 138 * width / W)) < 0.00001)
assert(math.abs(view.y - (0.5 - 120 * height / H)) < 0.00001)
drag(2, 345, 400, 390, 1100)
assert(#orders == 2)
drag(2, 345, 400, 483, 520)
assert(full)
local l, t, w, h = part()
clock += 1
report_screen()
assert(not full)
press("tap", 380, 1104)
assert(orders[3][1] == SAVE and view.busy)
for i, edge in {l, t, l + w, t + h} do
    assert(math.abs(orders[3][i + 1] / 1000000 - edge) <= 0.000001)
end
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
