//! FruitBridge's own tile and microphone picker. Android's picture has no
//! hit targets here. Remote activation uses a second tap on the confirmed
//! row and the app's original handler. USB requires physical confirmation.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    path == "fruitbridge.luau"
        && format!("{:x}", Sha256::digest(source.as_bytes()))
            == "ce849821fa7dc9da8e27f5f691a61c20e8f49576b26b83d4c503fd98e9539494"
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function close(reason)",
        r#"local bound, remote, rows = pcall(function()
    local sdk = require("ifruit_phone")
    return sdk.bind("fruitbridge"), sdk.layout()
end)
if not bound then remote, rows = nil, nil end
local prompt, painted, paintedMics, firstMic, lastTick
local function revoke()
    prompt, painted, paintedMics = nil, nil, nil
    if remote then remote.close() end
end
local function close(reason)
    revoke()"#,
    )?;
    edit(
        &mut s,
        "local function drawMenu(s, w)",
        r#"local function page(s)
    if s.showing then return "provider" end
    return (if s.picking then "mic:" else "menu:") .. (s.picking or selected)
        .. (if prompt then ":confirm" else "")
end
local function localOnly(s)
    -- The USB device could be this companion. Changing a live virtual
    -- microphone can cycle it off and on in FruitBridge's original plugin.
    if s.picking then return provider == "virtual" or live.mic > 0 end
    return options[selected].provider ~= "virtual"
end
local function remoteInput(s, pressed, hotkey)
    if not remote then return end
    local now = vise.time.clock()
    local stalled = lastTick and now - lastTick > 0.45
    lastTick = now
    if stalled or s.large or s.leaving or hotkey or painted ~= page(s)
        or paintedMics ~= mics or (prompt and (now - prompt.at > 4 or prompt.localOnly ~= localOnly(s))) then
        revoke()
        return
    end
    for _, held in s.held do
        if held then revoke() return end
    end
    local action = remote.poll(s.target, painted)
    if not action then return end
    if prompt and prompt.challenge ~= action.challenge then revoke() return end
    if handset() ~= s.entity then revoke() return end
    local seen = current(s.entity)
    if seen ~= s.target and seen ~= s.previous then revoke() return end
    local kind, row = action.kind, nil
    if kind == "back" then
        if not prompt then
            if s.showing then menu(s)
            elseif s.picking then pressed.leave = true
            else close("companion back") return true end
        end
        revoke()
        return
    end
    if s.showing then return end
    if kind == "up" or kind == "down" then
        prompt = nil
        pressed[kind] = true
        return
    end
    if kind == "tap" and not action.held_ms then kind, row = rows.hit(action.x, action.y) end
    if kind ~= "accept" then return end
    local choice = row or s.picking or selected
    if s.picking then
        if not mics[choice] then return end
        s.picking = choice
    else
        if not options[choice] then return end
        selected = choice
        if options[choice].microphones then
            revoke()
            pressed.accept = true
            return
        end
    end
    if prompt and prompt.row == choice then
        -- A repeated Select, a held contact or a queued double-tap cannot
        -- confirm. The second tap must hit the row on the newly drawn page.
        if row and not prompt.localOnly and now - prompt.at >= 0.6 then
            revoke()
            pressed.accept = true
        end
        return
    end
    prompt = { row = choice, at = now, challenge = action.challenge, localOnly = localOnly(s) }
end

local function drawMenu(s, w)
    if rows then rows.begin(w, 1080) end"#,
    )?;
    let title = r#"Draw.text("FruitBridge", left, 112, {size=48, face="bold", color=ink, max_width=width})"#;
    edit(
        &mut s,
        title,
        &format!(
            r#"if prompt then
        local label = if s.picking then "Use microphone " .. prompt.row .. "?"
            elseif prompt.localOnly then "Connect USB Android?" else "Start Virtual Android?"
        local hint = if prompt.localOnly then "Press Enter in game. Back cancels." else "Tap the same row again. Back cancels."
        Draw.text(label, left, 98, {{size=32, face="bold", color=ink, max_width=width}})
        Draw.text(hint, left, 146, {{size=22, color=muted, max_width=width}})
    else
        {title}
    end"#
        ),
    )?;
    // Picker navigation normally recentres the list. Keep the row in its
    // original place between the first tap and the confirmation.
    edit(
        &mut s,
        "local first = math.max(1, math.min(s.picking - 3, #mics - 6))",
        r#"local first = if prompt and firstMic then firstMic else math.max(1, math.min(s.picking - 3, #mics - 6))
        firstMic = first"#,
    )?;
    for (indent, height) in [("            ", 82), ("        ", 98)] {
        let draw = format!("{indent}Draw.round_rect(left, y, width, {height}, 16,");
        edit(
            &mut s,
            &draw,
            &format!(
                "{indent}if rows then rows.add(left, y, width, {height}, \"accept\", i) end\n{draw}"
            ),
        )?;
    }
    edit(
        &mut s,
        "if not vise.native.available() or not vise.gameui.available() then return end",
        "if not vise.native.available() or not vise.gameui.available() then revoke() return end",
    )?;
    // A hotkey can come from the plugin or the script's keyboard fallback.
    edit(
        &mut s,
        "local function hit(name)",
        "local hotkey = pushed and next(pushed)\n    local function hit(name)",
    )?;
    edit(
        &mut s,
        "return vise.input.just_pressed(keys[name])",
        "local down = vise.input.just_pressed(keys[name])\n        if down then hotkey = true end\n        return down",
    )?;
    // While the provider is on screen all of its physical commands take
    // precedence. The sole remote command is Back to the FruitBridge menu.
    edit(
        &mut s,
        "        end\n    elseif s.attached and s.picking then",
        r#"        else remoteInput(s, pressed, hotkey) end
    elseif s.attached and remoteInput(s, pressed, hotkey) then return
    elseif s.attached and s.picking then"#,
    )?;
    edit(
        &mut s,
        "    s.frames += 1",
        "    if remote then painted, paintedMics = page(s), mics end\n    s.frames += 1",
    )?;
    edit(
        &mut s,
        "vise.on_unload(function(reason)",
        "vise.on_unload(function(reason)\n    revoke()",
    )?;
    Some(s)
}
