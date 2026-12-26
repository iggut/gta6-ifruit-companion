//! Trailer Hoes also uses its phone menu for world interactions. Collect
//! controls only in the handset render pass and consume them in app_input.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    path == "vise_trailer.luau"
        && format!("{:x}", Sha256::digest(source.as_bytes()))
            == "f265c045a264de9f976f6b31b1418d4175bc3a59544620f2f879f93d210cd195"
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    // Keep helpers inside a block. This script already uses nearly all of
    // Luau's top-level registers. Each show() creates a new immutable page.
    edit(
        &mut s,
        "local function app_input()",
        r#"do
    local ok, handset = pcall(function() return require("ifruit_phone").bind(APP_NAME, {swipe_rows=true}) end)
    if not ok or not handset or not handset.step then handset = nil end
    local allowed = { up = true, down = true, accept = true, back = true, scroll = true }
    local layout, serial = nil, 0
    function phone.cancel()
        if handset then handset.close() end
        layout = nil
    end
    local function active()
        return handset and app.open and app.mode == "phone" and not app.trader and not paying
            and app.page and clock >= app.splash_until and phone.on and phone.rt >= 0
            and Draw.state.backend == "game"
    end
    function phone.beginLayout()
        if active() then
            return { page = app.page, entity = phone.on, target = phone.rt, width = Draw.width(), boxes = {} }
        end
    end
    function phone.finishLayout(nextLayout)
        if not nextLayout or not active() or nextLayout.page ~= app.page then
            if layout then phone.cancel() end
            return
        end
        if not layout or layout.page ~= app.page or layout.scroll ~= app.scroll or layout.selected ~= app.sel
            or layout.entity ~= phone.on or layout.target ~= phone.rt
            or layout.visible ~= nextLayout.visible or layout.width ~= nextLayout.width then
            serial += 1
        end
        nextLayout.scroll, nextLayout.selected = app.scroll, app.sel
        layout = nextLayout
    end
    local function hit(x, y)
        x, y = x * layout.width, y * 1080
        for _, b in ipairs(layout.boxes) do
            if x >= b.x and x < b.x + b.w and y >= b.y and y < b.y + b.h then
                return b.kind, b.index
            end
        end
    end
    function phone.read()
        if not layout then return nil end
        if not active() or layout.page ~= app.page or layout.scroll ~= app.scroll
            or layout.selected ~= app.sel or layout.target ~= phone.rt or layout.entity ~= phone.on
            or not phone_api() or phone_entity() ~= phone.on then
            phone.cancel()
            return nil
        end
        local found, target = call("HUD::_GET_ENTITY_RENDER_TARGET_ID", "h,i32->i32", phone.on, 0)
        if not found or (target ~= phone.rt and (phone.verified or phone.was < 0 or target ~= phone.was)) then
            phone.cancel()
            return nil
        end
        if target == phone.rt then phone.verified = true end
        local blocked = false
        for i, held in ipairs(list_signals()) do
            if held or game_menu.held[i] then blocked = true break end
        end
        local kind, index = handset.step(phone.rt, serial, serial, blocked, allowed, hit)
        if kind == "scroll" then
            app.sel = math.clamp(app.sel + index, 1, math.max(1, #app.page.rows))
            if app.sel ~= layout.selected then handset.scrolled() end
            return nil
        end
        -- A selection may start a booking without immediately changing the page.
        if kind == "accept" or kind == "back" then phone.cancel() end
        if index then app.sel = index end
        return kind
    end
end

local function app_input()"#,
    )?;
    // Preserve the original short-circuit order for all physical sources.
    let start = "    if pad(\"DPAD_UP\") or key(0x26) or s < 0 or gm[1] then";
    edit(
        &mut s,
        start,
        r#"    local button = if pad("DPAD_UP") or key(0x26) or s < 0 or gm[1] then "up"
        elseif pad("DPAD_DOWN") or key(0x28) or s > 0 or gm[2] then "down"
        elseif pad("A") or key(0x0D) or gm[3] then "accept"
        elseif pad("B") or key(0x08) or key(0x1B) or gm[4] then "back" else nil
    if button then phone.cancel() else button = phone.read() end
    if button == "up" then"#,
    )?;
    for (source, kind) in [
        (r#"pad("DPAD_DOWN") or key(0x28) or s > 0 or gm[2]"#, "down"),
        (r#"pad("A") or key(0x0D) or gm[3]"#, "accept"),
        (r#"pad("B") or key(0x08) or key(0x1B) or gm[4]"#, "back"),
    ] {
        edit(
            &mut s,
            &format!("    elseif {source} then\n"),
            &format!("    elseif button == \"{kind}\" then\n"),
        )?;
    }
    edit(
        &mut s,
        "local function draw_page(X: number, Y: number, W: number, H: number)",
        "local function draw_page(X: number, Y: number, W: number, H: number, layout: any?)",
    )?;
    edit(
        &mut s,
        "app.scroll = Core.scroll_for(app.sel, app.scroll, fit, #p.rows)",
        "app.scroll = Core.scroll_for(app.sel, app.scroll, fit, #p.rows)\n    if layout then layout.visible = fit end",
    )?;
    for (draw, hit) in [
        (
            r#"Draw.shape("chevron_left", X + 22 * s, top + 2 * s, 32 * s, 32 * s, C.white)"#,
            r#"x = X + 22 * s, y = top + 2 * s, w = 32 * s, h = 32 * s, kind = "back""#,
        ),
        (
            "Draw.round_rect(cx, y, cw, row_h, 16 * s, C.row)",
            r#"x = cx, y = y, w = cw, h = row_h, kind = "accept", index = i"#,
        ),
        (
            r#"Draw.shape("tri_down", X + W / 2 - 14 * s, bottom - 6 * s, 28 * s, 28 * s, C.muted)"#,
            r#"x = X + W / 2 - 14 * s, y = bottom - 6 * s, w = 28 * s, h = 28 * s, kind = "down""#,
        ),
    ] {
        edit(
            &mut s,
            draw,
            &format!("{draw}\n        if layout then table.insert(layout.boxes, {{ {hit} }}) end"),
        )?;
    }
    edit(
        &mut s,
        "local function draw_step(dt: number)",
        "local function draw_step(dt: number)\n    local layout = nil",
    )?;
    edit(
        &mut s,
        "if backend ~= nil and not want_app and not want_markers and not want_toast then",
        "if not want_app then phone.finishLayout(nil) end\n    if backend ~= nil and not want_app and not want_markers and not want_toast then",
    )?;
    edit(
        &mut s,
        r#"call("HUD::SET_TEXT_RENDER_ID", "i32->", phone.rt)
            local ok, err = pcall(draw_page, 0, 0, Draw.width(), 1080)"#,
        r#"local targeted = call("HUD::SET_TEXT_RENDER_ID", "i32->", phone.rt)
            if targeted then layout = phone.beginLayout() end
            local ok, err = pcall(draw_page, 0, 0, Draw.width(), 1080, layout)
            if not ok then layout = nil end"#,
    )?;
    edit(
        &mut s,
        "    Draw.end_frame()\n    if tracing then",
        "    Draw.end_frame()\n    phone.finishLayout(layout)\n    if tracing then",
    )?;
    for (anchor, indent) in [
        ("local function phone_detach()", "    "),
        ("local function close_app()", "    "),
        ("if not vise.native.available() then", "        "),
        ("vise.on_unload(function(reason: string)", "    "),
    ] {
        edit(&mut s, anchor, &format!("{anchor}\n{indent}phone.cancel()"))?;
    }
    edit(
        &mut s,
        "local function phone_detach()",
        "local function phone_detach()\n    phone.verified = false",
    )?;
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_builds_and_other_providers() {
        let sample = "local function app_input()\nend";
        assert!(!supported("vise_trailer.luau", sample));
        assert!(adapt("vise_trailer.luau", sample).is_none());
        assert!(adapt("lib/vise_trailer_core.luau", sample).is_none());
    }
}
