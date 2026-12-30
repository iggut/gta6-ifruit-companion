//! Mirror standard cues and scope call controls to one PhoneComms handle.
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
        // 1.2.1-pengvin.1 also truncates conversation previews on UTF-8 boundaries.
        "843f04a13a14cce2f59d864b6f6c7dfc2521ad511a81316375e1858bf880796b"
        | "26d9898e08c9e30b056e9644c61b832889c0a9945ea0b4e3420c76b937f1cd5a" => true,
        _ => return None,
    };
    let mut s = input.to_owned();
    // PhoneComms' emit() already checks for the event API and uses pcall.
    // Keep a ring tied to the exact incoming call that played it. A
    // callback can end the call synchronously or start a different one.
    edit(
        &mut s,
        r#"local function phone_sound(cue: number)
    if native_ready() then
        pcall((vise :: any).native.call, PHONE_PLAY_SOUND, "u32->b", cue)"#,
        r#"local ringing: number? = nil
local function release_ring(call: CallState)
    if ringing and ringing == call.native_call then
        local id = ringing
        ringing = nil
        emit("ifruit:ring_v1", {app="PhoneComms", id=id, playing=false})
    end
end

local function ifruit_sound(cue: number)
    if cue == 0xE078DA14 and live_call and live_call.direction == "in" and live_call.native_call then
        ringing = live_call.native_call
        emit("ifruit:ring_v1", {app="PhoneComms", id=ringing, playing=true})
        return
    end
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
    for name in ["native_call_end", "connect_call"] {
        let head = format!("local function {name}(call: CallState)");
        edit(&mut s, &head, &format!("{head}\n    release_ring(call)"))?;
    }
    // Retain the mod's preview duration and vibration choice on the existing
    // notification. Sound and silent delivery still use their own paths.
    edit(
        &mut s,
        r#"    emit("vise.phone.notify", payload)"#,
        r#"    if o.vibrate == false then payload.vibrate = false end
    if seconds > 0 and seconds ~= 4 then payload.duration_ms = math.floor(seconds * 1000) end
    emit("vise.phone.notify", payload)"#,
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
    edit(
        &mut s,
        "type CallState = {",
        "type CallState = {\n    ifruit_attempt: number?,\n    ifruit_retired: boolean?,",
    )?;
    // VISE delivers events outside poll_keys too. Never call the mod's handlers
    // from inside a subscriber. Sample the real clock to expire stalled input.
    edit(
        &mut s,
        "local function native_call_show(call: CallState, rec: ContactRec?)",
        r#"local remote = { revision = 0, serial = 0 }
local function remote_time()
    local time = (vise :: any).time
    if type(time) == "table" and type(time.clock) == "function" then
        local ok, t = pcall(time.clock)
        if ok and type(t) == "number" and t >= 0 and t < math.huge then return t end
    end
    return nil
end

-- A second script can replace VISE's single call slot. Read its snapshot
-- only when publishing an offer or about to consume a remote press.
local function owns_call(call, phase)
    local phone = phone_api()
    if not phone or type(phone.call_state) ~= "function" then return false end
    if phase ~= "dialing" and not call.native_call then return false end
    local ok, state = pcall(phone.call_state)
    if not ok or type(state) ~= "table" then return false end
    if phase == "dialing" then
        return not call.native_call and state.active_id == 0 and state.is_on_call == false
            and (state.state == "idle" or state.state == "ended")
    end
    return state.active_id == call.native_call and state.state == phase
end

-- PhoneComms calls both directions "ringing" but creates no native
-- outgoing slot until connection. Use this subscriber's unique VISE
-- event token and a per-attempt serial across both outgoing phases.
local function phase_of(call)
    return if call.direction == "out" and call.phase == "ringing" then "dialing" else call.phase
end

local function report_call(call, phase)
    local owner = call.ifruit_attempt or call.native_call
    local dialer = if call.ifruit_attempt then remote.token else nil
    if not remote.token or call.ifruit_retired or type(owner) ~= "number"
        or owner <= 0 or owner > 4294967295 or owner % 1 ~= 0 then return end
    local t = remote_time()
    if phase ~= "closed" and (live_call ~= call or not t) then return end
    local same = owner == remote.owner and dialer == remote.dialer and phase == remote.phase
    -- Slow frames often alternate with very short catch-up polls. Require
    -- two slow intervals in the last four so one hitch cannot extend a tap.
    if not same then remote.s1, remote.s2, remote.s3 = 0, 0, 0 end
    local step = if same then t - remote.poll else 0
    local slow = if step >= 0.06 and step <= 0.25 then 1 else 0
    remote.wait = if slow + remote.s1 + remote.s2 + remote.s3 >= 2 then 0.25 else 0.1
    remote.poll, remote.s1, remote.s2, remote.s3 = t, slow, remote.s1, remote.s2
    if same and t - remote.at < 0.4 then return end
    if phase == "closed" or not owns_call(call, phase) then
        call.ifruit_retired = true
        if remote.owner ~= owner or remote.dialer ~= dialer then return end
        phase, same = "closed", false
    end
    if not same then remote.pending = nil end
    remote.previousAt = if same then remote.at else nil
    remote.revision += 1
    remote.owner = if phase == "closed" then nil else owner
    remote.dialer = dialer
    remote.phase, remote.at = phase, t
    local elapsed = if phase == "connected" then math.floor(call.elapsed_ms / 1000) else nil
    local rec = if call.contact_id then contacts[call.contact_id] else nil
    local avatar = if rec then icon_key(rec.avatar) else nil
    if type(avatar) ~= "string" then avatar = nil end
    local standard = if phase == "ringing" and call.ringtone == nil then true else nil
    emit("ifruit:call_v1", {owner=owner, phase=phase, name=call.name, revision=remote.revision,
        avatar=avatar, default_ring=standard,
        dialer=dialer, elapsed_s=elapsed})
end

local function same_call(p)
    local call = live_call
    return remote.token and remote.owner and type(p) == "table"
        and call and not call.ifruit_retired and (call.ifruit_attempt or call.native_call) == remote.owner
        and p.dialer == remote.dialer and (if call.ifruit_attempt then remote.token else nil) == remote.dialer
        and p.owner == remote.owner and phase_of(call) == remote.phase and p.phase == remote.phase
end

local function matches_call(p, t)
    if not t or not same_call(p) then return false end
    local age = t - remote.at
    if age < 0 then return false end
    local current = p.revision == remote.revision
    local previous = remote.previousAt and p.revision == remote.revision - 1
    if p.received_ms == nil then
        return (current and age <= 0.5)
            or (previous and age <= 0.1 and remote.at - remote.previousAt <= 0.5)
    end
    -- Host admission is relative to the exact original report. Subtract
    -- its age at receipt, never the age of a newer heartbeat. At most one
    -- renewal and 250 ms of transport through the game thread are allowed.
    local ms = p.received_ms
    if type(ms) ~= "number" or ms % 1 ~= 0 or ms < 0 or ms > 500 then return false end
    local start = if current then remote.at elseif previous then remote.previousAt else nil
    if not start then return false end
    local received = start + ms / 1000
    return received <= remote.at + (if current then age else 0)
        and t - received < 0.251 -- offset rounded down to whole milliseconds
end

local function request_call(p)
    if remote.pending or not remote.owner then return end
    local t = remote_time()
    if not matches_call(p, t) then return end
    if (p.phase == "ringing" and (p.action == "answer" or p.action == "decline"))
        or (p.phase == "dialing" and p.action == "cancel")
        or (p.phase == "connected" and p.action == "hangup") then
        -- Bind the validated tap to this exact poll's heartbeat.
        remote.pending = {owner=p.owner, dialer=p.dialer, phase=p.phase, revision=remote.revision, action=p.action,
            at=t, budget=remote.wait}
    end
end

local bus = (vise :: any).events
if type(bus) == "table" and type(bus.on) == "function" and type(bus.emit) == "function" then
    local ok, token = pcall(bus.on, "ifruit:call_input_v1", request_call)
    if ok and type(token) == "number" and token > 0 and token <= 4294967295 and token % 1 == 0 then
        remote.token = token
    end
end

local function native_call_show(call: CallState, rec: ContactRec?)"#,
    )?;
    edit(
        &mut s,
        "    live_call = call",
        r#"    if direction == "out" then
        remote.serial += 1
        call.ifruit_attempt = remote.serial
    end
    live_call = call"#,
    )?;
    // A cancelled call has no native handle. Withdraw its prompt before
    // the early return, including on unload or PhoneComms.clear().
    edit(
        &mut s,
        "local function native_call_end(call: CallState)",
        r#"local function native_call_end(call: CallState)
    report_call(call, "closed")"#,
    )?;
    edit(
        &mut s,
        "        pcall(call.on_answer, rec.handle)\n    end",
        r#"        pcall(call.on_answer, rec.handle)
    end
    report_call(call, call.phase)"#,
    )?;
    edit(
        &mut s,
        "        direction = direction,\n    })",
        r#"        direction = direction,
    })
    if incoming then report_call(call, call.phase) end"#,
    )?;
    edit(
        &mut s,
        r#"            end_call(if incoming then "decline" elseif call.phase == "ringing" then "cancel" else "hangup")
        end"#,
        r#"            end_call(if incoming then "decline" elseif call.phase == "ringing" then "cancel" else "hangup")
        elseif remote.token then
            local pending = remote.pending
            remote.pending = nil
            if pending then
                local t = remote_time()
                -- At the next poll check the tap age and the native call
                -- itself. The previous report may now be due for renewal.
                if t and pending.revision == remote.revision and same_call(pending)
                    and t >= pending.at and t - pending.at <= pending.budget then
                    if not owns_call(call, pending.phase) then report_call(call, "closed")
                    elseif pending.action == "answer" then connect_call(call)
                    else end_call(pending.action) end
                end
            end
            if live_call == call then report_call(call, phase_of(call)) end
        end"#,
    )?;
    edit(
        &mut s,
        "    release_native()",
        r#"    release_native()
    local token = remote.token
    remote.token, remote.pending = nil, nil
    if token and type(bus.off) == "function" then pcall(bus.off, token) end"#,
    )?;
    Some(s)
}

