//! ViceHustling draws TRAP, the kitchen and the Plug from one script. Only
//! TRAP's attached surface may receive input. Never synthesize a key or a
//! Select, both of which also have actions outside the menu.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    // ViceHustling 1.7.1-pengvin.1, normalized by overlays().
    path == "drug_menu.luau"
        && format!("{:x}", Sha256::digest(source.as_bytes()))
            == "b5ff06c92e3a32e65cfc1a5a6497dc3a68ade5230b4b668ac4d1a19ebf49cdf1"
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    // The script is at Luau's 200 local limit. Keep everything in its private
    // state table. A missing module leaves the original controls alone.
    edit(
        &mut s,
        "-- ---- Drawing ----",
        r#"inbox.ifruit = (function()
	local ok, phone = pcall(function()
		return require("ifruit_phone").bind("vicehustling_trap", {swipe_pages = true, swipe_rows = true})
	end)
	if not ok or type(phone) ~= "table" or type(phone.step) ~= "function"
		or type(phone.close) ~= "function" then return nil end
	local t = { tabs = {} }
	local allowed = { up=true, down=true, left=true, right=true, tab_left=true, tab_right=true, back=true }
	function t.release()
		phone.close()
		t.paint, t.shown = nil, nil
	end
	function t.detach()
		t.release()
		t.confirmed, t.smallUntil = false, nil
	end
	-- The scripts resend unchanged state. Track row identities, permissions,
	-- the pending offer and the items behind indexed orders, not the clock.
	function t.rebuilt()
		local parts = {page, frac >= 0 and 1 or 0}
		if page == 1 then
			if offer_on or job_on then
				table.insert(parts, offer_on and was.okey or "job")
				table.insert(parts, offer_on and was.o_at or 0)
				table.insert(parts, table.concat({m_who, m_right, m1, m2, m3}, "\0"))
			end
			table.insert(parts, table.concat(inbox.queue or {}, "\0"))
		elseif page == 4 and inbox.bn then
			table.insert(parts, tostring(inbox.bn.level))
		end
		for i = 1, rows do
			table.insert(parts, r_cmd[i] or "")
			table.insert(parts, r_label[i])
			table.insert(parts, r_value[i])
			table.insert(parts, r_dim[i] and 1 or 0)
		end
		t.model = table.concat(parts, "\0")
	end
	local function enabled(i)
		-- STASH greys out switches that are off. They can be switched back on.
		return i >= 1 and i <= rows and r_cmd[i] ~= nil and (not r_dim[i] or page == 2)
	end
	local function hit(x, y)
		x, y = 9 + x * 230, 27 + y * 402
		if y >= 55 and y < 70 then
			for i, pill in t.tabs do
				if x >= pill[1] and x < pill[2] and page ~= i then return "tab_right", i end
			end
		end
		local list = t.list
		if not list or x < list.x or x >= list.right or y < list.y then return end
		local i = list.first + (y - list.y) // list.h
		if i < list.first + list.fit and enabled(i) then return "accept", i end
	end
	local function attached()
		if not phone_out or not real() or rt < 0 or not me or not phone_ent or rt_ent ~= phone_ent
			or not vise.native.handle_valid(phone_ent) then return false end
		local g = vise.gameui
		if g and g.phone and g.phone.is_open then
			local ok, active = pcall(g.phone.is_open)
			if not ok or active ~= true then return false end
		end
		local N = vise.native.call
		local ok, id = pcall(N, "HUD::_GET_ENTITY_RENDER_TARGET_ID", "h,i32->i32", phone_ent, 0)
		-- Some builds report the underlying stock target. The host verifies
		-- the actual attachment and generation before sending each action.
		if not ok or (id ~= rt and (t.confirmed or rt_was < 0 or id ~= rt_was)) then return false end
		if id == rt then t.confirmed = true end
		for _, hand in {"ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND", "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_LEFT_HAND"} do
			local found, ent = pcall(N, hand, "h->h", me)
			if found and ent == phone_ent then return true end
		end
		return false
	end
	function t.remote()
		if listk or t.idle ~= tick or not attached() then
			phone.close()
			return
		end
		-- New events were read before keys(), but their rows are normally
		-- rebuilt later. Compare against the new rows before admitting input.
		if dirty then rebuild() gen += 1 end
		local list = t.list
		local first = list and math.max(1, sel - list.fit + 1) or 0
		local current = first .. ":" .. sel .. ":" .. t.model
		local ready = q_at > #queue and q_wait < 2 and p_sel == sel
		if ready then t.shown = t.paint end
		-- Select follows the highlight even within the same viewport.
		-- Wait for the last batch before accepting a new selection.
		allowed.accept, allowed.scroll = ready, ready and rows > 0
		local key, index = phone.step(rt, t.shown, current, t.paint ~= current, allowed, ready and hit or nil)
		-- Keep the redraw budget through the page change that closes this session.
		if key or (phone.recent_probe and phone.recent_probe()) then t.smallUntil = tick + 12 end
		if not key then
			-- A fresh watcher needs one draw of the static target. Invalidate
			-- just the header and let real_step submit its usual graphics list.
			if ready and type(phone.needs_paint) == "function" and phone.needs_paint() then
				painted[1], p_gen = "", -1
			end
			return
		end
		if key == "back" then
			open, dirty = false, true
		elseif key == "scroll" then
			local nextRow = math.clamp(sel + index, 1, rows)
			if nextRow ~= sel then
				sel = nextRow
				if type(phone.scrolled) == "function" then phone.scrolled() end
				phone.close()
			end
			return
		elseif key == "up" or key == "down" then
			sel = (sel + (key == "up" and -2 or 0)) % math.max(1, rows) + 1
			return
		elseif key == "accept" then
			local i = index or sel
			if not enabled(i) then return end
			sel = i
			use(i)
		else
			local delta = (key == "left" or key == "tab_left") and -1 or 1
			page, sel, dirty = index or (page - 1 + delta) % #PAGES + 1, 1, true
		end
		t.release()
	end
	return t
end)()

