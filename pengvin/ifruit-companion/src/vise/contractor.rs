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
	local ok, bound = pcall(SCREEN.phone_bind)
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
	local ok, event, row = pcall(ListMenu.update, action)"#,
            )?;
        }
        "lib/contractor_screen.luau" => screen(&mut s)?,
        "lib/contractor_carlist.luau" => driving(&mut s)?,
        "lib/ifruit_contractor_list.luau" => game_list(&mut s)?,
        _ => return None,
    }
    Some(s)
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
local handset = nil
function M.phone_bind()
	local h = require("ifruit_phone").bind("contractor")
	if type(h) ~= "table" or type(h.poll) ~= "function" or type(h.close) ~= "function" then return false end
	handset = h
	return true
end
local hits, composed, shown, painted, serial = {}, nil, nil, -1, 0
local polling = false
function M.phone_close()
	if polling then
		polling = false
		pcall(handset.close)
	end
end
local function hit(row, top, height, width)
	hits[row] = { top, top + height, 6 + (width or 218) }
end"#,
    )?;
    for (anchor, hit) in [
        ("local yy = y + (i - 1) * 16", "hit(i, yy - 4, 15)"),
        ("local y = 115 + (r - 1) * 21", "hit(r, y - 5, 17)"),
        ("local y, g = 109 + (r - 1) * 12, G[r]", "hit(r, y - 3, 12)"),
        (
            "local y = 113 + k * 13\n\t\tk += 1",
            "hit(r, y - 3, 13, 214)",
        ),
        ("local i, y = files[r], 113 + k * 13", "hit(r, y - 3, 13)"),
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
        "local function compose()\n\ttable.clear(hits)\n\tpainted = -1\n\tbuilding = {}",
    )?;
    edit(
        s,
        "gen += 1",
        r#"gen += 1
	local acts = app and app.acts
	if acts ~= composed then
		serial += 1
		composed = acts
	end"#,
    )?;
    edit(
        s,
        "local function real_end()",
        "local function real_end()\n\tM.phone_close()\n\tshown = nil",
    )?;
    edit(
        s,
        "if rt.ent ~= phone.ent then",
        "if rt.ent ~= phone.ent then\n\t\tM.phone_close()\n\t\tshown = nil",
    )?;
    // A page may take multiple batches of rectangles to appear. Admit
    // navigation once its first paint finishes, then keep the token stable
    // across selection changes. Only accept a tap against a completed layout.
    edit(
        s,
        "ok, why = draw_boxes()\n\tend",
        r#"ok, why = draw_boxes()
	end
	if ok and building == nil and (p ~= nil or (rt.gen == gen and rt.at > #rt.boxes)) then
		shown, painted = composed, gen
	end"#,
    )?;
    edit(
        s,
        "M.stop = real_end",
        r#"M.stop = real_end
function M.phone_action(menu, active, blocked)
	if active == nil or active ~= app or blocked or building ~= nil or KEYS.busy() or not menu.is_open()
		or menu.changing == nil or menu.changing() or shown == nil or shown ~= active.acts
		or not phone.out or rt.id < 0 or rt.ent == nil or rt.ent ~= phone.ent then
		M.phone_close()
		return
	end
	local token = app.page .. ":" .. (app.cat or "") .. ":" .. serial .. (menu.in_car() and ":car" or ":foot")
	polling = true
	local a = handset.poll(rt.id, token)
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
	if a.kind == "tap" then
		if painted ~= gen then return end
		local x, y = a.x * 230, a.y * 402
		for row, box in hits do
			if x >= 6 and x < box[3] and y >= box[1] and y < box[2] and y < 366 and shown[row] ~= nil then
				return {kind = "accept", row = row}
			end
		end
	elseif a.kind == "up" or a.kind == "left" or a.kind == "tab_left" then
		return {kind = "up"}
	elseif a.kind == "down" or a.kind == "right" or a.kind == "tab_right" then
		return {kind = "down"}
	elseif a.kind == "back" or (a.kind == "accept" and painted == gen) then
		return {kind = a.kind}
	end
end"#,
    )?;
    Some(())
}

fn driving(s: &mut String) -> Option<()> {
    edit(s, "function L.update()", "function L.update(action)")?;
    edit(
        s,
        r#"if hit("up", true) then"#,
        r#"local remote = nil
		if action and not (down("up") or down("down") or down("yes") or down("no")) then
			remote = action.kind
			if remote == "accept" and action.row then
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
        "if hit(\"yes\") or remote == \"accept\" then\n\t\t\tif enabled[row] == false then",
    )?;
    edit(
        s,
        r#"elseif hit("no") then"#,
        r#"elseif hit("no") or remote == "back" then"#,
    )?;
    edit(
        s,
        "function W.update()",
        "W.ifruit_v1 = game_list.ifruit_list_v1 == true\n\tfunction W.changing()\n\t\treturn now ~= want\n\tend\n\tfunction W.update(action)",
    )?;
    edit(
        s,
        "local event, row = game_list.update()",
        "local event, row = game_list.update(now == game_list and action or nil)",
    )?;
    edit(
        s,
        "event, row = car.update()",
        "event, row = car.update(action)",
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
        "ListMenu.ifruit_list_v1 = true\nfunction ListMenu.update(action: {kind: string, row: number?}?): (string?, number?)",
    )?;
    edit(
        s,
        "local pressed = presses()",
        r#"local pressed = presses()
    local remote = action ~= nil and not (was_down[UP] or was_down[DOWN] or was_down[ACCEPT] or was_down[CANCEL])
    if remote and action then
        pressed[UP], pressed[DOWN] = action.kind == "up", action.kind == "down"
        pressed[ACCEPT], pressed[CANCEL] = action.kind == "accept", action.kind == "back"
        local target = action.row
        if pressed[ACCEPT] and target then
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
        "if remote and is_open then sync_in = 1 end\n    if is_open and sync_in > 0 then",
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
