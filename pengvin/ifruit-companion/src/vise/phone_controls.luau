local remote = { revision = 0, serial = 0 }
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
    -- Already one revision behind at host receipt. Measure the 100 ms
    -- grace from the renewal, then bound game delivery independently.
    if p.renewed_ms ~= nil then
        local ms = p.renewed_ms
        if not previous or p.received_ms ~= nil or remote.at - remote.previousAt > 0.5
            or type(ms) ~= "number" or ms % 1 ~= 0 or ms < 0 or ms > 100 then return false end
        local delay = age - ms / 1000
        return delay >= 0 and delay < 0.251
    end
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

local function remote_input(call, connect_call, end_call)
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
end
