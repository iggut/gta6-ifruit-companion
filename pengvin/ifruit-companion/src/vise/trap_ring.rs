//! ViceHustling calls VISE's native API directly. Its own playback check can
//! confirm the default incoming ring without changing the mod's audio path.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) const PATH: &str = "lib/drug_ring.luau";

pub(super) fn adapt(path: &str, input: &str) -> Option<String> {
    // ViceHustling 1.7.1-pengvin.1. The menu and ring library can be
    // customized independently. Each adapter pins only its own source.
    if path != PATH
        || format!("{:x}", Sha256::digest(input.as_bytes()))
            != "9a48d6cedfab03c38094e04c02558c975fe5c13241d3bafed70f526e9ef49b25"
    {
        return None;
    }
    let mut s = input.to_owned();
    edit(
        &mut s,
        "local function drop_sound()",
        r#"local ringSerial = 0
local function reportRing(playing)
    if type(vise.events) == "table" then
        pcall(vise.events.emit, "ifruit:ring_v1", {app="ViceHustling", id=ringSerial, playing=playing})
    end
end
local function drop_sound()
    if st.ifruit_playing then
        st.ifruit_playing = false
        reportRing(false)
    end"#,
    )?;
    // The soundset can be loaded earlier and reused across several calls.
    // Remember only whether the actual set and sound were the defaults.
    edit(
        &mut s,
        "st.slot = slot",
        r#"st.slot = slot
		st.ifruit_set = cfg.set == "cellphone_ringtones" and st.bank == nil"#,
    )?;
    edit(
        &mut s,
        "st.id = id",
        r#"st.id = id
	st.ifruit_ring = st.ifruit_set and st.bank == nil and cfg.sound == "cellphone_ringtone_01""#,
    )?;
    // This branch runs once per sound, after SOUND_IS_PLAYING returns true.
    edit(
        &mut s,
        "st.heard, st.mute = true, 0",
        r#"st.heard, st.mute = true, 0
				if st.ifruit_ring and type(cfg) == "table" and cfg.on == true and type(vise.events) == "table" then
					ringSerial = ringSerial % 4294967295 + 1
					st.ifruit_playing = true
					reportRing(true)
				end"#,
    )?;
    Some(s)
}

#[cfg(test)]
pub(super) const HARNESS: &str = r#"
local cues, plays, fallback, released = {}, 0, 0, 0
local vise = {
    joaat = function() return 123 end, log = function() end,
    events = { emit = function(topic, payload) table.insert(cues, {topic, payload}) end },
}
local function loadRing()
-- INSERT SCRIPT
end
local audio = {
    bank_register = function() return true end,
    bank_loaded = function() return true end,
    play = function(file) if file == "local.wav" then fallback += 1 end end,
}
local playing = false
local function native(name)
    if name == "PLAYER::PLAYER_PED_ID" then return string.rep("0", 16) end
    if name == "AUDIO::_AUDIO_SOUNDBANK_CREATE" then return 3 end
    if name == "AUDIO::_AUDIO_SOUNDBANK_IS_LOADED" then return true end
    if name == "AUDIO::_AUDIO_SOUNDBANK_SOUND_CREATE" then return 4 end
    if name == "AUDIO::_AUDIO_SOUNDBANK_SOUND_PLAY" then plays += 1 end
    if name == "AUDIO::_AUDIO_SOUNDBANK_SOUND_IS_PLAYING" then return playing end
    if name == "AUDIO::_AUDIO_SOUNDBANK_SOUND_CLEANUP" then released += 1 end
end
local cfg = {on=true, set="cellphone_ringtones", sound="cellphone_ringtone_01", bank=""}
local ring = loadRing()
local muted = table.clone(cfg)
muted.on = false
assert(not ring.ring(muted, audio, native, 0, 43) and plays == 0)
assert(ring.ring(cfg, audio, native, 0, 43))
ring.step(cfg, audio, native, 1, true, true)
assert(#cues == 0 and plays == 1)
playing = true
ring.step(cfg, audio, native, 2, true, true)
assert(ring.ring(cfg, audio, native, 3, 43))
ring.step(cfg, audio, native, 4, true, true)
assert(#cues == 1 and plays == 1, "one event per confirmed sound")
assert(cues[1][1] == "ifruit:ring_v1" and cues[1][2].playing == true)
assert(cues[1][2].app == "ViceHustling" and cues[1][2].id > 0)
for key in cues[1][2] do assert(key == "app" or key == "id" or key == "playing") end
ring.step(cfg, audio, native, 5, true, false)
assert(released == 1 and #cues == 2 and cues[2][2].playing == false and cues[2][2].id == cues[1][2].id)
assert(ring.ring(cfg, audio, native, 6, 43))
ring.step(cfg, audio, native, 7, true, true)
ring.stop()
assert(#cues == 4 and plays == 2 and released == 2)
assert(cues[3][2].id ~= cues[1][2].id and cues[4][2].id == cues[3][2].id and not cues[4][2].playing)

for key, value in {set="other", sound="custom", bank="custom"} do
    local custom = table.clone(cfg)
    custom[key] = value
    local r = loadRing()
    assert(r.ring(custom, audio, native, 0, 43))
    r.step(cfg, audio, native, 1, true, true)
    r.stop()
end
playing = false
local r = loadRing()
assert(r.ring(cfg, audio, native, 0, 43))
for tick = 1, 30 do r.step(cfg, audio, native, tick, true, true, "local.wav") end
assert(fallback == 1 and #cues == 4, "custom or fallback sound leaked")
vise.events.emit = function() error("no listener") end
playing = true
assert(r.ring(cfg, audio, native, 31, 43))
r.step(cfg, audio, native, 32, true, true)
r.stop()
assert(plays == 7 and released == 7)
print("ViceHustling verified rings, fallback, custom audio and cleanup passed")
"#;