-- ---- Drawing ----"#,
    )?;
    // Record the actual scroll window, including the variable-height ORDERS
    // header. Ignore the fallback HUD, which has different geometry.
    edit(
        &mut s,
        "for i = first, math.min(rows, first + fit - 1) do",
        r#"if REAL and card and inbox.ifruit then
		inbox.ifruit.list = { x=x, right=x+w, y=ry, h=rh, first=first, fit=fit }
	end
	for i = first, math.min(rows, first + fit - 1) do"#,
    )?;
    edit(
        &mut s,
        "local w = #nm * CW + 9",
        "local w = #nm * CW + 9\n\t\tif REAL and inbox.ifruit then inbox.ifruit.tabs[i] = {tx, tx+w} end",
    )?;
    edit(
        &mut s,
        "local function real_paint()",
        r#"local function real_paint()
	local smallUntil = inbox.ifruit and inbox.ifruit.smallUntil
	local budget = smallUntil and tick <= smallUntil and 170 or 330
	if inbox.ifruit then inbox.ifruit.paint, inbox.ifruit.list = nil, nil end"#,
    )?;
    // All scripts share 400 sprites per frame. Leave room for two lists
    // and other HUD draws without splitting a band from its background.
    edit(
        &mut s,
        "if n == 0 or n + m > 330 then",
        "if n == 0 or n + m > budget then",
    )?;
    edit(
        &mut s,
        "painted[i] = nil\n\tend\nend",
        r#"painted[i] = nil
	end
	if inbox.ifruit then
		local t = inbox.ifruit
		t.paint = (t.list and t.list.first or 0) .. ":" .. sel .. ":" .. t.model
	end
end"#,
    )?;
    edit(
        &mut s,
        "height = 40 + 36 + rows * 26 + 30 + 6\n\tend",
        "height = 40 + 36 + rows * 26 + 30 + 6\n\tend\n\tif inbox.ifruit and open and kind == 1 then inbox.ifruit.rebuilt() end",
    )?;
    // Only a completed, idle physical key pass can admit one remote action.
    // Includes Select events consumed by the original drug_select watch.
    edit(
        &mut s,
        "elseif k_use or p_a then\n\t\tuse(sel)\n\tend",
        r#"elseif k_use or p_a then
		use(sel)
	end
	if inbox.ifruit and kind == 1 and not (up or dn or k_use or p_a or hold) then
		for i = 2, 10 do if was[i] then return end end
		inbox.ifruit.idle = tick
	end"#,
    )?;
    edit(
        &mut s,
        "if not listk then\n\t\tkeys()\n\tend",
        "if not listk then\n\t\tkeys()\n\tend\n\tif inbox.ifruit and open and kind == 1 then inbox.ifruit.remote() end",
    )?;
    for (anchor, indent) in [
        (
            "local function real_end()\n\tif rt < 0 then\n\t\treturn\n\tend",
            "\t",
        ),
        ("pcall(vise.on_unload, function(why)", "\t"),
        ("if rt_ent ~= phone_ent then", "\t\t"),
        ("if inbox.beat == tick then", "\t\t\t"),
        (
            "local ok, why = pcall(inbox.tick)\n\tif not ok then",
            "\t\t",
        ),
    ] {
        edit(
            &mut s,
            anchor,
            &format!("{anchor}\n{indent}if inbox.ifruit then inbox.ifruit.detach() end"),
        )?;
    }
    Some(s)
}
