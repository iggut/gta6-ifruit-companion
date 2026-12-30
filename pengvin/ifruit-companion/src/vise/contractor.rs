//! Adapt only the staged Contractor modules. In particular, other scripts
//! keep the original VISE list helper and never receive handset actions.
use super::edit;

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    let mut s = source.to_owned();
    match path {
        "contractor.luau" => {
            // A file pick must still open the separate confirmation page.
            if !s.contains("app.offer = o\n\t\t\t\tshow_page(\"confirm\", 1)") {
                return None;
            }
            sms(&mut s)?;
            // VISE copies each staged file separately. An incomplete copy
            // must leave the stock list usable and never claim the phone.
            edit(
                &mut s,
                r#"local ok, lib = pcall(require, "list_menu_helpers")"#,
                r#"local ok, lib = pcall(require, "ifruit_contractor_list")
	if not ok or type(lib) ~= "table" or lib.ifruit_list_v1 ~= true then
		ok, lib = pcall(require, "list_menu_helpers")
	end"#,
            )?;
            edit(
                &mut s,
                "local real_end = SCREEN.stop",
                r#"local real_end = SCREEN.stop
local phone_input = false
if ListMenu.ifruit_v1 and SCREEN.phone_bind then
	local ok, bound = pcall(SCREEN.phone_bind, ListMenu)
	phone_input = ok and bound == true
end
local function phone_close()
	if phone_input then pcall(SCREEN.phone_close) end
end"#,
            )?;
            for anchor in [
                "local function app_close()",
                "local function show_page(page, sel)",
                "vise.on_unload(function(reason)",
            ] {
                edit(&mut s, anchor, &format!("{anchor}\n\tphone_close()"))?;
            }
            for anchor in ["if not CONFIG.enabled then", "if player == nil then"] {
                edit(&mut s, anchor, &format!("{anchor}\n\t\tphone_close()"))?;
            }
            edit(
                &mut s,
                "local ok, event, row = pcall(ListMenu.update)",
                r#"local action = nil
	if phone_input then
		local read, value = pcall(SCREEN.phone_action, ListMenu, app, drug_open)
		if read then action = value else phone_close() end
	end
	local cancel_capture = action and action.capture
	local confirm_cancel = cancel_capture and action.confirm
	if cancel_capture then action = nil end
	local ok, event, row = pcall(ListMenu.update, action, phone_input and SCREEN.phone_navigation or nil)"#,
            )?;
        }
        "lib/contractor_screen.luau" => screen(&mut s)?,
        "lib/contractor_carlist.luau" => driving(&mut s)?,
        "lib/ifruit_contractor_list.luau" => game_list(&mut s)?,
        _ => return None,
    }
    Some(s)
}

// Use a private copy so contractor_cover and other scripts retain the
// unmodified helper. The binding's table is a local token, never a key code.
pub(super) fn capture(main: &mut String, mut keys: String) -> Option<String> {
    edit(
        &mut keys,
        "function M.step(dt)",
        r#"function M.phone_capture()
    if cap and #cap.got == 0 then return cap end
end
function M.step(dt, cancel_capture, confirm_cancel)"#,
    )?;
    edit(
        &mut keys,
        "if not cap.armed then",
        r#"if cap == cancel_capture and #cap.got == 0 and #now == 0 and not clear then
        note, cap = { "NOTHING CHANGED.", false, s.row }, nil
        if confirm_cancel then confirm_cancel() end
        return "set"
    end
    if not cap.armed then"#,
    )?;
    // The scanner normally arms silently, leaving LET GO on the display.
    // Its true return value asks the app to repaint the prompt once.
    edit(
        &mut keys,
        "cap.armed, cap.t = true, 0",
        "cap.armed, cap.t = true, 0\n            return true",
    )?;
    let mut adapted = main.clone();
    edit(
        &mut adapted,
        r#"local KEYS = require("contractor_keys")"#,
        r#"local loadedKeys, KEYS = pcall(require, "ifruit_contractor_keys")
if not loadedKeys or type(KEYS) ~= "table" or type(KEYS.phone_capture) ~= "function" then
    KEYS = require("contractor_keys")
end"#,
    )?;
    edit(
        &mut adapted,
        r#"local ks = KEYS.step(type(dt) == "number" and dt or 1 / 30)"#,
        r#"local ks = KEYS.step(type(dt) == "number" and dt or 1 / 30, cancel_capture, confirm_cancel)
    if cancel_capture and ks == "set" then event, row = nil, nil end"#,
    )?;
    *main = adapted;
    Some(keys)
}

