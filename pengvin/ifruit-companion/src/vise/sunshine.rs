//! Real Garages VI renders Sunshine privately in Rust. Luau sees a picture
//! sequence and the six pad commands, but no hit rectangles or page names.
//! A tap selects the highlight. Never infer a purchase target from pixels.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    // 0.17.2-pengvin.1, with the same LF normalization as the staging code.
    path == "real_garages_phone.luau"
        && format!("{:x}", Sha256::digest(source.as_bytes()))
            == "564c724be855a35a4c769bfc9cb8737eee0a792cb573e6f88334fb383daa3f85"
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function close(reason: string)",
        r#"local bound, remote = pcall(function() return require("ifruit_phone").bind("sunshine", {tap_select = true}) end)
if not bound or type(remote) ~= "table" or not remote.step or not remote.close then remote = nil end
local allowed = { up = true, down = true, left = true, right = true, accept = true, back = true }
local physical, stickUntil, used = false, 0, nil
local function observe(button)
    local held = is_held(button)
    if held then physical = true end
    return held
end
local function selectHighlight() return "accept" end
local function remoteInput(drawn)
    if not remote then return end
    if open_app ~= "sunshine" or closing or lost_at or not rt.attached or rt.restoring
        or not frame or newest_seq <= 0 or physical or vise.time.clock() < stickUntil then
        remote.close()
        return
    end
    -- Only an actual redraw can expose a new focus or a confirmation.
    -- Drop queued repeats instead of letting another press answer a dialog.
    local key, _, held = remote.step(rt.id, drawn, newest_seq, false, allowed, selectHighlight)
    if not key or (held and held > 0) or used == newest_seq then return end
    used = newest_seq
    local button = if key == "accept" then "a" elseif key == "back" then "b" else key
    to_host({ t = "pad", b = button })
end

local function close(reason: string)
    if remote then remote.close() end
    used, stickUntil = nil, 0"#,
    )?;
    // Sunshine scrolls with the physical stick through a separate event.
    edit(
        &mut s,
        r#"to_host({ t = "event", name = msg.name, v = msg.v })"#,
        r#"if msg.name == "ssr.stick" then stickUntil = vise.time.clock() + 0.4 end
        to_host({ t = "event", name = msg.name, v = msg.v })"#,
    )?;
    // Observe the original reader once. A held button has priority even on
    // ticks where the app's own debounce/repeat logic emits no press.
    edit(
        &mut s,
        "for _, press in buttons:step(vise.time.clock(), is_held) do",
        r#"physical = false
    for _, press in buttons:step(vise.time.clock(), observe) do
        physical, used = true, newest_seq"#,
    )?;
    edit(
        &mut s,
        "\trender(dt)\nend",
        "\tlocal drawn = newest_seq\n\trender(dt)\n\tremoteInput(drawn)\nend",
    )?;
    Some(s)
}
