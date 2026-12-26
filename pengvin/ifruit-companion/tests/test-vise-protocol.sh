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

assert(app.poll(77, "radar") == nil)
probe(78, 3)
assert(app.poll(77, "radar") == nil and #sent == 0)
probe(77, 3)
assert(app.poll(77, "radar") == nil and #sent == 1)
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
app.close()
assert(not sent[3].open)
assert(app.poll(77, "forecast") == nil)
tap(6, nil, 2)
assert(app.poll(77, "forecast") == nil)
print("Unlisted app, target filtering, duplicate events, page changes and close passed")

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
assert(step(true) == nil and not sent[#sent].open)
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
LUA
} >"$test_file"
"${LUAU:-luau}" "$test_file"
