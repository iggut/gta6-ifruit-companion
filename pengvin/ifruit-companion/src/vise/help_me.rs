//! Narrow additions to the exact supported Help Me script. Keep its own
//! native Settings layout, dispatch logic, audio and physical input.
use super::edit;

pub(super) fn adapt(_: &str, source: &str) -> Option<String> {
    let mut s = source.to_owned();
    // Only play_at supplies a positive u32 handle. Leave operator speech
    // and the untracked play() fallback entirely local to Help Me.
    edit(
        &mut s,
        "last_sound = id",
        r#"last_sound = id
			if (name == "pickup" or name == "hangup" or name == "ring")
				and id > 0 and id <= 0xffffffff and id % 1 == 0 and type(vise.events) == "table" then
				local cue = if name == "ring" then "ringback" else name
				pcall(vise.events.emit, "ifruit:sound_v1", { cue = cue })
			end"#,
    )?;
    back(&mut s)?;
    ambulance(&mut s)?;
    Some(s)
}

fn ambulance(s: &mut String) -> Option<()> {
    // The game can build the Settings plugin row only once per phone,
    // even when Settings opens before 911. VISE forgets the field when
    // the last label watch is released. Only observe it between calls.
    edit(
        s,
        "local function tile_tick()",
        "local row_watched = nil :: boolean?\nlocal function tile_tick()",
    )?;
    edit(
        s,
        "local open = phone_open()\n\tlocal st = p.screen_state()",
        r#"local open = phone_open()
	if open and row_watched == nil and type(p.label_watch) == "function" then
		row_watched = p.label_watch(PLUGIN_ROW, true) == true
	end
	local st = p.screen_state()"#,
    )?;
    // Keep the OS line on its original lifecycle. Restore only a label
    // we actually changed. Never override the stock plug-in text globally.
    edit(
        s,
        "if not on and type(p.label_show) == \"function\" then",
        r#"if not on and (if label == PLUGIN_ROW then row_label_shown else status_text ~= "")
				and type(p.label_show) == "function" then"#,
    )?;
    edit(
        s,
        "local ok, err = p.label_watch(label, on)",
        "if label == PLUGIN_ROW then continue end\n\t\t\tlocal ok, err = p.label_watch(label, on)",
    )?;
    // A successful label_rows call can mean that a later game write
    // will reveal the row. Wait for the actual rename before doing so.
    edit(
        s,
        "if not row_label_shown and type(p.label_show)",
        "if row_watched and not row_label_shown and type(p.label_show)",
    )?;
    edit(
        s,
        "if not rows_shown and type(p.label_rows)",
        "if row_label_shown and not rows_shown and type(p.label_rows)",
    )?;
    edit(
        s,
        "and not tile_sent then service(r.key) else nil",
        r#"and not tile_sent
				and (r.key ~= "ems" or (row_label_shown and rows_shown)) then service(r.key) else nil"#,
    )?;
    edit(
        s,
        "arm(screen_up or (open and focused))",
        r#"if not screen_up and (row_label_shown or rows_shown) then
		arm(false)
	else
		arm(screen_up or (open and focused))
	end
	if not open and row_watched ~= nil then
		if row_watched then p.label_watch(PLUGIN_ROW, false) end
		row_watched = nil
	end"#,
    )
}

fn back(s: &mut String) -> Option<()> {
    // Help Me reuses Settings and watches Backspace/gamepad B to disarm
    // its service handlers. A companion Back must also end that same call.
    edit(
        s,
        "local function tile_back_pressed(): boolean",
        r#"local phone_back = false
pcall(vise.events.on, "ifruit:native_back_v1", function(action)
    if screen_up and type(action) == "table" and action.kind == "back" then
        phone_back = true
    end
end)
local function tile_back_pressed(): boolean"#,
    )?;
    edit(
        s,
        "screen_up, screen_at = true, clock",
        "screen_up, screen_at, phone_back = true, clock, false",
    )?;
    edit(
        s,
        "elseif clock - screen_at > 0.4 and tile_back_pressed() then",
        "elseif phone_back or (clock - screen_at > 0.4 and tile_back_pressed()) then",
    )?;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_back_is_confined_to_an_open_911_call() {
        let mut edited = r#"local function tile_back_pressed(): boolean
    return vise.input.just_pressed("BACKSPACE")
end
screen_up, screen_at = true, clock
if not open then
    screen_up = false
elseif clock - screen_at > 0.4 and tile_back_pressed() then
    hang_up()
end"#
            .to_owned();
        back(&mut edited).unwrap();
        assert!(edited.contains("if screen_up and type(action)"));
        assert!(edited.contains("screen_at, phone_back = true, clock, false"));
        assert!(edited.contains("phone_back or (clock - screen_at > 0.4 and tile_back_pressed())"));
        assert_eq!(edited.matches("hang_up()").count(), 1);
    }
}
