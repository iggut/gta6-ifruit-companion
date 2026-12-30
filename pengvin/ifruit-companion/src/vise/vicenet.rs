//! ViceNet writes this script on startup, including the current mailbox
//! and session. Match the complete writer output except those two numbers.
//! Touch builds already emit previews and therefore must never match here.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) const PATH: &str = "vicenet_ui.luau";
const HEADER: &str = "-pengvin.1: written by ViceNet.asi at every game start (don't edit).\n\
-- Shows ViceNet's notices with the game's own UI (vise.gameui). Needs VISE 0.3.2+.\n\
local MAIL = ";

fn body(source: &str) -> Option<&str> {
    // Both pinned ports write the same Luau body. Only the release label differs.
    let source = source.strip_prefix("-- ViceNet ")?;
    let (mail, rest) = source
        .strip_prefix("2.2.40")
        .or_else(|| source.strip_prefix("2.3.2"))?
        .strip_prefix(HEADER)?
        .split_once("\nlocal SESSION = \"")?;
    let (session, script) = rest.split_once("\"\n")?;
    for (value, min, max) in [(mail, 1, (1u64 << 53) - 1), (session, 0, (1u64 << 40) - 1)] {
        let number = value.parse::<u64>().ok()?;
        if !(min..=max).contains(&number) || number.to_string() != value {
            return None;
        }
    }
    Some(script)
}

pub(super) fn adapt(source: &str) -> Option<String> {
    let script = body(source)?;
    if format!("{:x}", Sha256::digest(script.as_bytes()))
        != "350d76cbc539b6751e1ba835f3b8905ee86409bb48d6bebdf37fa5c54aff85c1"
    {
        return None;
    }
    let mut s = source.to_owned();
    // Reuse ViceNet's UTF-8 clipping. Its native notification may retry
    // without a picture, then fall back to a silent game card.
    edit(
        &mut s,
        "  local ok, id\n  if kind == \"sms\"",
        r#"  local ok, id
  local smsTitle, smsBody
  local function mirrorText(audible, ms)
    if not smsTitle or not vise.events or type(vise.events.emit) ~= "function" then return end
    pcall(vise.events.emit, "ifruit:notice_v1", {id="vicenet", name=smsTitle, body=smsBody, duration_ms=ms})
    if audible then pcall(vise.events.emit, "ifruit:sound_v1", {cue="message"}) end
  end
  if kind == "sms""#,
    )?;
    edit(
        &mut s,
        "    local function cstr(s, cap)",
        "    local function clipped(s, cap)",
    )?;
    edit(
        &mut s,
        "      local b = buffer.create(#s + 1);",
        r#"      return s
    end
    if kind == "sms" then smsTitle, smsBody = clipped(title, 47), clipped(body, 239) end
    local function cstr(s, cap)
      s = clipped(s, cap)
      local b = buffer.create(#s + 1);"#,
    )?;
    edit(
        &mut s,
        "    if okc and type(res) == \"number\" and res > 0 then",
        "    if okc and type(res) == \"number\" and res > 0 then\n      mirrorText(true, ms)",
    )?;
    edit(
        &mut s,
        "  if tag ~= nil then tags[tag] = id end",
        r#"  if smsTitle and type(id) == "number" and id > 0 then mirrorText(false, math.floor(secs * 1000)) end
  if tag ~= nil then tags[tag] = id end"#,
    )?;
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_generated_numbers_may_vary() {
        let sample = |mail: &str, session: &str| {
            format!("-- ViceNet 2.2.40{HEADER}{mail}\nlocal SESSION = \"{session}\"\nscript")
        };
        assert_eq!(body(&sample("12345678", "0")), Some("script"));
        let sample_232 = sample("12345678", "0").replace("2.2.40", "2.3.2");
        assert_eq!(body(&sample_232), Some("script"));
        for other in ["2.3.20", "2.3.1", "2.3.2-pengvin.2", "2.2.400"] {
            assert!(body(&sample_232.replace("2.3.2", other)).is_none());
        }
        assert!(adapt(&sample("12345678", "0")).is_none());
        for (mail, session) in [
            ("0", "1"),
            ("+1", "0"),
            ("20", "01"),
            ("20", "1099511627776"),
            ("20 -- custom", "3"),
            ("9007199254740992", "1"),
        ] {
            assert!(body(&sample(mail, session)).is_none());
        }
    }

    // The installed catalog has only the writer. Replay its actual script
    // when testing the catalog, without starting the ViceNet service.
    #[test]
    fn generated_notice_writer() {
        let Some(catalog) = std::env::var_os("IFRUIT_VICENET_CATALOG") else {
            return;
        };
        for (version, commit) in [
            ("2.2.40", "0f156c3220d27042a2ae5715fb738388c809773a"),
            ("2.3.2", "674a586f9862bf3a91a8e19b49a81423c0321396"),
        ] {
            check_writer(&catalog, version, commit);
        }
    }

    fn check_writer(catalog: &std::ffi::OsStr, version: &str, commit: &str) {
        let header = format!("-- ViceNet {version}{HEADER}12345678\nlocal SESSION = \"42\"\n");
        assert!(adapt(&format!("{header}print(1) --")).is_none());
        use std::{fs, os::unix::fs::DirBuilderExt, process::Command};
        let port = Command::new("git")
            .arg("-C")
            .arg(catalog)
            .env("GIT_NO_LAZY_FETCH", "1")
            .args(["show", &format!("{commit}:vicenet/port/vicenet.cpp")])
            .output()
            .unwrap();
        assert!(port.status.success());
        let src = String::from_utf8(port.stdout).unwrap();
        assert!(src.contains(&format!(r#"#define VN_VERSION "{version}-pengvin.1""#)));
        let script = src
            .split_once("void uiWriteScript() {")
            .unwrap()
            .1
            .split_once("R\"LUA(")
            .unwrap()
            .1
            .split_once(")LUA\"")
            .unwrap()
            .0;
        let stock = format!("{header}{script}");
        let adapted = adapt(&stock).unwrap();
        assert!(adapted.starts_with(&header));
        assert!(adapt(&adapted).is_none());
        assert!(adapt(&stock.replace(version, "2.2.41")).is_none());
        assert!(adapt(&format!("{header}print(1)\n{script}")).is_none());
        let root = std::env::temp_dir().join(format!("ifruit-vicenet-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let owner = root.join("vicenet/scripts");
        let stage = root.join("stage");
        fs::create_dir_all(&owner).unwrap();
        fs::create_dir(&stage).unwrap();
        fs::write(owner.join(PATH), &stock).unwrap();
        let file = stage.join(PATH);
        let overlays = || super::super::overlays(&root, &stage);
        assert!(overlays().is_empty());
        fs::write(&file, stock.replace("12345678", "12345679")).unwrap();
        assert!(overlays().is_empty());
        fs::write(&file, &stock).unwrap();
        assert_eq!(overlays(), [(PATH, adapted.clone())]);
        assert_eq!(fs::read_to_string(&file).unwrap(), stock);
        if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
            let exercise = include_str!("../../tests/vicenet_alerts.luau")
                .replace("-- INSERT UI", body(&adapted).unwrap());
            let test = root.join("notices.luau");
            fs::write(&test, exercise).unwrap();
            assert!(Command::new(luau).arg(test).status().unwrap().success());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