// Contractor's sms() uses either a card or the shared help-tip queue.
// Only forward messages that the game's notice API actually accepted.
fn sms(s: &mut String) -> Option<()> {
    edit(
        s,
        "local function sms(body, secs)",
        r#"local function phone_sms(body, seconds)
	if type(vise.events) == "table" and type(vise.events.emit) == "function" then
		local payload = {id="contractor", name=CONFIG.app_name, body=body}
		if type(seconds) == "number" and seconds > 0 and seconds <= 60 then
			payload.duration_ms = math.floor(seconds * 1000)
		end
		pcall(vise.events.emit, "ifruit:notice_v1", payload)
		pcall(vise.events.emit, "ifruit:sound_v1", {cue="message"})
	end
end
local function sms(body, secs)"#,
    )?;
    // Tag the queued item itself, so an evicted tip never reaches standby.
    edit(
        s,
        r#"tell(CONFIG.app_name .. ": " .. body, secs)"#,
        r#"tell(CONFIG.app_name .. ": " .. body, secs)
		tips[#tips].phone_sms = body"#,
    )?;
    edit(
        s,
        r#"log("text: " .. body)"#,
        r#"log("text: " .. body)
		phone_sms(body, secs or 10)"#,
    )?;
    edit(
        s,
        "if tip_id == nil and not tip_told then",
        r#"if tip_id ~= nil and t.phone_sms then phone_sms(t.phone_sms, t[2]) end
	if tip_id == nil and not tip_told then"#,
    )
}

fn screen(s: &mut String) -> Option<()> {
    // Use the drawing loops' actual row indices and positions. This includes
    // the scrolled file window and excludes unmade chapters on the ladder.
    if !s.contains("local W, H = 690, 1206 ") {
        return None;
    }
    edit(
        s,
        "local bands, gen = {}, 0",
        r#"local bands, gen = {}, 0
local handset, controls = nil, nil
function M.phone_bind(menu)
	if not menu or type(menu.is_enabled) ~= "function" then return false end
	local h = require("ifruit_phone").bind("contractor", {settle_home_back = true, swipe_rows = true, poll_receipts = true})
	if type(h) ~= "table" or type(h.poll) ~= "function" or type(h.close) ~= "function" then return false end
	handset, controls = h, menu
	return true
end
local hits, composed, shown, painted, serial = {}, nil, nil, -1, 0
local painting = nil
local polling, verified = false, false
function M.phone_close()
	painting = nil
	if painted ~= gen then shown = nil end
	if polling then
		polling = false
		pcall(handset.close)
	end
end
local function hit(row, top, height, width, enabled)
	hits[row] = { top, top + height, 6 + (width or 218), enabled ~= false }
end
-- Several rows share one action name. Their file or group is part of the
-- action, even when the same table is reused and the row number is unchanged.
local function destination(i)
	if app.page == "cat" then return app.files[i] end
	if app.page == "work" and M.GROUPS[i] then return M.GROUPS[i].key end
end
local function capture()
	if app.page == "controls" and KEYS.phone_capture then return KEYS.phone_capture() end
end
local function same_rows(layout)
	if not layout or layout.owner ~= app or layout.acts ~= app.acts or layout.page ~= app.page
		or layout.capture ~= capture()
		or layout.cat ~= app.cat or layout.offer ~= app.offer or layout.job ~= job
		or #layout.rows ~= #app.acts then return false end
	for i, row in layout.rows do
		if row[1] ~= app.acts[i] or row[2] ~= destination(i)
			or row[3] ~= controls.is_enabled(i) then return false end
	end
	return true
end
local function same_boxes(previous)
	for i, box in hits do
		local old = previous[i]
		if not old or old[1] ~= box[1] or old[2] ~= box[2] or old[3] ~= box[3]
			or old[4] ~= box[4] then return false end
	end
	for i in previous do if not hits[i] then return false end end
	return true
end
local function remember()
	if not controls or not app or not app.acts then return nil end
	local car = controls.in_car()
	if not same_rows(composed) or composed.car ~= car or not same_boxes(composed.hits) then
		shown = nil
		serial += 1
		M.phone_close()
	end
	local rows = {}
	for i, action in app.acts do
		rows[i] = {action, destination(i), controls.is_enabled(i)}
	end
	return {owner=app, page=app.page, cat=app.cat, acts=app.acts, rows=rows, hits=hits, capture=capture(),
		sel=app.sel, car=car, offer=app.offer, job=job, note=app.note, flash=app.flash}
end"#,
    )?;
    for (anchor, hit) in [
        ("local yy = y + (i - 1) * 16", "hit(i, yy - 4, 15)"),
        ("local y = 115 + (r - 1) * 21", "hit(r, y - 5, 17)"),
        (
            "local c = g == nil and GRN or (open and INK or DIM)",
            "hit(r, y - 3, 12, nil, open)",
        ),
        (
            "local y = 113 + k * 13\n\t\tk += 1",
            "hit(r, y - 3, 13, 214, type(i) ~= \"number\" or is_open(i))",
        ),
        (
            "local i, y = files[r], 113 + k * 13",
            "hit(r, y - 3, 13, nil, type(i) ~= \"number\" or is_open(i))",
        ),
        ("local y = 112 + (r - 1) * 13", "hit(r, y - 3, 13)"),
        (
            "local it, y = MORE.ITEMS[r], 116 + (r - 1) * gap",
            "hit(r, y - 5, math.min(17, gap))",
        ),
    ] {
        edit(s, anchor, &format!("{anchor}\n\t\t{hit}"))?;
    }
    edit(
        s,
        "local function compose()\n\tbuilding = {}",
        "local function compose()\n\thits = {}\n\tpainting = nil\n\tpainted = -1\n\tbuilding = {}",
    )?;
    edit(
        s,
        "gen += 1",
        r#"gen += 1
	local ok, next_layout = pcall(remember)
	composed = ok and next_layout or nil
	if not composed then shown = nil M.phone_close() end"#,
    )?;
    edit(
        s,
        "local function real_end()",
        "local function real_end()\n\tM.phone_close()\n\tshown, verified = nil, false",
    )?;
    edit(
        s,
        "if rt.ent ~= phone.ent then",
        "if rt.ent ~= phone.ent then\n\t\tM.phone_close()\n\t\tshown, verified = nil, false",
    )?;
    // Preserve the mod's periodic recovery without publishing cleared rows.
    // An idle repair may yield to a new generation between complete strips.
    edit(
        s,
        "local function draw_boxes()",
        concat!(
            include_str!("contractor_repaint.luau"),
            "\nlocal function draw_boxes()"
        ),
    )?;
    edit(
        s,
        "if rt.at > #rt.boxes and (gen ~= rt.gen or tick >= rt.all_at) then",
        r#"if rt.strips and gen ~= rt.gen then
        rt.at, rt.stay, rt.strips = #rt.boxes + 1, 0, nil
    end
    if rt.at > #rt.boxes and (gen ~= rt.gen or tick >= rt.all_at) then
        local repair = rt.gen == gen and painted == gen and shown ~= nil"#,
    )?;
    let boxes = "rt.boxes, rt.at, rt.stay = PICTURE.boxes(new, GLYPH, BG, true), 1, 0";
    edit(
        s,
        boxes,
        &format!(
            "{boxes}\n        rt.strips = nil\n        if repair then rt.boxes, rt.strips = repair_strips(rt.boxes) end"
        ),
    )?;
    let end = "math.min(#rt.boxes, rt.at + M.BOXES * 7 - 1)";
    edit(
        s,
        end,
        &format!("(rt.strips and rt.strips[rt.at]) or {end}"),
    )?;
    // The painter can still be finishing an earlier generation. Back can
    // belong to the incoming page after its own first successful draw.
    // Keep its hit map private until the last batch has landed.
    edit(
        s,
        "ok, why = draw_boxes()\n\tend",
        r#"ok, why = draw_boxes()
	end
	if ok and composed and building == nil then
		if p ~= nil or (rt.gen == gen and rt.at > #rt.boxes) then
			composed.target, composed.entity = rt.id, rt.ent
			shown, painted, painting = composed, gen, nil
		elseif not shown and rt.gen == gen and not Kit.state.skipped and (rt.stay > 0 or rt.at > 1) then
			composed.target, composed.entity = rt.id, rt.ent
			painting = composed
		end
	end"#,
    )?;
    edit(
        s,
        "M.stop = real_end",
        r#"M.stop = real_end
-- The host tracks the actual attachment. PengVIn's HUD getter can still
-- report the stock surface saved before rt_put, but never trust it again
-- once the getter has reported this app's own surface.
local function owns_surface()
	local ok, surface = pcall(N, "HUD::_GET_ENTITY_RENDER_TARGET_ID", "h,i32->i32", phone.ent, 0)
	if not ok then return false end
	if surface == rt.id then verified = true return true end
	return not verified and rt.was >= 0 and surface == rt.was
end
-- Use the validated layout. "home" also opens Files from a debrief,
-- and "go:more" on the home page opens a submenu rather than leaving it.
local function back_row(row)
	if not row or row ~= #shown.rows then return false end
	local page, action = shown.page, shown.rows[row][1]
	return (action == "back" and page == "confirm")
		or (action == "home" and (page == "work" or page == "cat" or page == "more"))
		or (action == "go:more" and (page == "controls" or page == "guide" or page == "about"))
end
function M.phone_navigation(kind, row)
	if polling and shown and not shown.capture and handset.navigation and owns_surface() then
		handset.navigation(if kind == "select" and back_row(row) then "back" else kind)
	end
end
function M.phone_action(menu, active, blocked)
	local layout = shown or painting
	if active == nil or active ~= app or blocked or building ~= nil or not menu.is_open()
		or menu ~= controls or menu.changing == nil or menu.changing() or not same_rows(layout)
		or (KEYS.busy() and (not layout.capture or layout ~= shown or painted ~= gen))
		or not phone.out or rt.id < 0 or rt.ent == nil or rt.ent ~= phone.ent
		or layout.target ~= rt.id or layout.entity ~= rt.ent or layout.car ~= menu.in_car() then
		M.phone_close()
		return
	end
	local token = app.page .. ":" .. (app.cat or "") .. ":" .. serial .. ":" .. tostring(layout.sel)
		.. (menu.in_car() and ":car" or ":foot")
	if not shown then
		if layout ~= composed or rt.gen ~= gen or not owns_surface() then
			M.phone_close()
			return
		end
		-- Polling the finished layout changes the SDK revision, retiring
		-- any Back still in flight. Never queue a press for a later page.
		polling = true
		local action, confirm = handset.poll(rt.id, "painting:" .. gen .. ":" .. token, true)
		if action and action.kind == "back" then return {kind = "back", confirm = confirm} end
		return
	end
	polling = true
	local binding = shown.capture ~= nil
	local a, confirm = handset.poll(rt.id, token, binding, binding)
	if a == nil then
		-- The default renderer stops after the last group of opaque
		-- rectangles. Repeat only the final rectangle on its own surface
		-- so a new watcher sees the complete page without clearing it.
		if rt.gen == gen and rt.at > #rt.boxes and handset.needs_paint and handset.needs_paint() then
			if #rt.boxes >= 7 then
				rt.at, rt.stay = #rt.boxes - 6, M.STAY - 1
			else
				-- An unchanged composition can produce an empty group.
				rt.painted[1], rt.gen = "", -1
			end
		end
		return
	end
	-- A completed draw can outlive its attachment. Check again on
	-- delivery, even for Back, and retire the entire old inbox.
	if not owns_surface() then
		M.phone_close()
		return
	end
	if binding then
		if a.kind == "back" and shown.sel == active.sel then return {capture=shown.capture, confirm = confirm} end
		return
	end
	if a.kind == "tap" then
		if composed.sel ~= active.sel or menu.highlighted() ~= active.sel then return end
		if painted ~= gen then
			-- Only positional taps on a stable list can outlive its old
			-- highlight. Confirmations and focus-based Select wait for paint.
			if app.page ~= "home" and app.page ~= "work" and app.page ~= "cat" then return end
			if shown.sel == active.sel or shown.note ~= active.note or shown.flash ~= active.flash then return end
		end
		local x, y = a.x * 230, a.y * 402
		for row, box in shown.hits do
			if x >= 6 and x < box[3] and y >= box[1] and y < box[2] and y < 366 and shown.rows[row] ~= nil then
				local enabled = shown.rows[row][3]
				if (painted ~= gen and not enabled) or (enabled and not box[4]) then return end
				local receipt = confirm
				if confirm and back_row(row) then receipt = function() confirm("back") end end
				return {kind = "accept", row = row, confirm = receipt}
			end
		end
	elseif a.kind == "up" or a.kind == "left" or a.kind == "tab_left" then
		return {kind = "up", confirm = confirm}
	elseif a.kind == "down" or a.kind == "right" or a.kind == "tab_right" then
		return {kind = "down", confirm = confirm}
	elseif a.kind == "back" then
		return {kind = a.kind, confirm = confirm}
	elseif (a.kind == "accept" or a.kind == "scroll") and painted == gen
		and shown.sel == active.sel and menu.highlighted() == active.sel then
		return {kind = a.kind, rows = a.rows, scrolled = handset.scrolled, confirm = confirm}
	end
end"#,
    )?;
    Some(())
}

fn driving(s: &mut String) -> Option<()> {
    edit(
        s,
        "function L.update()",
        "function L.is_enabled(row)\n\t\treturn enabled[row] == true\n\tend\n\tfunction L.update(action, navigation)",
    )?;
    edit(
        s,
        r#"if hit("up", true) then"#,
        r#"local before = highlight
		local remote = nil
		if action and not (down("up") or down("down") or down("yes") or down("no")) then
			remote = action.kind
			if remote == "scroll" then
				local previous = highlight
				highlight = math.clamp(highlight + action.rows, 0, count - 1)
				if highlight ~= previous then action.scrolled() end
			elseif remote == "accept" and action.row then
				if enabled[action.row] == nil then return nil, nil end
				highlight = action.row - 1
			end
		end
		if hit("up", true) or remote == "up" then"#,
    )?;
    edit(
        s,
        r#"elseif hit("down", true) then"#,
        r#"elseif hit("down", true) or remote == "down" then"#,
    )?;
    edit(
        s,
        "if hit(\"yes\") then\n\t\t\tif enabled[row] == false then",
        r#"if (remote == "up" or remote == "down") and before ~= highlight and action.confirm then
			action.confirm()
		end
		if hit("yes") or remote == "accept" then
			if enabled[row] == false then"#,
    )?;
    edit(
        s,
        r#"elseif hit("no") then"#,
        r#"elseif hit("no") or remote == "back" then"#,
    )?;
    // The car list can also close in response to a real button. Only
    // acknowledge the remote branch, after the enabled check and close.
    for (event, kind, sound) in [("picked", "accept", "select"), ("back", "back", "back")] {
        let result = format!(r#"return "{event}", row"#);
        edit(
            s,
            &result,
            &format!(
                r#"if remote == "{kind}" and action.confirm then action.confirm()
			elseif not remote and navigation then pcall(navigation, "{sound}", row) end
			{result}"#
            ),
        )?;
    }
    edit(
        s,
        "\t\treturn nil, nil\n\tend\n\treturn L",
        "\t\tif navigation and not remote and before ~= highlight then pcall(navigation, \"move\") end\n\t\treturn nil, nil\n\tend\n\treturn L",
    )?;
    edit(
        s,
        "function W.update()",
        "W.ifruit_v1 = game_list.ifruit_list_v1 == true\n\tfunction W.is_enabled(row)\n\t\treturn now.is_enabled(row)\n\tend\n\tfunction W.changing()\n\t\treturn now ~= want\n\tend\n\tfunction W.update(action, navigation)",
    )?;
    edit(
        s,
        "local event, row = game_list.update()",
        "local event, row = game_list.update(now == game_list and action or nil, now == game_list and navigation or nil)",
    )?;
    edit(
        s,
        "event, row = car.update()",
        "event, row = car.update(action, navigation)",
    )?;
    Some(())
}

fn game_list(s: &mut String) -> Option<()> {
    if !s.contains("if pressed[ACCEPT] then\n        if enabled[row] == false then") {
        return None;
    }
    edit(
        s,
        "function ListMenu.update(): (string?, number?)",
        "ListMenu.ifruit_list_v1 = true\nfunction ListMenu.update(action: {kind: string, row: number?, rows: number?, scrolled: (() -> ())?, confirm: (() -> ())?}?, navigation: ((string, number?) -> ())?): (string?, number?)",
    )?;
    edit(
        s,
        "local pressed = presses()",
        r#"local pressed = presses()
    local before = highlight
    local remote = action ~= nil and not (was_down[UP] or was_down[DOWN] or was_down[ACCEPT] or was_down[CANCEL])
    if remote and action then
        pressed[UP], pressed[DOWN] = action.kind == "up", action.kind == "down"
        pressed[ACCEPT], pressed[CANCEL] = action.kind == "accept", action.kind == "back"
        local target = action.row
        if action.kind == "scroll" and action.rows then
            local previous = highlight
            highlight = math.clamp(highlight + action.rows, 0, row_count - 1)
            if highlight ~= previous and action.scrolled then action.scrolled() end
        elseif pressed[ACCEPT] and target then
            if enabled[target] == nil then return nil, nil end
            highlight = target - 1
        end
    end"#,
    )?;
    // Physical up/down moves the game's own highlight. A handset press
    // needs to sync it directly through the helper's existing setter.
    edit(
        s,
        "if is_open and sync_in > 0 then",
        r#"local moved = (pressed[UP] or pressed[DOWN]) and before ~= highlight
    if remote and action and action.confirm then
        if moved or event == "picked" or event == "back" then action.confirm() end
    elseif not remote and navigation then
        if event == "picked" then pcall(navigation, "select", row)
        elseif event == "back" then pcall(navigation, "back", row)
        elseif moved and not event then pcall(navigation, "move", row) end
    end
    if remote and is_open then sync_in = 1 end
    if is_open and sync_in > 0 then"#,
    )?;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::adapt;

    #[test]
    fn private_list_requires_an_unambiguous_update_with_the_enabled_check() {
        let path = "lib/ifruit_contractor_list.luau";
        let input = concat!(
            "function ListMenu.update(): (string?, number?)\n",
            "    local pressed = presses()\n",
            "    if pressed[ACCEPT] then\n        if enabled[row] == false then\n",
            "    if is_open and sync_in > 0 then\n",
        );
        assert!(adapt("lib/list_menu_helpers.luau", input).is_none());
        let edited = adapt(path, input).unwrap();
        assert!(edited.contains("if enabled[row] == false then"));
        assert!(adapt(path, &edited).is_none());
        assert!(adapt(path, &input.repeat(2)).is_none());
        assert!(adapt(path, &input.replace("enabled[row]", "other[row]")).is_none());
    }
}
