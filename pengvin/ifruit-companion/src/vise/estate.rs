//! Grand Land Lord 0.1.1-pengvin.1. The menu and renderer must agree.
pub(super) const PATH: &str = "viceestate.luau";
const FILES: [(&str, &str); 4] = [
    (
        PATH,
        "56e47e22843cc083c4f4496e2a7332900b28bcabe02ebba5ee531f1fe2ad3200",
    ),
    (
        "lib/viceestate_pedzel.luau",
        "1229b4d1bc3dc9eeb03f0ae2999a54a90225cf8486c13242ef896fe7d35f7ee2",
    ),
    (
        "lib/viceestate_strony.luau",
        "f8fa60fe8d363c2100980c4b478bccc07c122590bcc174e3c49aad34bd5213a6",
    ),
    (
        "lib/viceestate_szklo.luau",
        "c95bb597179bfcc2aac9d21bc4d0361b37932112779e82524f689d9857ad1098",
    ),
];
pub(super) fn adapt(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    use super::edit;
    use sha2::{Digest, Sha256};
    let mut script = String::new();
    for (path, expected) in FILES {
        let source = get(path)?;
        if format!("{:x}", Sha256::digest(source.as_bytes())) != expected {
            return None;
        }
        if path == PATH {
            script = source;
        }
    }
    let start = "function App.update(self: any, dt: number): boolean";
    edit(
        &mut script,
        start,
        &format!("{}\n{start}", include_str!("estate.luau")),
    )?;
    let anchor = "local item = focused(rows)";
    edit(
        &mut script,
        anchor,
        &format!(
            "{anchor}\n    local handled = handset.update(rows)\n    if handled ~= nil then return handled end"
        ),
    )?;
    let render = "local ok, err = pcall(Glass.render)";
    edit(
        &mut script,
        render,
        &format!(
            "local draws = Glass.draws\n        {render}\n        if ok and Glass.draws > draws then handset.paint() else handset.close() end"
        ),
    )?;
    for line in [
        "function App._closed(self: any)",
        "local function use_screen(screen: string)",
    ] {
        edit(&mut script, line, &format!("{line}\n    handset.close()"))?;
    }
    Some(script)
}

#[test]
#[ignore = "requires the Grand Land Lord catalog app in IFRUIT_VISE_TEST_MODS"]
fn installed_estate() {
    use super::{MODULE, overlays, read};
    use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf, process::Command};
    let mods = PathBuf::from(std::env::var_os("IFRUIT_VISE_TEST_MODS").unwrap());
    let scripts = mods.join("grand-land-lord/scripts");
    let stage = std::env::temp_dir().join(format!("ifruit-estate-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
    fs::create_dir(stage.join("lib")).unwrap();
    for (path, _) in FILES {
        assert!(overlays(&mods, &stage).is_empty());
        fs::copy(scripts.join(path), stage.join(path)).unwrap();
    }
    let files = overlays(&mods, &stage);
    assert_eq!(files.len(), 1);
    let (path, script) = &files[0];
    assert_eq!(*path, PATH);
    for (changed, _) in FILES {
        assert!(
            adapt(|p| {
                let mut s = read(&scripts.join(p))?.replace("\r\n", "\n");
                if p == changed {
                    s.push_str("\n-- custom");
                }
                Some(s)
            })
            .is_none()
        );
    }
    fs::write(stage.join(PATH), script).unwrap();
    assert!(overlays(&mods, &stage).is_empty());
    if let Some(compiler) = std::env::var_os("IFRUIT_LUAU_COMPILE") {
        let result = Command::new(compiler)
            .arg(stage.join(PATH))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
        let part = |first, last| &script[script.find(first).unwrap()..script.find(last).unwrap()];
        let replay = include_str!("../../tests/estate.luau")
            .replace("-- INSERT SDK", MODULE)
            .replace(
                "-- INSERT LIST",
                part("local function show(view:", "local function rooms_word"),
            )
            .replace(
                "-- INSERT MENU",
                part("local function detail_rows", "local clock_text ="),
            )
            .replace(
                "-- INSERT DRAW",
                part("function App.draw(", "local function open_from_tile()"),
            );
        let file = stage.join("replay.luau");
        fs::write(&file, replay).unwrap();
        assert!(Command::new(luau).arg(file).status().unwrap().success());
    }
    fs::remove_dir_all(stage).unwrap();
}
