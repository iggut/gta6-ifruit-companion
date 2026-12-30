//! Real Garages VI bypasses PhoneComms for Marv's incoming text bubbles.
use super::edit;
use sha2::{Digest, Sha256};

const MAIN: &str = "real_garages.luau";
const MAIL: &str = "lib/real_garages_mail.luau";
const NOTICES: &str = "lib/real_garages_notices.luau";
const CHAT: &str = "lib/real_garages_chat.luau";
pub(super) const OUTPUTS: [&str; 3] = [MAIN, MAIL, NOTICES];

// Select the matching delivery path by the chat library that actually
// accepts the SMS bubble. Never pair scripts from different revisions.
pub(super) fn overlays(
    original: impl Fn(&str) -> Option<String>,
) -> Option<Vec<(&'static str, String)>> {
    let digest = |s: &str| format!("{:x}", Sha256::digest(s.as_bytes()));
    let known = |path, expected: &str| original(path).filter(|s| digest(s) == expected);
    match digest(&original(CHAT)?).as_str() {
        // 0.17.2-pengvin.1
        "d1ad3170954c2f5df8ec949c9806bb75933a6c7f2e37d52c0a0e1e3d124966b9" => {
            let mut main = known(
                MAIN,
                "e6680dd3dfaaa5687abb61b077774e0671ff64e24f08ed3c229a8f12981ca993",
            )?;
            cards(&mut main)?;
            delivery(&mut main, "")?;
            Some(vec![(MAIN, main)])
        }
        // 0.20.0-pengvin.1 splits delivery and fallback notices into modules.
        "dd4b37470be37c9327293641f12ff7090ec60d79a94448825cad6ed9014cdaf9" => {
            // 0.23.1 adds message preferences before delivery. Keep its
            // filtering intact and mirror only a committed, visible bubble.
            let mut mail = original(MAIL)?;
            match digest(&mail).as_str() {
                "74b33b19d3d2a29f39c351eab6e9a9a8e13e0c7b26d495855cba48aa69fe41f5"
                | "2b2f21aeba90cc67d23834c106475380f8a901f8f5095465159617617169f23a" => {}
                _ => return None,
            }
            let mut notices = known(
                NOTICES,
                "aba8a99ff7758ae70595e14023ba196a6e91b9306036d7a1d435a44fc48eb4aa",
            )?;
            cards(&mut notices)?;
            delivery(&mut mail, "Notices.")?;
            Some(vec![(MAIL, mail), (NOTICES, notices)])
        }
        _ => None,
    }
}

// Report whether the game accepted the card or tip. Other uses of these
// helpers, including vehicle status and call refusals, never emit events.
fn cards(s: &mut String) -> Option<()> {
    edit(
        s,
        r#"vise.gameui.notice("tip", "", who .. ": " .. line, nil, 8)
	end
end"#,
        r#"id = vise.gameui.notice("tip", "", who .. ": " .. line, nil, 8)
	end
	return type(id) == "number" and id > 0
end"#,
    )?;
    edit(
        s,
        r#"card(Messages.from.name, "marv", line) end"#,
        r#"return card(Messages.from.name, "marv", line) end"#,
    )
}

// Only deliver() knows a new message was committed. Chat.sync also runs
// on load, when it silently reconstructs the entire conversation.
// All pinned versions use eight seconds for the SMS bubble and fallback card.
fn delivery(s: &mut String, prefix: &str) -> Option<()> {
    edit(
        s,
        &format!(
            r#"if not Chat.bubble(m.preview, {prefix}picture("marv")) then {prefix}notice(m.preview) end"#
        ),
        &format!(
            r#"local sms = Chat.bubble(m.preview, {prefix}picture("marv"))
	local shown = sms or {prefix}notice(m.preview)
	if shown == true and type(vise.events) == "table" and type(vise.events.emit) == "function" then
		pcall(vise.events.emit, "ifruit:notice_v1", {{id="marv", name=Messages.from.name, body=m.preview, duration_ms=8000}})
		if sms then pcall(vise.events.emit, "ifruit:sound_v1", {{cue="message"}}) end
	end"#
        ),
    )
}

#[cfg(test)]
pub(super) fn test_installed(mods: &std::path::Path, stage: &std::path::Path) -> usize {
    use super::read;
    use std::fs;
    let src = mods.join("real-garages-vi/scripts");
    let split = src.join(MAIL).is_file();
    let outputs = if split {
        &[MAIL, NOTICES][..]
    } else {
        &[MAIN][..]
    };
    let stage_files = || super::overlays(mods, stage);
    let source = |path: &str| read(&src.join(path)).unwrap();
    for path in outputs.iter().copied().chain([CHAT]) {
        assert!(stage_files().is_empty());
        fs::copy(src.join(path), stage.join(path)).unwrap();
    }
    for path in outputs.iter().copied().chain([CHAT]) {
        let private = format!("{}\n-- private", source(path));
        fs::write(stage.join(path), &private).unwrap();
        assert!(stage_files().is_empty());
        // A private edit in *both* places passes the staging equality
        // check, so the source fingerprint must reject it independently.
        let edited = |name: &str| {
            let text = if name == path {
                private.clone()
            } else {
                source(name)
            };
            Some(text.replace("\r\n", "\n"))
        };
        assert!(overlays(edited).is_none());
        fs::copy(src.join(path), stage.join(path)).unwrap();
    }
    let files = stage_files();
    assert_eq!(files.len(), outputs.len());
    for (path, body) in &files {
        assert!(outputs.contains(path));
        assert_eq!(body.contains("ifruit:notice_v1"), *path != NOTICES);
        assert_eq!(body.contains("ifruit:sound_v1"), *path != NOTICES);
        fs::write(stage.join(path), body).unwrap();
        assert!(stage_files().is_empty());
        if let Some(compiler) = std::env::var_os("IFRUIT_LUAU_COMPILE") {
            let result = std::process::Command::new(compiler)
                .arg(stage.join(path))
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{path}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
    if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
        let driver = if split {
            include_str!("../../tests/marv-mail.luau")
                .replace("-- INSERT NOTICES", &read(&stage.join(NOTICES)).unwrap())
                .replace("-- INSERT MAIL", &read(&stage.join(MAIL)).unwrap())
        } else {
            let main = &files[0].1;
            let section =
                |start: &str, end: &str| &main[main.find(start).unwrap()..main.find(end).unwrap()];
            format!(
                "{}\n{}\nlocal function reload()\n    gen += 1\n    sync_chat()\nend",
                section("local function card(", "-- Sends a vehicle"),
                section("local function sync_chat()", "-- The next text about")
            )
        };
        let exercise = include_str!("../../tests/marv.luau")
            .replace("-- INSERT DRIVER", &driver)
            .replace("-- INSERT CORE", &source("lib/real_garages_core.luau"))
            .replace(
                "-- INSERT MESSAGES",
                &source("lib/real_garages_messages.luau"),
            )
            .replace("-- INSERT CHAT", &source(CHAT));
        let file = stage.join("marv-test.luau");
        fs::write(&file, exercise).unwrap();
        assert!(
            std::process::Command::new(luau)
                .arg(file)
                .status()
                .unwrap()
                .success()
        );
    }
    for path in outputs {
        fs::copy(src.join(path), stage.join(path)).unwrap();
    }
    files.len()
}
