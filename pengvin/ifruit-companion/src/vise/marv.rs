//! Real Garages VI bypasses PhoneComms for Marv's incoming text bubbles.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) const PATH: &str = "real_garages.luau";
pub(super) const CHAT: &str = "lib/real_garages_chat.luau";

pub(super) fn adapt(path: &str, input: &str) -> Option<String> {
    // Real Garages VI 0.17.2-pengvin.1, normalized to LF during staging.
    if path != PATH
        || format!("{:x}", Sha256::digest(input.as_bytes()))
            != "e6680dd3dfaaa5687abb61b077774e0671ff64e24f08ed3c229a8f12981ca993"
    {
        return None;
    }
    let mut s = input.to_owned();
    // Preserve the existing fallback. The generic helpers only report
    // whether the game accepted a card or tip, never a phone event.
    edit(
        &mut s,
        r#"vise.gameui.notice("tip", "", who .. ": " .. line, nil, 8)
	end
end

local function notice(line: string) card(Messages.from.name, "marv", line) end"#,
        r#"id = vise.gameui.notice("tip", "", who .. ": " .. line, nil, 8)
	end
	return type(id) == "number" and id > 0
end

local function notice(line: string) return card(Messages.from.name, "marv", line) end"#,
    )?;
    // Only deliver() knows a new message was committed. Chat.sync also
    // runs on load, when it silently reconstructs the entire conversation.
    edit(
        &mut s,
        r#"if not Chat.bubble(m.preview, picture("marv")) then notice(m.preview) end"#,
        r#"local sms = Chat.bubble(m.preview, picture("marv"))
	local shown = sms or notice(m.preview)
	if shown == true and type(vise.events) == "table" and type(vise.events.emit) == "function" then
		pcall(vise.events.emit, "ifruit:notice_v1", {id="marv", name=Messages.from.name, body=m.preview})
		if sms then pcall(vise.events.emit, "ifruit:sound_v1", {cue="message"}) end
	end"#,
    )?;
    Some(s)
}
