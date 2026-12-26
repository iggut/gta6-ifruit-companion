-- Replay Help Me's installed play() with local stand-ins for VISE.
local DIR, OPT = "helpme/", {volume = 0.30}
local started, stopped, fallback, sent = {}, {}, {}, {}
local result = 1
local function play_at(file, x, y, z, options)
    table.insert(started, {file, x, y, z, options})
    if result == "error" then error("audio unavailable") end
    return result
end
local audio = {
    play_at = play_at,
    play = function(file) table.insert(fallback, file) return true end,
    stop = function(id) table.insert(stopped, id) end,
}
local events = {emit = function(topic, payload)
    table.insert(sent, {topic, payload})
end}
local vise = {audio = audio, events = events}
-- INSERT PLAY

for i, name in {"ring", "pickup", "hangup"} do
    result = i
    play(name)
    assert(last_sound == i and #started == i and #stopped == i - 1)
    if i > 1 then assert(stopped[i - 1] == i - 1) end
    local call = started[i]
    assert(call[1] == DIR .. name .. ".opus" and call[2] == 0 and call[3] == 0 and call[4] == 0)
    assert(call[5].volume == OPT.volume and call[5].near == 10 and call[5].far == 20)
    assert(#sent == i and sent[i][1] == "ifruit:sound_v1")
    assert(sent[i][2].cue == (if name == "ring" then "ringback" else name))
    for key in sent[i][2] do assert(key == "cue") end
end

-- Voice lines and unrecognized names keep playing only in game.
for _, name in {"answer", "bye", "busy", "police", "ems", "fire", "tow", "ringback", "other"} do
    result += 1
    play(name)
    assert(last_sound == result and #started == result and #sent == 3)
end
OPT.volume = 0
play("pickup")
assert(last_sound == nil and #started == result and #stopped == result and #sent == 3)
OPT.volume = 0.5
result = nil
play("ring")
assert(last_sound == nil and #sent == 3)
for _, invalid in {"error", false, "1", 0, -1, 1.5, 2^32} do
    result = invalid
    play("hangup")
    assert(#sent == 3 and #fallback == 0)
end

audio.play_at = nil
play("ring")
assert(#fallback == 1 and fallback[1] == "helpme/ring.opus" and #sent == 3)
vise.audio = nil
play("pickup")
assert(#sent == 3 and #fallback == 1)

-- An unavailable or failing bus must leave the mod's own playback intact.
vise.audio, audio.play_at = audio, play_at
vise.events, result = nil, 41
play("pickup")
assert(last_sound == 41)
vise.events, result = {emit = function() error("bus offline") end}, 42
play("hangup")
assert(last_sound == 42 and stopped[#stopped] == 41 and #sent == 3)
print("Help Me call cues, voice isolation, mute, failures and fallback passed")
