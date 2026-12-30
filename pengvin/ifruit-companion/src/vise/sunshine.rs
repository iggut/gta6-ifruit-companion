//! The stock renderer only handles pad commands. The optional touch build
//! advertises support on its frames and tests taps against its own layout.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    // Identical in 0.17.2-pengvin.1 and 0.20.0-pengvin.1 after LF normalization.
    path == "real_garages_phone.luau"
        && matches!(
            format!("{:x}", Sha256::digest(source.as_bytes())).as_str(),
            "564c724be855a35a4c769bfc9cb8737eee0a792cb573e6f88334fb383daa3f85"
                // 0.23.1-pengvin.1 preserves minimum frame dimensions and handles tile refusal.
                | "9852fe390b62962e4ae34912f4b140256dbe4d738340091871335aef92c7ef57"
        )
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    // Only the pinned 0.23.1 controller clamps its frame dimensions.
    if source.contains("if msg.w >= W then msg.w else W") {
        edit(
            &mut s,
            "calls[id] = { app = open_app, at = vise.time.clock() }",
            r#"if fn ~= "ssr.status" or next(calls) then forgetStatus() end
        calls[id] = { app = open_app, at = vise.time.clock(), poll = fn == "ssr.status" }"#,
        )?;
        edit(
            &mut s,
            "calls[msg.id] = nil",
            r#"local poll = calls[msg.id].poll
    calls[msg.id] = nil
    statusReply(msg, poll)"#,
        )?;
        edit(
            &mut s,
            "if now - c.at > CALL_TIMEOUT then",
            "if now - c.at > CALL_TIMEOUT then\n            forgetStatus()",
        )?;
    }
    edit(
        &mut s,
        "local function close(reason: string)",
        r#"local remote, direct, compatible = nil, nil, false
local receipts, confirm, used
-- STATUS TRACKER
local function handsetFrame(msg)
    if not open_app or msg.seq <= newest_seq then return end
    local touch = msg.ifruit == 1
    local ack = touch and msg.ifruit_ack == 1
    -- Bind once per VM. A conflicting capability must never turn an
    -- intended positional tap into Select on the current highlight.
    if direct == nil then
        direct, receipts = touch, ack
        local ok, h = pcall(function()
            return require("ifruit_phone").bind("sunshine", {tap_select = not touch, action_receipts = ack})
        end)
        if ok and type(h) == "table" and h.step and h.close then remote = h end
    end
    compatible = direct == touch and receipts == ack
    statusDraw(msg)
    if not compatible and remote then remote.close() end
end
local allowed = { up = true, down = true, left = true, right = true, accept = true, back = true }
local physical, stickUntil = false, 0
local function observe(button)
    local held = is_held(button)
    if held then physical = true end
    return held
end
local function hit(x, y)
    if direct then return "accept", {x=x, y=y} end
    return "accept"
end
local function remoteInput(drawn)
    if not remote then return end
    if not compatible or open_app ~= "sunshine" or closing or lost_at or not rt.attached or rt.restoring
        or not frame or newest_seq <= 0 or physical or vise.time.clock() < stickUntil then
        forgetStatus()
        remote.close()
        return
    end
    -- A frame that arrived during render has not been shown yet.
    -- Drop queued repeats instead of letting another press answer a dialog.
    local key, point, held, handled, receipt = remote.step(
        rt.id, if drawn == newest_seq then pageToken else nil, pageToken, false, allowed, hit)
    if not key or (held and held > 0) or used == newest_seq then return end
    forgetStatus()
    used, confirm = newest_seq, handled
    local button = if key == "accept" then "a" elseif key == "back" then "b" else key
    if not direct then
        to_host({ t = "pad", b = button })
    elseif point then
        to_host({ t = "ifruit", seq = newest_seq, receipt = receipt, b = "tap", x = point.x, y = point.y })
    else
        to_host({ t = "ifruit", seq = newest_seq, receipt = receipt, b = button })
    end
end

local function close(reason: string)
    if remote then remote.close() end
    forgetStatus()
    used, stickUntil, confirm = nil, 0, nil"#,
    )?;
    edit(
        &mut s,
        "on_frame(msg.key, msg.name,",
        "handsetFrame(msg)\n\t\ton_frame(msg.key, msg.name,",
    )?;
    edit(
        &mut s,
        r#"elseif t == "apps" and type(msg.list) == "table" then"#,
        r#"elseif t == "ifruit_handled" then
        if compatible and confirm and msg.app == "sunshine" and msg.seq == used
            and open_app == msg.app and not closing and not lost_at and rt.attached and not rt.restoring then
            confirm()
            confirm = nil
        end
    elseif t == "apps" and type(msg.list) == "table" then"#,
    )?;
    // Sunshine scrolls with the physical stick through a separate event.
    edit(
        &mut s,
        r#"to_host({ t = "event", name = msg.name, v = msg.v })"#,
        r#"forgetStatus()
        if msg.name == "ssr.stick" then stickUntil = vise.time.clock() + 0.4 end
        to_host({ t = "event", name = msg.name, v = msg.v })"#,
    )?;
    // Observe the original reader once. A held button has priority even on
    // ticks where the app's own debounce/repeat logic emits no press.
    edit(
        &mut s,
        "for _, press in buttons:step(vise.time.clock(), is_held) do",
        r#"physical = false
    for _, press in buttons:step(vise.time.clock(), observe) do
        forgetStatus()
        physical, used, confirm = true, newest_seq, nil"#,
    )?;
    edit(
        &mut s,
        "\trender(dt)\nend",
        "\tlocal drawn = newest_seq\n\trender(dt)\n\tremoteInput(drawn)\nend",
    )?;
    edit(
        &mut s,
        "-- STATUS TRACKER",
        include_str!("sunshine_refresh.luau"),
    )?;
    Some(s)
}