#[cfg(test)]
pub(super) const HARNESS: &str = r#"
local cues, sounds, files, rings, notices = {}, {}, {}, {}, {}
local shown, played, ended = 1, true, true
local reports, listener, unload, key, pad = {}, nil, nil, nil, nil
local clock, nextID, refused = 0, 41, false
local activeID, nativePhase, reads = 0, "idle", 0
local vise = {
    on_tick = function() end, on_unload = function(cb) unload = cb end,
    time = {clock = function() return clock end},
    input = {just_pressed = function(k) return key == k end,
        pad_just_pressed = function(k) return pad == k end},
    joaat = function() return 123 end,
    events = { emit = function(topic, payload)
        if topic == "vise.phone.notify" then table.insert(notices, payload) end
        if topic == "ifruit:sound_v1" then table.insert(cues, payload) end
        if topic == "ifruit:ring_v1" then table.insert(rings, payload) end
        if topic == "ifruit:call_v1" then table.insert(reports, payload) end
    end, on = function(topic, cb)
        if topic == "ifruit:call_input_v1" then listener = cb return 123 end
    end },
    audio = { play = function(file) table.insert(files, file) end },
    gameui = { phone = {
        call_show = function(_, _, _, _, phase)
            if refused then return 0 end
            nextID += 1
            activeID, nativePhase = nextID, phase
            return nextID
        end,
        call_update = function(id, _, _, _, _, phase)
            if id ~= activeID then return false end
            nativePhase = phase
            return true
        end,
        call_end = function(id)
            if id ~= activeID or not ended then return false end
            activeID, nativePhase = 0, "ended"
            return true
        end,
        call_state = function()
            reads += 1
            return {active_id=activeID, state=nativePhase, applied=false, is_on_call=false}
        end,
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
assert(#notices == 1 and notices[1].vibrate == nil)
assert(contact:send_text("SMS", {vibrate=false, seconds=2.75}))
assert(#notices == 2 and notices[2].vibrate == false, "SMS opted out of vibration")
expect("message")
assert(#sounds == 2 and sounds[1] == 0x175D347A and sounds[2] == 0x175D347A)
assert(contact:send_text("silent", {silent=true}))
assert(#notices == 2, "silent text sent a preview")
assert(contact:notify("muted", {sound=false, vibrate=false, seconds=8}))
assert(#notices == 3 and notices[3].vibrate == false, "notification opted out of vibration")
assert(contact:notify("custom", {sound="custom.wav"}))
assert(#notices == 4 and notices[4].vibrate == nil, "an earlier opt-out muted a later notice")
assert(notices[1].duration_ms == nil and notices[4].duration_ms == nil)
assert(notices[2].duration_ms == 2750 and notices[3].duration_ms == 8000)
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
assert(#rings == 1 and rings[1].id == nextID and rings[1].playing and #cues == 0)
assert(rings[1].app == "PhoneComms")
for key in rings[1] do assert(key == "app" or key == "id" or key == "playing") end
assert(sounds[#sounds] == 0xE078DA14)
assert(contact:answer())
assert(#rings == 2 and rings[2].id == nextID and rings[2].playing == false)
assert(contact:hangup())
expect("end")
assert(contact:call_incoming() and contact:decline())
assert(#rings == 2, "no stop without a successful ring")
assert(contact:call_incoming())
comms.tick(0.01)
assert(contact:decline())
assert(#rings == 4 and rings[3].playing and rings[4].playing == false and rings[4].id == nextID)
played = false
assert(contact:call_incoming())
comms.tick(0.01)
assert(contact:decline() and #rings == 4)
played = true
assert(contact:call_incoming({ringtone="custom-ring.wav"}))
comms.tick(0.01)
assert(files[3] == "custom-ring.wav" and contact:answer() and contact:hangup())
assert(#rings == 4)
ended = false
assert(contact:call_incoming() and contact:answer() and contact:hangup())
assert(#cues == 0)
ended = true

local function last(phase)
    local p = reports[#reports]
    assert(p and p.phase == phase and p.name == "Private name", "expected phase " .. phase)
    if p.dialer then assert(p.dialer == 123 and p.owner > 0)
    else assert(p.owner == nextID and phase ~= "dialing") end
    assert(p.revision > 0 and p.revision % 1 == 0)
    for k in p do assert(k == "owner" or k == "phase" or k == "name" or k == "revision" or k == "elapsed_s" or k == "dialer" or k == "avatar" or k == "default_ring") end
    if phase == "connected" then assert(type(p.elapsed_s) == "number" and p.elapsed_s >= 0 and p.elapsed_s % 1 == 0)
    else assert(p.elapsed_s == nil) end
    if #reports > 1 then assert(p.revision > reports[#reports-1].revision) end
    return p
end
local function command(p, action)
    listener({owner=p.owner, dialer=p.dialer, phase=p.phase, revision=p.revision, action=action})
end
local function tick(dt)
    clock += dt
    comms.tick(dt)
    key, pad = nil, nil
end
local answers, declines, hung = 0, 0, {}
local opts = {
    on_answer = function() answers += 1 end,
    on_decline = function() declines += 1 end,
    on_hangup = function(_, reason) table.insert(hung, reason) end,
}
assert(contact:call_incoming(opts))
local ring = last("ringing")
listener(false)
listener({owner=ring.owner, phase=ring.phase, action="answer"})
command({owner=ring.owner + 1, phase=ring.phase, revision=ring.revision}, "answer")
command({owner=ring.owner, phase="connected", revision=ring.revision}, "hangup")
command({owner=ring.owner, phase=ring.phase, revision=ring.revision+1}, "answer")
command(ring, "hangup")
command(ring, "anything")
tick(0.01)
assert(contact:call_info().phase == "ringing")
tick(0.34)
assert(last("ringing") == ring and contact:call_info().phase == "ringing")
tick(0.06)
local beat = last("ringing")
assert(beat ~= ring)
command(ring, "answer") -- in flight across the heartbeat
command(beat, "decline")
assert(answers == 0 and contact:call_info().phase == "ringing")
tick(0.02)
local connected = last("connected")
assert(answers == 1 and declines == 0 and contact:call_info().phase == "connected")
command(beat, "decline")
command(connected, "decline")
command(connected, "answer")
tick(0.01)
assert(answers == 1 and contact:call_info().phase == "connected")
tick(0.4)
local nextBeat = last("connected")
assert(nextBeat ~= connected)
tick(0.11)
command(connected, "hangup") -- grace elapsed
tick(0.01)
assert(contact:call_info().phase == "connected")
command(nextBeat, "hangup")
command(nextBeat, "hangup")
tick(0.01)
last("closed")
assert(contact:call_info() == nil and #hung == 1 and hung[1] == "hangup")

assert(contact:call_incoming(opts))
local second = last("ringing")
command(ring, "answer")
tick(0.01)
assert(answers == 1 and contact:call_info().phase == "ringing")
command(second, "answer")
pad = "B"
tick(0.01)
last("closed")
assert(answers == 1 and declines == 1 and hung[2] == "decline")
assert(contact:call_incoming(opts))
command(last("ringing"), "decline")
key = "UP"
tick(0.01)
assert(answers == 2 and declines == 1)
command(last("connected"), "hangup")
assert(contact:hangup())
assert(contact:call_incoming(opts))
tick(0.01)
local third = last("ringing")
assert(contact:call_info().phase == "ringing")
command(third, "answer")
tick(0.12) -- queued input expires even while the report is current
assert(contact:call_info().phase == "ringing")
clock += 0.6
command(third, "answer") -- script stalled before delivery
tick(0.01)
assert(contact:call_info().phase == "ringing")
command(last("ringing"), "decline")
tick(0.01)
last("closed")
assert(declines == 2 and answers == 2)

assert(contact:call_incoming({on_answer = function(handle) handle:hangup() end}))
command(last("ringing"), "answer")
tick(0.01)
last("closed") -- synchronous callbacks cannot resurrect a call
assert(contact:call_info() == nil)
assert(contact:call_incoming({timeout_ms=50, missed_text=false}))
command(last("ringing"), "answer")
tick(0.06)
last("closed") -- the original timeout wins over a queued tap
assert(contact:call_info() == nil)

-- At 6 FPS the bus can deliver a tap just after poll_keys renewed
-- the same call. It still belongs to the next physical-input poll.
local function slow_call()
    assert(contact:call_incoming())
    local first = last("ringing")
    tick(0.15)
    tick(0.15)
    tick(0.15)
    assert(last("ringing") ~= first)
    return first
end
local previous = slow_call()
command(previous, "answer")
tick(0.16)
assert(contact:call_info().phase == "connected", "lost answer across a slow frame")
-- The heartbeat was fresh on arrival (316 ms), but its age at
-- the next input poll is 501 ms. Recheck the live native session.
tick(0.16)
tick(0.156)
command(last("connected"), "hangup")
tick(0.185)
assert(contact:call_info() == nil, "lost hangup at heartbeat boundary")
last("closed")
previous = slow_call()
clock += 0.11
command(previous, "answer") -- too late on arrival, even at low FPS
tick(0.14)
assert(contact:call_info().phase == "ringing")
command(last("ringing"), "decline")
tick(0.16)
last("closed")
slow_call()
command(last("ringing"), "answer")
tick(0.26) -- a stalled game must still discard the pending command
assert(contact:call_info().phase == "ringing" and contact:decline())
slow_call()
command(last("ringing"), "answer")
pad = "B"
tick(0.16)
last("closed")
assert(contact:call_info() == nil)

-- The handset tap reached the host before renewal, then the game bus
-- delivered it just over 100 ms after the next report (REDMAGIC trace).
local function admitted(p, action, ms)
    listener({owner=p.owner, phase=p.phase, revision=p.revision, action=action, received_ms=ms})
end
-- REDMAGIC at 8 FPS alternated short catch-up ticks with long frames.
-- Answer was delivered 9 ms after a poll and waited 189 ms for the next.
assert(contact:call_incoming())
local uneven = last("ringing")
tick(0.070)
tick(0.003)
tick(0.071)
tick(0.096)
clock += 0.009
admitted(uneven, "answer", 152)
tick(0.189)
assert(contact:call_info().phase == "connected", "lost answer on uneven frames")
command(last("connected"), "hangup")
tick(0.12) -- no inherited grace after a phase change
assert(contact:call_info().phase == "connected" and contact:hangup())
assert(contact:call_incoming())
tick(0.016)
tick(0.170)
tick(0.016)
command(last("ringing"), "answer")
tick(0.12) -- one hitch cannot extend a tap
assert(contact:call_info().phase == "ringing" and contact:decline())

previous = slow_call()
clock += 0.10046
admitted(previous, "answer", 390)
tick(0.099)
assert(contact:call_info().phase == "connected", "lost tap during host to VISE delivery")
assert(contact:hangup())
assert(contact:call_incoming())
local late = last("ringing")
tick(0.16)
tick(0.16)
tick(0.202) -- prior report aged past 500 ms while the tap was already queued
admitted(late, "decline", 350)
tick(0.16)
last("closed")
previous = slow_call()
clock += 0.11
for _, bad in {false, "420", -1, 501, 440.5, 300, 0/0} do
    admitted(previous, "answer", bad)
end
tick(0.14)
assert(contact:call_info().phase == "ringing" and contact:decline())
previous = slow_call()
clock += 0.11
admitted(previous, "answer", 400)
activeID += 1
tick(0.14)
last("closed")
assert(contact:call_info().phase == "ringing" and contact:decline())

-- A different script can replace the one native slot without reporting
-- to iFruit. Only our remote offer closes. The mod still owns local keys.
assert(contact:call_incoming())
local displaced = last("ringing")
local beforeReads = reads
tick(0.01)
assert(reads == beforeReads)
command(displaced, "answer")
activeID += 100
tick(0.01)
last("closed")
assert(contact:call_info().phase == "ringing")
local count = #reports
tick(0.41)
key = "UP"
tick(0.01)
assert(contact:call_info().phase == "connected" and contact:hangup())
assert(#reports == count and activeID == nextID + 100)
assert(contact:call_incoming() and contact:answer())
command(last("connected"), "hangup")
nativePhase = "ended"
tick(0.01)
last("closed")
assert(contact:call_info().phase == "connected" and contact:hangup())
assert(contact:call_incoming())
activeID += 100
tick(0.41)
last("closed")
assert(contact:decline())
count = #reports
local phone = vise.gameui.phone
local query = phone.call_state
for _, unavailable in {false, function() error("offline") end, function() return false end} do
    phone.call_state = unavailable or nil
    assert(contact:call_incoming())
    tick(0.41)
    assert(contact:answer() and contact:hangup())
    assert(#reports == count)
end
phone.call_state = query
-- A cancellation uses only the originating adapter and attempt. A
-- generic call event, a different subscriber or a stale tap cannot act.
local priorRings = #rings
local reasons = {}
local out = {connect_ms=800, on_hangup=function(_,reason) table.insert(reasons,reason) end}
activeID, nativePhase = 0, "idle"
assert(contact:start_call(out))
tick(0.02)
local dial = last("dialing")
assert(dial.dialer == 123 and activeID == 0 and #rings == priorRings)
command({owner=dial.owner, phase=dial.phase, revision=dial.revision}, "cancel")
command({owner=dial.owner, dialer=124, phase=dial.phase, revision=dial.revision}, "cancel")
command(dial, "hangup")
command(dial, "answer")
tick(0.02)
assert(contact:call_info().phase == "ringing")
command(dial, "cancel")
command(dial, "cancel")
tick(0.02)
assert(contact:call_info() == nil and #reasons == 1 and reasons[1] == "cancel")
last("closed")
assert(activeID == 0 and #rings == priorRings)
table.clear(reasons)
assert(contact:start_call(out))
tick(0.41)
local secondDial = last("dialing")
assert(secondDial.owner ~= dial.owner)
command(dial, "cancel")
tick(0.02)
assert(contact:call_info().phase == "ringing")
-- The call connects between the subscriber and the input poll.
command(secondDial, "cancel")
tick(0.38)
local dialled = last("connected")
assert(dialled.elapsed_s == 0 and #rings == priorRings and dialled.owner == secondDial.owner)
command(secondDial, "cancel")
command(dialled, "cancel")
command(dialled, "decline")
command(dialled, "answer")
tick(0.02)
tick(1.2)
local renewed = last("connected")
assert(renewed.elapsed_s == 1 and renewed.owner == dialled.owner and #reasons == 0)
table.clear(cues)
command(renewed, "hangup")
tick(0.02)
last("closed")
assert(contact:call_info() == nil and #reasons == 1 and reasons[1] == "hangup")
expect("end")
-- The old tap cannot end a replacement call, including one owned by another script.
assert(contact:start_call(out))
tick(0.81)
local replacement = last("connected")
command(renewed, "hangup")
tick(0.02)
assert(#reasons == 1 and contact:call_info().phase == "connected")
command(replacement, "hangup")
activeID += 1
tick(0.02)
last("closed")
assert(#reasons == 1 and contact:call_info().phase == "connected")
assert(contact:hangup())
-- Do not cancel a script call if a native call took the slot.
activeID, nativePhase = 0, "ended"
assert(contact:start_call(out))
tick(0.02)
command(last("dialing"), "cancel")
activeID, nativePhase = 999, "connected"
tick(0.02)
last("closed")
assert(activeID == 999 and contact:call_info().phase == "ringing")
assert(contact:hangup() and activeID == 999)
count = #reports
assert(contact:start_call(out))
tick(0.02)
assert(#reports == count)
key = "DOWN"
tick(0.02)
assert(contact:call_info() == nil and reasons[#reasons] == "cancel")
assert(activeID == 999 and #reports == count)
activeID, nativePhase = 0, "idle"
beforeReads = reads
refused = true
assert(contact:start_call({connect_ms=0}))
tick(0.41)
assert(contact:call_info().phase == "connected" and contact:hangup())
assert(contact:call_incoming())
tick(0.41)
assert(contact:answer() and contact:hangup())
assert(#reports == count and reads == beforeReads)
refused = false
assert(contact:call_incoming(opts))
local final = last("ringing")
command(final, "answer")
unload("reload")
last("closed")
command(final, "answer")
tick(0.01)
assert(answers == 2 and contact:call_info() == nil)

vise.events.emit = function() error("no listener") end
local before = #sounds
assert(contact:notify("unchanged native"))
assert(#sounds == before + 1)
for _, events in {false, {emit=function() end}, {on=function() error("full") end, emit=function() end}} do
    vise.events = events or nil
    local bare = loadComms()
    local localOnly = bare.contact({name="Call", id="local"})
    assert(localOnly:call_incoming())
    key = "UP"
    bare.tick(0.01)
    assert(localOnly:call_info().phase == "connected")
    key = "DOWN"
    bare.tick(0.01)
    key = nil
    assert(localOnly:call_info() == nil)
end
print("PhoneComms sound, privacy, scoped call controls and physical priority passed")
"#;
