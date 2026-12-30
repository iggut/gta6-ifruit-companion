#!/usr/bin/env bash
# Run against a Luau interpreter without installing the game or VISE.
set -euo pipefail
cd -- "$(dirname -- "$0")"
test_file=$(mktemp --suffix=.luau)
trap 'rm -f -- "$test_file"' EXIT
{
    cat <<'LUA'
local sent, listener = {}, nil
local vise = {events = {
    on = function(name, f)
        assert(name == "ifruit:handset_v1")
        listener = f
    end,
    emit = function(name, value)
        assert(name == "ifruit:page_v1")
        table.insert(sent, value)
    end,
}}
local function sdk()
LUA
    cat ../src/vise/ifruit_phone.luau
    cat <<'LUA'
end

local layout = sdk().layout()
layout.begin(600, 1080)
layout.add(15, 130, 140, 60, "accept", 1)
layout.add(175, 130, 140, 60, "accept", 2)
local action, item = layout.hit(0.3, 0.15)
assert(action == "accept" and item == 2)
assert(layout.hit(0.275, 0.15) == nil) -- gap
layout.add(175, 130, 140, 60, "back")
assert(layout.hit(0.3, 0.15) == nil) -- overlap
layout.begin(600, 1080)
assert(layout.hit(0.05, 0.15) == nil) -- previous frame
layout.add(0, 0, 600, 1080, "accept", 7)
assert(layout.hit(-1, 0.5) == nil and layout.hit(0/0, 0.5) == nil)
-- A wide surface is packed clockwise into the same 512 x 1024 stream.
do
    local layout = sdk().layout()
    layout.begin(1024, 512)
    layout.add(700, 100, 200, 100, "accept", "city")
    local k, target = layout.hit(0.75, 0.8)
    assert(k == "accept" and target == "city", "wide canvas did not undo clockwise packing")
    assert(layout.hit(0.8, 0.25) == nil)
    layout.add(0, 0, 100, 100, "back")
    assert(layout.hit(1, 0) == "back")
    assert(layout.hit(-0.1, 0.8) == nil)
    layout.begin(1024, 512, false) -- virtual wide units on a portrait surface
    layout.add(700, 100, 200, 100, "accept", 8)
    assert(layout.hit(0.8, 0.25) == "accept" and layout.hit(0.75, 0.8) == nil)
    layout.begin(600, 1080)
    layout.add(80, 190, 100, 100, "accept", 9)
    assert(layout.hit(0.2, 0.2) == "accept", "portrait layout inherited a rotation")
    print("Landscape targets, virtual coordinates and portrait handoff passed")
end

local app = sdk().bind("example.weather")
local function probe(target, challenge)
    listener({target = target, challenge = challenge, kind = "probe"})
end
local function tap(seq, name, revision)
    listener({
        target = 77, challenge = 3, kind = "tap", seq = seq, x = 0.2, y = 0.3,
        app = name or "example.weather", revision = revision or 1,
    })
end

-- A redraw can precede the first challenge. It must never arm controls.
local function repaint(target)
    listener({target = target, kind = "repaint"})
end
repaint(77)
assert(app.poll(77, "radar") == nil and not app.needs_paint())
repaint(78)
listener({target = 78, kind = "probe", challenge = 3, repaint = true})
assert(not app.needs_paint())
repaint(77)
repaint(77)
assert(app.poll(77, "radar") == nil and #sent == 0)
assert(app.needs_paint() and not app.needs_paint())
probe(78, 3)
assert(app.poll(77, "radar") == nil and #sent == 0)
listener({target = 77, challenge = 3, kind = "probe", repaint = true})
assert(app.poll(77, "radar") == nil and #sent == 1)
assert(app.needs_paint() and not app.needs_paint())
assert(sent[1].app == "example.weather" and sent[1].open)
tap(1, "another", 1)
assert(app.poll(77, "radar") == nil)
tap(1)
tap(1)
assert(app.poll(77, "radar").x == 0.2)
assert(app.poll(77, "radar") == nil)
tap(2)
assert(app.poll(77, "forecast") == nil and sent[2].revision == 2)
tap(3)
assert(app.poll(77, "forecast") == nil)
tap(4, nil, 2)
assert(app.poll(77, "forecast").kind == "tap")
tap(5, nil, 2)
repaint(77)
app.close()
assert(not sent[3].open and not app.needs_paint())
assert(app.poll(77, "forecast") == nil)
tap(6, nil, 2)
assert(app.poll(77, "forecast") == nil)
print("Unlisted app, target filtering, duplicate events, page changes and close passed")

do
    local slow = sdk().bind("example.slow")
    slow.poll(77, "list")
    local count = #sent
    listener({target=77, challenge=6, kind="probe", probe_seq=41})
    assert(#sent == count)
    slow.poll(77, "list")
    assert(sent[#sent].probe_seq == 41)
    slow.poll(77, "detail")
    assert(sent[#sent].probe_seq == nil, "page change repeated probe")
    listener({target=77, challenge=6, kind="probe", probe_seq=42})
    slow.close()
    assert(not sent[#sent].open and sent[#sent].probe_seq == nil)
    slow.poll(77, "list")
    probe(77, 7)
    slow.poll(77, "list")
    assert(sent[#sent].open and sent[#sent].probe_seq == nil)
    slow.close()
end
local menu = sdk().bind("example.library")
local allowed = { up = true, down = true, accept = true, back = true, left = false }
local function step(blocked, current, hit)
    return menu.step(77, "books", current or "books", blocked, allowed, hit)
end
local function send(kind, seq, owner, x, y)
    listener({
        target = owner.target, challenge = owner.challenge, app = owner.app,
        revision = owner.revision, seq = seq, kind = kind, x = x, y = y,
    })
end
local function connect(challenge)
    assert(step(false) == nil)
    probe(77, challenge)
    assert(step(false) == nil)
    local owner = sent[#sent]
    assert(owner.open and owner.challenge == challenge and owner.app == "example.library")
    return owner
end
local first = connect(4)
assert(not menu.needs_paint())
send("down", 1, first)
send("back", 2, first)
assert(step(false) == "down" and step(false) == "back" and step(false) == nil)
send("left", 3, first)
send("tab_right", 4, first)
send("tap", 5, first, 0.2, 0.3)
for _ = 1, 3 do assert(step(false) == nil) end

-- A held physical button wins even between repeats. Reject the entire queue,
-- including events still in flight when the same menu becomes active again.
send("down", 6, first)
send("accept", 7, first)
repaint(77)
assert(step(true) == nil and not sent[#sent].open and not menu.needs_paint())
local count = #sent
probe(77, 5)
send("accept", 8, first)
assert(step(true) == nil and #sent == count)
local second = connect(6)
assert(second.revision > first.revision)
send("accept", 9, first)
assert(step(false) == nil)

local hits = 0
local function hit(x, y)
    hits += 1
    if x < 0.5 and y < 0.5 then return "accept", "book-7" end
    if x > 0.9 then return "left" end
end
send("tap", 1, second, 0.2, 0.3)
local kind, row = step(false, nil, hit)
assert(kind == "accept" and row == "book-7")
send("tap", 2, second, 0.8, 0.3) -- gap
send("tap", 3, second, 1, 0.3) -- unsupported control
send("tap", 4, second, -1, 0.3)
send("tap", 5, second, 0.2, 0/0)
for _ = 1, 4 do assert(step(false, nil, hit) == nil) end
assert(hits == 3)

-- A confirmation or content change before repaint revokes a queued selection.
send("tap", 6, second, 0.2, 0.3)
assert(step(false, "confirm", hit) == nil and hits == 3 and not sent[#sent].open)
local third = connect(7)
listener({target = third.target, challenge = third.challenge, app = third.app,
    revision = third.revision, seq = 1, kind = "tap", x = 0.3, y = 0.4, held_ms = 875})
local k, index, duration = step(false, nil, layout.hit)
assert(k == "accept" and index == 7 and duration == 875)
send("accept", 2, third)
assert(menu.step(nil, "books", "books", false, allowed) == nil and not sent[#sent].open)
print("Menu actions, physical holds, stale input, visible hits and handoff passed")

-- An app can restrict one page while keeping its token. Pending presses in
-- either direction must not survive the change in available actions.
local startup = sdk().bind("example.startup", {tap_select=true})
startup.poll(77, "panel")
probe(77, 8)
startup.poll(77, "panel", false)
local normal = sent[#sent]
assert(normal.open and normal.back_only == false and normal.tap_select)
send("accept", 1, normal)
assert(startup.poll(77, "panel", true) == nil)
local limited = sent[#sent]
assert(limited.revision == normal.revision + 1 and limited.back_only and not limited.tap_select)
for i, kind in {"tap", "up", "down", "accept", "tab_left", "right"} do
    send(kind, i + 1, limited, 0.3, 0.4)
end
send("back", 8, limited)
assert(startup.poll(77, "panel", true).kind == "back", "blocked actions cannot delay Back")
assert(startup.poll(77, "panel", true) == nil)
send("back", 9, limited)
assert(startup.poll(77, "panel") == nil)
local resumed = sent[#sent]
assert(resumed.revision == limited.revision + 1 and resumed.back_only == false and resumed.tap_select)
send("back", 10, limited)
send("accept", 11, resumed)
assert(startup.poll(77, "panel", false).kind == "accept")
startup.close()
print("Back-only input, queue isolation and restoration on the same page passed")

local options = {swipe_pages = true}
local pager = sdk().bind("example.pager", options)
pager.poll(77, "home")
probe(77, 19)
pager.poll(77, "home")
local multi = sent[#sent]
assert(multi.swipe_pages == true and multi.open)
send("tab_right", 1, multi)
assert(pager.poll(77, "home").kind == "tab_right")
send("tab_left", 2, multi)
options.swipe_pages = false
assert(pager.poll(77, "home") == nil)
local single = sent[#sent]
assert(single.revision == multi.revision + 1 and single.swipe_pages == false)
send("tap", 3, multi, 0.3, 0.5)
assert(pager.poll(77, "home") == nil)
options.swipe_pages = true
pager.poll(77, "home", true)
assert(sent[#sent].back_only and not sent[#sent].swipe_pages)
pager.close()
print("Optional page swipes, changes in page count and held actions passed")

local rows = {swipe_rows = true}
local list = sdk().bind("example.rows", rows)
local function scroll(seq, delta)
    local owner = sent[#sent]
    listener({target=77, challenge=owner.challenge, app=owner.app, revision=owner.revision,
        kind="scroll", seq=seq, rows=delta})
end
list.poll(77, "list")
probe(77, 23)
list.poll(77, "list")
assert(sent[#sent].swipe_rows)
for i, bad in {0, 0.5, 6, -6, "1", 0/0} do
    scroll(i, bad)
    assert(list.poll(77, "list") == nil)
end
scroll(7, -3)
assert(list.step(77, "list", "list", false, {up=true}) == nil)
scroll(8, 4)
local kind, delta = list.step(77, "list", "list", false, {scroll=true})
assert(kind == "scroll" and delta == 4)
local original = sent[#sent]
list.scrolled()
assert(sent[#sent].scroll_seq == 8 and sent[#sent].revision == original.revision)
local count = #sent
list.scrolled()
assert(#sent == count, "replayed a row sound")
sent[#sent] = original
scroll(9, -1)
assert(list.poll(77, "list").rows == -1)
list.poll(77, "list")
list.scrolled()
assert(#sent == count, "late confirmation")
scroll(10, -5)
assert(list.poll(77, "list").rows == -5)
local later = list.defer_scroll()
assert(type(later) == "function" and not list.defer_scroll())
list.poll(77, "list")
list.scrolled()
assert(#sent == count)
later()
later()
assert(#sent == count + 1 and sent[#sent].scroll_seq == 10)
sent[#sent] = original
scroll(11, 2)
assert(list.poll(77, "list").rows == 2)
local replaced = list.defer_scroll()
scroll(12, -1)
assert(list.poll(77, "list").rows == -1)
local changed = list.defer_scroll()
replaced()
assert(#sent == count + 1, "new scroll must retire old result")
list.poll(77, "new")
count = #sent
changed()
assert(#sent == count, "retired page confirmed a scroll")
scroll(13, -5)
rows.swipe_rows = false
assert(list.poll(77, "list") == nil and not sent[#sent].swipe_rows)
scroll(14, 3)
assert(list.poll(77, "list") == nil)
rows.swipe_rows = true
list.poll(77, "list", true)
assert(sent[#sent].back_only and not sent[#sent].swipe_rows)
list.close()
print("Single list moves, row bounds, opt-in and Back-only isolation passed")

local adjust = {swipe_values=true}
local form = sdk().bind("example.form", adjust)
local fields = sdk().layout()
fields.begin(600, 1080)
fields.add(20, 100, 500, 80, "adjust", "volume")
fields.add(20, 220, 500, 80, "accept", "apply")
form.poll(77, "settings")
probe(77, 31)
form.poll(77, "settings")
local formPage = sent[#sent]
assert(formPage.swipe_values and not formPage.swipe_pages)
local function drag(seq, kind, x, y)
    listener({target=77, challenge=31, app="example.form", revision=formPage.revision,
              seq=seq, kind=kind, x=x, y=y})
end
local function handle()
    return form.step(77, "settings", "settings", false, {left=true, right=true, accept=true}, fields.hit)
end
drag(1, "adjust_left", 0.5, 0.13)
local side, field = handle()
assert(side == "left" and field == "volume")
drag(2, "adjust_right", 0.5, 0.24)
assert(handle() == nil, "drag selected a button")
drag(3, "adjust_left", 0.5, 0.19)
assert(handle() == nil, "drag hit a gap")
drag(4, "adjust_left", -0.1, 0.13)
assert(form.poll(77, "settings") == nil, "invalid drag")
drag(5, "adjust_right", 0.4, 0.13)
adjust.swipe_pages = true
assert(handle() == nil and not sent[#sent].swipe_values and sent[#sent].swipe_pages)
formPage = sent[#sent]
drag(6, "adjust_right", 0.5, 0.13)
assert(handle() == nil, "paging takes priority")
adjust.swipe_values = "on_page"
assert(handle() == nil)
assert(sent[#sent].swipe_pages and sent[#sent].swipe_values)
local previous = formPage
formPage = sent[#sent]
assert(previous.revision ~= formPage.revision)
local function mixed()
    return form.step(77, "settings", "settings", false,
        {left=true, right=true, accept=true, tab_left=true, tab_right=true}, fields.hit)
end
drag(7, "adjust_right", 0.5, 0.13)
local direction, id = mixed()
assert(direction == "right" and id == "volume")
drag(8, "adjust_left", 0.5, 0.24)
assert(mixed() == "tab_right", "button must not activate on page swipe")
drag(9, "adjust_right", 0.5, 0.5)
assert(mixed() == "tab_left")
drag(10, "tab_right", 0.5, 0.13)
assert(mixed() == "tab_right", "explicit tab button became an adjustment")
drag(11, "adjust_left", 0.5, 0.13)
adjust.swipe_pages = false
assert(mixed() == nil and not sent[#sent].swipe_pages and sent[#sent].swipe_values)
form.poll(77, "settings", true)
assert(sent[#sent].back_only and not sent[#sent].swipe_values)
form.close()
print("Opt-in adjustments, control identity and page isolation passed")

-- Back drawn inside a menu should sound like the Back button. Only the
-- receipt for an accepted tap can carry this hint, never a new event.
do
    local phone = sdk().bind("example.arrow", {action_receipts=true})
    phone.poll(77, "page")
    listener({kind="probe", target=77, challenge=98})
    phone.poll(77, "page")
    local rev = sent[#sent].revision
    for seq, kind in {"tap", "tap", "back"} do
        listener({kind=kind, target=77, challenge=98, app="example.arrow",
            revision=rev, seq=seq, x=.06, y=.05})
        local function hit() return if seq == 1 then "back" else "accept" end
        local key, _, _, confirm, original = phone.step(77,"page","page",false,
            {back=true,accept=true}, hit)
        assert(key == (if seq == 2 then "accept" else "back"))
        local n = #sent
        confirm()
        confirm()
        assert(#sent == n+1 and sent[n+1].action_seq == seq)
        assert(sent[n+1].tap_back == (if seq == 1 then true else nil))
        assert(table.isfrozen(original) and table.isfrozen(sent[n+1]))
    end
    phone.close()
end

-- A physical press suspends touch for this tick. A stale callback must
-- never sound on the next press, after release or on another viewer.
do
    local phone = sdk().bind("example.radio", {action_receipts=true})
    local function press() return phone.physical(77, "list", "list") end
    assert(press() == nil)
    listener({kind="probe", target=77, challenge=99})
    phone.poll(77, "list")
    listener({kind="accept", app="example.radio", target=77, challenge=99,
        revision=sent[#sent].revision, seq=1})
    local old = assert(press())
    local play = assert(press())
    local page, n = sent[#sent], #sent
    assert(page.local_only and page.open)
    old("back")
    play("select")
    play("move")
    assert(#sent == n+1 and sent[#sent].navigation == "select")
    assert(sent[#sent].revision == page.revision and not sent[#sent].action_seq)
    old = assert(press())
    listener({kind="accept", app="example.radio", target=77, challenge=99,
        revision=page.revision, seq=2})
    assert(phone.poll(77, "list") == nil and not sent[#sent].local_only)
    n = #sent
    old("move")
    assert(#sent == n)
    old = assert(press())
    listener({kind="probe", target=77, challenge=100})
    n = #sent
    old("back")
    assert(#sent == n)
    old = assert(press())
    assert(phone.physical(77,"list","other") == nil and not sent[#sent].open)
    n = #sent
    old("move")
    assert(#sent == n)
    assert(phone.physical(-1,"list","list") == nil)
end
print("Physical navigation, pending gestures and stale sound callbacks passed")

local idle = sdk().bind("example.static")
for _, bad in {-1, 3.5, 2147483648} do
    idle.poll(bad, "page")
    repaint(bad)
    assert(not idle.needs_paint())
end
idle.poll(77, "page")
repaint(77)
idle.poll(78, "page")
assert(not idle.needs_paint())
print("One-shot redraw, blocked input and target changes passed")

-- Run the disposable notification script against real page reports and
-- receipts. Give it a separate VISE context, as in a game user script.
local function installNotice(vise, require)
LUA
    cat catalog-notice.luau
    cat <<'LUA'
end
local advance, observe, notices = nil, nil, 0
installNotice({
    events = {on=function(topic, f) assert(topic == "ifruit:page_v1") observe = f end},
    on_tick = function(f) advance = f end,
    log = function() end,
}, function(name)
    assert(name == "phone_comms")
    return {contact=function()
        return {notify=function(_, body, options)
            assert(body == "Meet by the pier." and options.vibrate == false)
            notices += 1
        end}
    end}
end)
vise.events.emit = function(topic, report)
    assert(topic == "ifruit:page_v1")
    observe(report)
end
local options = {action_receipts=true}
local catalog = sdk().bind("palmshift_rt", options)
local function search()
    options.catalog_search = {left=45, top=145, right=955, bottom=220}
    catalog.poll(77, "search")
    listener({kind="probe", target=77, challenge=101})
    catalog.poll(77, "search")
end
local function seconds(n)
    for _ = 1, n * 4 do advance(0.25) end
end
local function move()
    local play = assert(catalog.physical(77, "search", "search"))
    play("move")
    catalog.poll(77, "search")
end
search()
seconds(3)
move()
seconds(3)
assert(notices == 1, "moving the selection postponed the preview")
move()
seconds(7)
assert(notices == 1, "moving the selection triggered a duplicate")
local function filters()
    options.catalog_search = nil
    catalog.poll(77, "filters")
end
filters()
search()
seconds(3)
filters()
seconds(4)
assert(notices == 1, "the preview fired on Filters")
search()
seconds(3)
catalog.close()
seconds(4)
assert(notices == 1, "the preview fired after closing the app")
search()
seconds(5)
assert(notices == 1)
seconds(1)
assert(notices == 2, "reopening Search did not restart the timer")
print("Catalog message timing, selection movement, close and reopen passed")
LUA
} >"$test_file"
"${LUAU:-luau}" "$test_file"
