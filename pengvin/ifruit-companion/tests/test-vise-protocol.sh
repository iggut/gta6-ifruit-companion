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
LUA
} >"$test_file"
"${LUAU:-luau}" "$test_file"
