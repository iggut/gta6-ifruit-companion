//! Mirror only the standard phone cues from known PhoneComms revisions.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn adapt(path: &str, input: &str) -> Option<String> {
    if path != "lib/phone_comms.luau" {
        return None;
    }
    let native_sms_sound = match format!("{:x}", Sha256::digest(input.as_bytes())).as_str() {
        // 0.9.7-pengvin.12 explicitly plays the SMS sound after each notice.
        "96b87df1385c840aeb17696db5916ffa80fb59cf877efaeb006704fd6687f184" => false,
        // 0.9.10 plays it inside _PHONE_NOTIFY for SMS (flags=1).
        "843f04a13a14cce2f59d864b6f6c7dfc2521ad511a81316375e1858bf880796b" => true,
        _ => return None,
    };
    let mut s = input.to_owned();
    // PhoneComms' emit() already checks for the event API and uses pcall.
    // The only data crossing this boundary is one of three constant names.
    edit(
        &mut s,
        r#"local function phone_sound(cue: number)
    if native_ready() then
        pcall((vise :: any).native.call, PHONE_PLAY_SOUND, "u32->b", cue)"#,
        r#"local function ifruit_sound(cue: number)
    local kind = if cue == 0x175D347A then "message"
        elseif cue == 0xE078DA14 then "ring"
        elseif cue == 0xC45824E7 then "end" else nil
    if kind then emit("ifruit:sound_v1", { cue = kind }) end
end

local function phone_sound(cue: number)
    if native_ready() then
        local ok, played = pcall((vise :: any).native.call, PHONE_PLAY_SOUND, "u32->b", cue)
        if ok and played == true then ifruit_sound(cue) end"#,
    )?;
    if native_sms_sound {
        edit(
            &mut s,
            "    elseif shown and o.sound ~= false and not is_sms then",
            r#"    elseif shown and o.sound ~= false and is_sms then
        ifruit_sound(0x175D347A)
    elseif shown and o.sound ~= false and not is_sms then"#,
        )?;
    }
    // The native call UI supplies its own hangup tone for connected calls.
    edit(
        &mut s,
        "        pcall(phone.call_end, call.native_call)",
        r#"        local ok, ended = pcall(phone.call_end, call.native_call)
        if ok and ended == true and call.phase == "connected" and call.ringtone == nil then
            ifruit_sound(0xC45824E7)
        end"#,
    )?;
    Some(s)
}

#[cfg(test)]
pub(super) const HARNESS: &str = r#"
local cues, sounds, files = {}, {}, {}
local shown, played, ended = 1, true, true
local vise = {
    on_tick = function() end, on_unload = function() end,
    joaat = function() return 123 end,
    events = { emit = function(topic, payload)
        if topic == "ifruit:sound_v1" then table.insert(cues, payload) end
    end },
    audio = { play = function(file) table.insert(files, file) end },
    gameui = { phone = {
        call_show = function() return 42 end,
        call_end = function(id) return id == 42 and ended end,
    } },
    native = {
        available = function() return true end,
        resolve = function() return "0x1" end,
        call = function(name, sig, arg, _, _, _, flags)
            if name == "VISE::_PHONE_NOTIFY" then
                -- 0.9.10 plays SMS inside the notification itself.
                if flags == 1 and shown > 0 then table.insert(sounds, 0x175D347A) end
                return shown
            elseif name == "VISE::_PHONE_PLAY_SOUND" then
                table.insert(sounds, arg)
                if played == nil then error("native unavailable") end
                return played
            end
        end,
    },
}
local function loadComms()
-- INSERT SCRIPT
end
local comms = loadComms()
local contact = comms.contact({name="Private name", id="private_id"})
local function expect(cue)
    assert(#cues == 1 and cues[1].cue == cue, "expected only " .. cue)
    for key in cues[1] do assert(key == "cue", "unexpected private data") end
    table.clear(cues)
end

assert(contact:notify("Private body"))
expect("message")
assert(contact:send_text("SMS"))
expect("message")
assert(#sounds == 2 and sounds[1] == 0x175D347A and sounds[2] == 0x175D347A)
assert(contact:send_text("silent", {silent=true}))
assert(contact:notify("muted", {sound=false}))
assert(contact:notify("custom", {sound="custom.wav"}))
assert(#cues == 0 and #sounds == 2 and files[1] == "custom.wav")
assert(contact:send_text("disabled", {sound=false}))
assert(contact:send_text("custom", {sound="sms.wav"}))
assert(#cues == 0 and files[2] == "sms.wav")
shown = 0
assert(contact:notify("rejected"))
assert(contact:send_text("rejected"))
shown = 1
played = false
assert(contact:notify("muted native"))
played = nil
assert(contact:notify("failed native"))
played = true
assert(#cues == 0)

assert(contact:call_incoming())
comms.tick(0.01)
expect("ring")
assert(sounds[#sounds] == 0xE078DA14)
assert(contact:answer() and contact:hangup())
expect("end")
assert(contact:call_incoming() and contact:decline())
assert(contact:call_incoming({ringtone="custom-ring.wav"}))
comms.tick(0.01)
assert(files[3] == "custom-ring.wav" and contact:answer() and contact:hangup())
ended = false
assert(contact:call_incoming() and contact:answer() and contact:hangup())
assert(#cues == 0)
vise.events.emit = function() error("no listener") end
local before = #sounds
assert(contact:notify("unchanged native"))
assert(#sounds == before + 1)
print("PhoneComms default cues, custom sounds, privacy and silent paths passed")
"#;
