//! FruitBridge's own tile and microphone picker. Android's picture has no
//! hit targets here. Remote activation uses a second tap on the confirmed
//! row and the app's original handler. Physical Android requires confirmation in game.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "fruitbridge.luau" {
        return None;
    }
    let wireless = match format!("{:x}", Sha256::digest(source.as_bytes())).as_str() {
        // 0.2.2 and 0.3.2 have different provider input loops.
        "ce849821fa7dc9da8e27f5f691a61c20e8f49576b26b83d4c503fd98e9539494" => false,
        "32d7bf5ca569f09fd49df4fbca169840b27601f4254a388b66318b303b2a0dcd" => true,
        _ => return None,
    };
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function close(reason)",
        r#"local sdkReady, remote, rows = pcall(function()
    local sdk = require("ifruit_phone")
    return sdk.bind("fruitbridge", {poll_receipts=true}), sdk.layout()
end)
if not sdkReady then remote, rows = nil, nil end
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
    -- The physical device could be this companion. Changing a live virtual
    -- microphone can cycle it off and on in FruitBridge's original plugin.
    if s.picking then return provider == "virtual" or live.mic > 0 end
    return options[selected].provider ~= "virtual"
end
local function ownsHandset(s)
    if handset() ~= s.entity then return false end
    local seen = current(s.entity)
    return seen == s.target or seen == s.previous
end
-- Only launcher and picker input belongs to this page. Never echo a
-- button typed into the provider or its large window.
local function localInput(s)
    if not remote or not remote.physical or not s.attached or s.showing or s.large or s.leaving
        or not painted or paintedMics ~= mics or painted ~= page(s)
        or not lastTick or vise.time.clock() - lastTick > 0.45
        or not ownsHandset(s) then return nil end
    return remote.physical(s.target, painted, page(s))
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
        if held then
            local play = localInput(s)
            if not play then revoke() return end
            prompt = nil
            return false, play
        end
    end
    local action, confirm = remote.poll(s.target, painted)
    if not action then return end
    if prompt and prompt.challenge ~= action.challenge then revoke() return end
    if not ownsHandset(s) then revoke() return end
    -- Confirm once at the point the launcher accepts a change. The
    -- provider and microphone plugin remain responsible for their own work.
    local function accepted()
        if confirm then confirm() end
    end
    local kind, row = action.kind, nil
    if kind == "back" then
        accepted()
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
        local at = s.picking or selected
        local last = if s.picking then #mics else #options
        if prompt or (kind == "up" and at > 1) or (kind == "down" and at < last) then accepted() end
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
            accepted()
            revoke()
            pressed.accept = true
            return
        end
    end
    if prompt and prompt.row == choice then
        -- A repeated Select, a held contact or a queued double-tap cannot
        -- confirm. The second tap must hit the row on the newly drawn page.
        if row and not prompt.localOnly and now - prompt.at >= 0.6 then
            accepted()
            revoke()
            pressed.accept = true
        end
        return
    end
    prompt = { row = choice, at = now, challenge = action.challenge, localOnly = localOnly(s) }
    accepted()
end

local function drawMenu(s, w)
    if rows then rows.begin(w, 1080) end"#,
    )?;
    let physical = if wireless {
        "Connect physical Android?"
    } else {
        "Connect USB Android?"
    };
    let title = r#"Draw.text("FruitBridge", left, 112, {size=48, face="bold", color=ink, max_width=width})"#;
    edit(
        &mut s,
        title,
        &format!(
            r#"if prompt then
        local label = if s.picking then "Use microphone " .. prompt.row .. "?"
            elseif prompt.localOnly then "{physical}" else "Start Virtual Android?"
        local hint = if prompt.localOnly then "Press Enter in game. Back cancels." else "Tap the same row again. Back cancels."
        Draw.text(label, left, 98, {{size=32, face="bold", color=ink, max_width=width}})
        Draw.text(hint, left, 146, {{size=22, color=muted, max_width=width}})
    else
        {title}
    end"#
        ),
    )?;
    if wireless {
        // Script-handled controller chords bypass both the plugin key
        // queue and hit(). A call takes priority over a pending launch.
        edit(
            &mut s,
            "local pad = shoulder.read(dt)",
            "local pad = shoulder.read(dt)\n        if pad then hotkey = true end",
        )?;
        // The pairing screen has its own physical input loop. Retire the
        // provider's page and its queued Back before entering that loop.
        edit(
            &mut s,
            "        s.pairing = newPairing()",
            "        revoke()\n        s.pairing = newPairing()",
        )?;
    }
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
    edit(
        &mut s,
        "    if back and not s.large and not s.leaving then close(); return end",
        r#"    if back and not s.large and not s.leaving then
        local play = localInput(s)
        if play then play("back") end
        close()
        return
    end"#,
    )?;
    // Keep the original if/elseif priority. Compare the actual row and
    // mode after the launcher handles a key, including its end stops.
    let dispatch = if wireless {
        "    if s.attached and s.pairing then"
    } else {
        "    if s.attached and s.showing then"
    };
    edit(
        &mut s,
        dispatch,
        &format!(
            r#"    local play, at, picking
    if s.attached and not s.showing then
        local closed
        closed, play = remoteInput(s, pressed, hotkey)
        if closed then return end
        at, picking = s.picking or selected, s.picking
    end
{dispatch}"#
        ),
    )?;
    edit(
        &mut s,
        "    s.elapsed += dt",
        r#"    if play then
        if picking and not s.picking then play(if pressed.accept then "select" else "back")
        elseif s.showing or (not picking and s.picking) then play("select")
        elseif at ~= (s.picking or selected) then play("move") end
    end
    s.elapsed += dt"#,
    )?;
    // While the provider is on screen all of its physical commands take
    // precedence. The sole remote command is Back to the FruitBridge menu.
    edit(
        &mut s,
        "        end\n    elseif s.attached and s.picking then",
        r#"        else remoteInput(s, pressed, hotkey) end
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
