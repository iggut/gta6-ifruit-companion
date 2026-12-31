//! Optional VISE handshake. The phone display can be mirrored independently;
//! only an attached menu which responds to a live probe gets controls.
mod boat;
mod comms;
mod contractor;
mod estate;
mod flatbed;
mod folder;
mod fruitbridge;
mod garage;
mod help_me;
mod marv;
mod palmshift;
mod plugin;
mod session;
mod stance;
mod standby;
mod sunshine;
mod trailer;
mod trap;
mod trap_offer;
mod trap_ring;
mod trap_route;
pub(crate) use trap_route::TrapRoute;
mod vicenet;
use crate::server::notice;
pub(crate) use session::{CatalogBox, Page, Session};
pub(crate) use standby::Actions;

use crate::server::Bridge;
use pengvin_mod::{
    Host, LogLevel, Utf8,
    events::{EVENT_DEFERRED, EVENT_EXCLUDE_SELF},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const MODULE: &str = include_str!("ifruit_phone.luau");
const STAGE: &str = "ifruit:stage_v1";
static CREATED: AtomicBool = AtomicBool::new(false);
static STAGED: AtomicBool = AtomicBool::new(false);

/// Every adapter is applied as a whole or skipped. Never guess at duplicate
/// anchors after an upstream change.
fn edit(text: &mut String, from: &str, to: &str) -> Option<()> {
    let i = text.find(from)?;
    if text[i + from.len()..].contains(from) {
        return None;
    }
    text.replace_range(i..i + from.len(), to);
    Some(())
}

fn read(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

// Existing scripts have no formal API for touch. Only overlay the exact
// revisions tested with the title. An upstream change or a local edit must
// keep its original behavior even if every textual anchor still matches.
fn supported(path: &str, source: &str) -> bool {
    let digest = match path {
        "helpme.luau" => "7d27a3ea34ddb67603fb3c398665dfe46b01c68cccc60c081408bfb8ba7e620c",
        "vise_phone_folder.luau" => {
            "da79bc7cdf69202e27a00592af8a1dac4e15c49791de50fdf6a85ae624a1fe40"
        }
        "lib/list_menu_helpers.luau" => {
            "630ca43af3e818f151d338968dbd1f93d5e53d34ee76d043fae9bd88d9da4e5a"
        }
        "vicegarageboats_hoes.luau" => {
            // Boats 0.4.0 adds the trailer delivery notice.
            return matches!(
                format!("{:x}", Sha256::digest(source.as_bytes())).as_str(),
                "28f58c70ad28b1b597be1ac852c8ba2adb477ccf8b2c192d6d7298382ebfa5f6"
                    | "41a8a553be90e9d2d7bab314a8b09277a24e38c1c76edeea83ec25e6ea73a887"
            );
        }
        "contractor.luau" => "3bd80ddecbc50d7d58b166401ef08c5db7d491ceb2b01860e647f08c1915946e",
        "lib/contractor_screen.luau" => {
            "2af79214a3ee6e6eb708218f14c927f94786f8acc801d5e57d598cdf87a1b8fb"
        }
        "lib/contractor_carlist.luau" => {
            "ac9b2fc9213ed1404b5b9c436332e61407466baca12a96c843a5016d253660b4"
        }
        "lib/contractor_keys.luau" => {
            "45c8b9bf1f502d34042faf70d7c398c1f4ca9e12a6448f1435d2255f3fb99a8b"
        }
        _ => return garage::supported(path, source),
    };
    format!("{:x}", Sha256::digest(source.as_bytes())) == digest
}

/// Native screen replacements see the game's Back but do not necessarily
/// see it in their own physical keyboard/gamepad polling. Notify them once
/// after a successful native Back. This is never a synthetic VISE key.
pub(crate) fn native_back(host: Host) {
    if plugin::READY.load(Ordering::Acquire) {
        host.events().emit(
            "vise:emit_event",
            r#"{"name":"ifruit:native_back_v1","payload":{"kind":"back"}}"#,
            EVENT_EXCLUDE_SELF,
        );
    }
}

pub(crate) fn alert_tick(host: Host, bridge: &Bridge, playing: bool) {
    if bridge.alert_tick(
        playing && plugin::READY.load(Ordering::Acquire),
        std::time::Instant::now(),
    ) {
        host.events().emit(
            "vise:emit_event",
            r#"{"name":"ifruit:phone_alert_input_v1","payload":{}}"#,
            EVENT_EXCLUDE_SELF,
        );
    }
}

pub(crate) fn phone_kit_tick(host: Host) {
    if plugin::READY.load(Ordering::Acquire) {
        for _ in 0..8 {
            let Some(body) = crate::phone_kit::receive() else {
                break;
            };
            let event = format!(r#"{{"name":"ifruit:kit_page_v1","payload":{body}}}"#);
            host.events()
                .emit("vise:emit_event", &event, EVENT_EXCLUDE_SELF);
        }
    }
}

type Adapter = fn(&str, &str) -> Option<String>;

// Each independent provider checks the exact upstream script in adapt().
// Share the manifest across staging, cleanup and the installed-source test.
const APPS: &[(&str, &str, Adapter)] = &[
    ("vise", "lib/phone_comms.luau", comms::adapt),
    ("palmshift", "palmshift_rt.luau", palmshift::adapt),
    ("flatbed-bros", "flatbed_bros.luau", flatbed::adapt),
    ("fruitbridge", "fruitbridge.luau", fruitbridge::adapt),
    ("vi-stance", "lib/vise_stance_app.luau", stance::adapt),
    (
        "real-garages-vi",
        "real_garages_phone.luau",
        sunshine::adapt,
    ),
    ("vise-trailer", "vise_trailer.luau", trailer::adapt),
    ("vicehustling", "drug_menu.luau", trap::adapt),
    ("vicehustling", trap_ring::PATH, trap_ring::adapt),
    ("vicehustling", trap_offer::PATH, trap_offer::adapt),
];

fn overlays(mods: &Path, stage: &Path) -> Vec<(&'static str, String)> {
    let mut files = vec![];
    // Only adapt files actually staged by enabled mods. A same-name file
    // from another provider must be left alone.
    let original = |id: &str, path: &str| {
        let input = read(&stage.join(path))?;
        if input != read(&mods.join(id).join("scripts").join(path))? {
            return None;
        }
        Some(input.replace("\r\n", "\n"))
    };
    if let Some(ui) = original("vicenet", vicenet::PATH).and_then(|s| vicenet::adapt(&s)) {
        files.push((vicenet::PATH, ui));
    }
    if let Some(mail) = marv::overlays(|path| original("real-garages-vi", path)) {
        files.extend(mail);
    }
    if let Some(script) = estate::adapt(|path| original("grand-land-lord", path)) {
        files.push((estate::PATH, script));
    }
    for &(id, path, adapt) in APPS {
        let adapted = original(id, path).and_then(|input| adapt(path, &input));
        let adapted = if id == "palmshift" && stage.join("drug_menu.luau").is_file() {
            adapted.and_then(palmshift::shared_keyboard)
        } else {
            adapted
        };
        if let Some(s) = adapted {
            files.push((path, s));
        }
    }
    let search = files.iter().any(|(path, _)| *path == "palmshift_rt.luau");
    if search
        && let Some((_, orders)) = files.iter_mut().find(|(path, _)| *path == trap_offer::PATH)
        && let Some(guarded) = trap_offer::search_orders(orders.clone())
    {
        *orders = guarded;
    }
    if let Some(script) =
        original("vicehustling", trap_offer::DROPOFF).and_then(|s| trap_offer::dropoff(s, search))
    {
        files.push((trap_offer::DROPOFF, script));
    }
    let known = |id: &str, path: &str| original(id, path).filter(|s| supported(path, s));
    for (id, path, adapt) in [
        (
            "vise",
            "vise_phone_folder.luau",
            folder::adapt as fn(&str, &str) -> Option<String>,
        ),
        ("help-me", "helpme.luau", help_me::adapt),
        ("vicegarage-boats", "vicegarageboats_hoes.luau", boat::adapt),
        (
            "vicegarage",
            "vicegarage_app_vicegarage.luau",
            garage::adapt,
        ),
        (
            "vicegarage-boats",
            "vicegarage_app_vicegarageboats.luau",
            garage::adapt,
        ),
        (
            "vicegarage-pics",
            "vicegarage_app_vicegaragepics.luau",
            garage::adapt,
        ),
    ] {
        if let Some(s) = known(id, path).and_then(|input| adapt(path, &input)) {
            files.push((path, s));
        }
    }
    const LIST: &str = "lib/ifruit_contractor_list.luau";
    if !stage.join(LIST).exists() {
        let group: Option<Vec<_>> = [
            "contractor.luau",
            "lib/contractor_screen.luau",
            "lib/contractor_carlist.luau",
            LIST,
        ]
        .into_iter()
        .map(|path| {
            let s = if path == LIST {
                known("vise", "lib/list_menu_helpers.luau")?
            } else {
                known("the-contractor", path)?
            };
            Some((path, contractor::adapt(path, &s)?))
        })
        .collect();
        if let Some(mut group) = group {
            // Keep capture cancellation optional. A customized binding
            // helper must still work with the existing touch menu.
            const KEYS: &str = "lib/ifruit_contractor_keys.luau";
            if !stage.join(KEYS).exists()
                && let Some(keys) = known("the-contractor", "lib/contractor_keys.luau")
                && let Some((_, main)) = group
                    .iter_mut()
                    .find(|(path, _)| *path == "contractor.luau")
                && let Some(private) = contractor::capture(main, keys)
            {
                group.push((KEYS, private));
            }
            files.extend(group);
        }
    }
    files
}

fn stage_scripts(host: Host) -> std::io::Result<()> {
    let data = Path::new(host.data_dir());
    let Some((mods, parent)) = Path::new(host.mod_dir()).parent().zip(data.parent()) else {
        return Ok(());
    };
    let stage = parent.join("vise/scripts");
    let module = "lib/ifruit_phone.luau";
    if !stage.is_dir() || stage.join(module).exists() {
        return Ok(());
    }
    let files = if data.join("disable-vise-adapters").exists() {
        Vec::new()
    } else {
        overlays(mods, &stage)
    };
    // Register a new directory last, never write into the installed add-ons
    // or VISE's scripts tree. A fresh directory avoids shadowing disabled mods.
    let temp = data.join(format!("phone-input-{}", std::process::id()));
    fs::create_dir(&temp)?;
    CREATED.store(true, Ordering::Release);
    fs::create_dir(temp.join("lib"))?;
    fs::write(temp.join(module), MODULE)?;
    let mut names = vec![];
    for (name, content) in files {
        names.push(name);
        fs::write(temp.join(name), content)?;
    }
    let msg = serde_json::json!({"name":host.mod_id(),"dir":temp});
    if host.events().emit(
        "vise:register_scripts",
        &msg.to_string(),
        EVENT_EXCLUDE_SELF,
    ) {
        host.log(
            LogLevel::Info,
            &format!("iFruit registered VISE phone input v1, adapted {names:?}"),
        );
    }
    Ok(())
}

unsafe extern "C" fn stage(_: usize, _: Utf8, payload: Utf8) {
    let _ = std::panic::catch_unwind(|| {
        let Some(host) = crate::host_handle() else {
            return;
        };
        // The first drain registers the VISE bridge. Subsequent drains
        // finish child discovery before the first Luau tick.
        match unsafe { payload.text(8) } {
            Some("0") => {
                host.events().emit(STAGE, "1", EVENT_DEFERRED);
            }
            Some("1") => {
                host.events().emit(STAGE, "2", EVENT_DEFERRED);
            }
            Some("2")
                if plugin::READY.load(Ordering::Acquire)
                    && !STAGED.swap(true, Ordering::Relaxed) =>
            {
                if let Err(e) = stage_scripts(host) {
                    host.log(
                        LogLevel::Warn,
                        &format!("iFruit VISE input unavailable: {e}"),
                    );
                }
            }
            _ => (),
        }
    });
}

pub(crate) fn register(host: Host, bridge: &Arc<Bridge>) {
    if !CREATED.load(Ordering::Acquire) {
        prune_stages(Path::new(host.data_dir()));
    }
    plugin::register(host, bridge);
    if host.events().subscribe(STAGE, stage, 0).is_some() {
        host.events().emit(STAGE, "0", EVENT_DEFERRED);
    }
}

pub(crate) fn shutdown(host: Host) {
    if !CREATED.swap(false, Ordering::Acquire) {
        return;
    }
    let temp = PathBuf::from(host.data_dir()).join(format!("phone-input-{}", std::process::id()));
    remove_stage(&temp);
}

fn prune_stages(data: &Path) {
    // An existing directory for our own PID predates this session. Never
    // infer that another PID is dead from age or an inaccessible procfs.
    let procfs = Path::new("/proc");
    if !procfs.join("self").is_dir() || data.is_symlink() {
        return;
    }
    let Ok(entries) = fs::read_dir(data) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(suffix) = name.to_str().and_then(|n| n.strip_prefix("phone-input-")) else {
            continue;
        };
        let Ok(pid) = suffix.parse::<u32>() else {
            continue;
        };
        if pid == 0 || pid.to_string() != suffix {
            continue;
        }
        if pid == std::process::id() || matches!(procfs.join(suffix).try_exists(), Ok(false)) {
            remove_stage(&entry.path());
        }
    }
}

fn remove_stage(temp: &Path) {
    // Share the shutdown allowlist with crash recovery. Do not descend
    // through links, even when an old directory contains a linked lib.
    if !fs::symlink_metadata(temp).is_ok_and(|m| m.is_dir()) {
        return;
    }
    let extra = [
        vicenet::PATH,
        "lib/ifruit_phone.luau",
        "helpme.luau",
        "vise_phone_folder.luau",
        "vicegarage_app_vicegarage.luau",
        "vicegarage_app_vicegarageboats.luau",
        "vicegarage_app_vicegaragepics.luau",
        "vicegarageboats_hoes.luau",
        "contractor.luau",
        "lib/contractor_screen.luau",
        "lib/contractor_carlist.luau",
        "lib/ifruit_contractor_list.luau",
        "lib/ifruit_contractor_keys.luau",
    ];
    let lib = temp.join("lib");
    let real_lib = fs::symlink_metadata(&lib).is_ok_and(|m| m.is_dir());
    for path in APPS
        .iter()
        .map(|(_, path, _)| *path)
        .chain(marv::OUTPUTS)
        .chain([estate::PATH, trap_offer::DROPOFF])
        .chain(extra)
    {
        if path.starts_with("lib/") && !real_lib {
            continue;
        }
        let file = temp.join(path);
        if fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
            let _ = fs::remove_file(file);
        }
    }
    let _ = fs::remove_dir(lib);
    let _ = fs::remove_dir(temp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_recovers_crashed_and_reused_pids_without_touching_live_or_linked_files() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("ifruit-prune-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let stage = |pid: u32| root.join(format!("phone-input-{pid}"));
        let reuse = stage(std::process::id());
        let stale = stage(u32::MAX);
        let live = stage(1);
        let unknown = root.join("phone-input-backup");
        let outside = root.join("outside");
        for dir in [&reuse, &stale, &live, &unknown, &outside] {
            fs::create_dir_all(dir.join("lib")).unwrap();
            fs::write(dir.join("lib/ifruit_phone.luau"), MODULE).unwrap();
            fs::write(dir.join("palmshift_rt.luau"), "test").unwrap();
            fs::write(dir.join(vicenet::PATH), "test").unwrap();
            for file in marv::OUTPUTS {
                fs::write(dir.join(file), "test").unwrap();
            }
        }
        symlink(&outside, stage(u32::MAX - 1)).unwrap();
        let partial = stage(u32::MAX - 2);
        fs::create_dir(&partial).unwrap();
        symlink(outside.join("lib"), partial.join("lib")).unwrap();
        fs::write(partial.join("mine"), "keep").unwrap();
        prune_stages(&root);
        assert!(!stale.exists());
        fs::create_dir(&reuse).expect("reused PID must be able to stage");
        assert!(partial.join("mine").is_file() && partial.join("lib").is_symlink());
        for dir in [&outside, &live, &unknown] {
            assert!(dir.join("lib/ifruit_phone.luau").is_file());
            assert!(dir.join("palmshift_rt.luau").is_file());
            assert!(dir.join(vicenet::PATH).is_file());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_and_missing_anchors_fail_without_edits() {
        for text in ["", "menu menu"] {
            let mut s = text.to_owned();
            assert!(edit(&mut s, "menu", "other").is_none());
            assert_eq!(s, text);
        }
        assert!(!supported("helpme.luau", "-- edited"));
        assert!(!supported("another_mod.luau", MODULE));
    }

    // The third-party sources stay outside this repository. Use a disposable
    // staging folder so this check never updates an installation or its data.
    #[test]
    #[ignore = "requires IFRUIT_VISE_TEST_MODS with the supported mods installed"]
    fn installed_adapters_and_unknown_revision_fallback() {
        let mods = PathBuf::from(std::env::var_os("IFRUIT_VISE_TEST_MODS").unwrap());
        let stage = std::env::temp_dir().join(format!("ifruit-overlay-{}", std::process::id()));
        fs::create_dir(&stage).unwrap();
        fs::create_dir(stage.join("lib")).unwrap();
        assert!(overlays(&mods, &stage).is_empty());
        for (id, path) in [
            ("vise", "vise_phone_folder.luau"),
            ("vise", "lib/list_menu_helpers.luau"),
            ("vicegarage", "vicegarage_app_vicegarage.luau"),
            ("help-me", "helpme.luau"),
            ("the-contractor", "contractor.luau"),
            ("the-contractor", "lib/contractor_screen.luau"),
            ("the-contractor", "lib/contractor_carlist.luau"),
        ] {
            let original = mods.join(id).join("scripts").join(path);
            fs::copy(original, stage.join(path)).unwrap();
        }
        let all = overlays(&mods, &stage);
        assert_eq!(all.len(), 7);
        let keys = "lib/contractor_keys.luau";
        let private = "lib/ifruit_contractor_keys.luau";
        let original = mods.join("the-contractor/scripts").join(keys);
        fs::copy(&original, stage.join(keys)).unwrap();
        fs::write(stage.join(private), "-- unrelated").unwrap();
        assert_eq!(overlays(&mods, &stage), all);
        fs::remove_file(stage.join(private)).unwrap();
        fs::write(stage.join(keys), "-- custom").unwrap();
        assert_eq!(overlays(&mods, &stage), all);
        fs::copy(original, stage.join(keys)).unwrap();
        let all = overlays(&mods, &stage);
        assert_eq!(all.len(), 8);
        assert!(!all.iter().any(|(path, _)| *path == keys));
        assert!(
            all.iter()
                .all(|(path, _)| *path != "lib/list_menu_helpers.luau")
        );
        // The replays below isolate individual handlers. Also compile the
        // assembled app, including the caller that connects those handlers.
        if let Some(compiler) = std::env::var_os("IFRUIT_LUAU_COMPILE") {
            let script = stage.join("check-adapter.luau");
            for (path, source) in &all {
                fs::write(&script, source).unwrap();
                let result = std::process::Command::new(&compiler)
                    .arg(&script)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{path}: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            fs::remove_file(script).unwrap();
        }
        if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
            let adapted = |name| {
                all.iter()
                    .find(|(path, _)| *path == name)
                    .unwrap()
                    .1
                    .as_str()
            };
            let replay = |file: &str, exercise: String| {
                let file = stage.join(file);
                fs::write(&file, exercise.replace("-- INSERT SDK", MODULE)).unwrap();
                assert!(
                    std::process::Command::new(&luau)
                        .arg(file)
                        .status()
                        .unwrap()
                        .success()
                );
            };
            replay(
                "test-help-me.luau",
                include_str!("../../tests/help-me.luau").replace("-- INSERT PLAY", {
                    let source = adapted("helpme.luau");
                    let start = source.find("local last_sound:").unwrap();
                    let end = source.find("local function me():").unwrap();
                    &source[start..end]
                }),
            );
            replay(
                "test-help-me-label.luau",
                include_str!("../../tests/help-me-label.luau").replace("-- INSERT TILE", {
                    let source = adapted("helpme.luau");
                    let start = source.find("local SETTINGS_APP =").unwrap();
                    let end = source
                        .find(r#"-- The "Tow Truck" contact (both ways"#)
                        .unwrap();
                    &source[start..end]
                }),
            );
            replay(
                "test-contractor-lists.luau",
                include_str!("../../tests/contractor-lists.luau")
                    .replace("-- INSERT LIST", adapted("lib/ifruit_contractor_list.luau"))
                    .replace("-- INSERT CAR", adapted("lib/contractor_carlist.luau")),
            );
            replay(
                "test-screen.luau",
                include_str!("../../tests/contractor.luau")
                    .replace("-- INSERT KEYS", adapted(private))
                    .replace(
                        "-- INSERT SCREEN",
                        adapted("lib/contractor_screen.luau")
                            .trim_end()
                            .strip_suffix("return M")
                            .unwrap(),
                    ),
            );
            replay(
                "test-contractor-sms.luau",
                include_str!("../../tests/contractor-sms.luau").replace("-- INSERT NOTICES", {
                    let source = adapted("contractor.luau");
                    let start = source.find("local tips, tip_id").unwrap();
                    let end = source.find("local function compass(").unwrap();
                    &source[start..end]
                }),
            );
            replay(
                "test-folder.luau",
                include_str!("../../tests/folder.luau")
                    .replace("-- INSERT SCRIPT", adapted("vise_phone_folder.luau")),
            );
        }
        fs::write(stage.join("lib/contractor_screen.luau"), "-- custom").unwrap();
        let remaining = overlays(&mods, &stage);
        assert_eq!(remaining.len(), 3);
        assert!(
            remaining
                .iter()
                .all(|(path, _)| !path.contains("contractor"))
        );
        fs::remove_dir_all(stage).unwrap();
    }

    // Boats and Pics can each own the phone without the base mod. Keep this
    // separate so the usual installed_adapters check needs neither add-on.
    #[test]
    #[ignore = "requires IFRUIT_VISE_TEST_MODS with ViceGarage, Boats and Pics"]
    fn installed_vicegarage_family() {
        use std::os::unix::fs::DirBuilderExt;

        let mods = PathBuf::from(std::env::var_os("IFRUIT_VISE_TEST_MODS").unwrap());
        let stage = std::env::temp_dir().join(format!("ifruit-garage-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
        let stage_provider = |id: &str, path: &str| {
            let source = read(&mods.join(id).join("scripts").join(path)).unwrap();
            fs::write(stage.join(path), &source).unwrap();
            source
        };
        let providers = [
            ("vicegarage", "vicegarage_app_vicegarage.luau"),
            ("vicegarage-boats", "vicegarage_app_vicegarageboats.luau"),
            ("vicegarage-pics", "vicegarage_app_vicegaragepics.luau"),
        ];
        for (id, path) in providers {
            let source = stage_provider(id, path).replace("\r\n", "\n");
            let staged = stage.join(path);
            for (_, other) in providers {
                assert_eq!(supported(other, &source), other == path, "{id} as {other}");
            }
            assert!(!supported(path, &format!("{source}\n-- local edit")));
            let files = overlays(&mods, &stage);
            assert_eq!(files.len(), 1, "{id} alone");
            let (name, adapted) = &files[0];
            assert_eq!(*name, path);
            // The original metadata identifies the elected app and its artwork.
            assert!(source.lines().take(3).eq(adapted.lines().take(3)));
            assert_eq!(
                adapted
                    .matches("handset.poll(surface, layout, waiting)")
                    .count(),
                1
            );
            assert!(!supported(path, adapted));

            // Optional syntax check with luau-compile. Never run the mod.
            if let Some(compiler) = std::env::var_os("IFRUIT_LUAU_COMPILE") {
                fs::write(&staged, adapted).unwrap();
                let result = std::process::Command::new(compiler)
                    .arg(&staged)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{path}: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            fs::remove_file(staged).unwrap();
        }
        for (id, path) in providers {
            stage_provider(id, path);
        }
        assert_eq!(overlays(&mods, &stage).len(), 3);
        // A different script winning one staging collision leaves its siblings intact.
        fs::write(stage.join(providers[1].1), "-- another provider").unwrap();
        let remaining = overlays(&mods, &stage);
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().all(|(path, _)| *path != providers[1].1));
        // The separate delivery tile is independent of the garage election.
        let delivery = "vicegarageboats_hoes.luau";
        let boat = stage_provider("vicegarage-boats", delivery);
        let active = overlays(&mods, &stage);
        assert_eq!(active.len(), 3);
        let (_, adapted) = active.iter().find(|(path, _)| *path == delivery).unwrap();
        assert!(adapted.contains("handset.step(surface, layout, pageKey()"));
        assert!(adapted.contains("handset.poll(surface, layout, true)"));
        if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
            let script = stage.join("test-boat.luau");
            let exercise = boat::REPLAY
                .replace("-- INSERT SDK", MODULE)
                .replace("-- INSERT BOAT", adapted);
            fs::write(&script, exercise).unwrap();
            let result = std::process::Command::new(luau).arg(&script).status();
            fs::remove_file(script).unwrap();
            assert!(result.unwrap().success(), "{delivery}");
        }
        for event in ["order", "route"] {
            let call = format!(r#"send("{event}","#);
            assert_eq!(boat.matches(&call).count(), 1);
            assert_eq!(adapted.matches(&call).count(), 1);
        }
        assert!(!supported(delivery, &format!("{boat}\n-- changed")));
        fs::write(stage.join(delivery), "-- custom").unwrap();
        assert_eq!(overlays(&mods, &stage), remaining);
        fs::remove_dir_all(stage).unwrap();
    }

    #[test]
    fn unknown_private_menus_are_never_adapted() {
        for &(_, path, adapt) in APPS {
            assert!(adapt(path, "-- private changes").is_none());
            assert!(adapt("unrelated.luau", MODULE).is_none());
        }
    }

    #[test]
    #[ignore = "requires IFRUIT_VISE_TEST_MODS with the extended catalog apps"]
    fn installed_catalog_apps() {
        use std::os::unix::fs::DirBuilderExt;
        let mods = PathBuf::from(std::env::var_os("IFRUIT_VISE_TEST_MODS").unwrap());
        let stage = std::env::temp_dir().join(format!("ifruit-apps-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
        fs::create_dir(stage.join("lib")).unwrap();
        for &(id, path, adapt) in APPS {
            let src = mods.join(id).join("scripts").join(path);
            let original = read(&src).unwrap().replace("\r\n", "\n");
            let file = stage.join(path);
            fs::copy(&src, &file).unwrap();
            assert!(
                adapt(path, &format!("{original}\n-- private")).is_none(),
                "{id}"
            );
            assert!(adapt("unrelated.luau", &original).is_none(), "{id}");
            let files = overlays(&mods, &stage);
            assert_eq!(files.len(), 1, "{id}");
            let (name, adapted) = &files[0];
            assert_eq!(*name, path);
            let marker = match path {
                "lib/phone_comms.luau" | trap_ring::PATH => "ifruit:ring_v1",
                _ => "ifruit_phone",
            };
            assert!(adapted.contains(marker));
            if id == "palmshift" {
                assert!(adapted.contains("press(0xDB,"));
            }
            assert!(adapt(path, adapted).is_none());
            fs::write(&file, adapted).unwrap();
            if let Some(compiler) = std::env::var_os("IFRUIT_LUAU_COMPILE") {
                let result = std::process::Command::new(compiler)
                    .arg(&file)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{id} {path}: {}{}",
                    String::from_utf8_lossy(&result.stderr),
                    String::from_utf8_lossy(&result.stdout)
                );
            }
            let harness = match id {
                "vise" => Some(comms::HARNESS),
                "vise-trailer" => Some(include_str!("../../tests/trailer.luau")),
                "flatbed-bros" => Some(include_str!("../../tests/flatbed.luau")),
                "fruitbridge" => Some(include_str!("../../tests/fruitbridge.luau")),
                "vi-stance" => Some(include_str!("../../tests/stance.luau")),
                "palmshift" => Some(include_str!("../../tests/palmshift.luau")),
                "vicehustling" if path == trap_ring::PATH => Some(trap_ring::HARNESS),
                "vicehustling" if path == trap_offer::PATH => {
                    Some(include_str!("../../tests/trap-offer.luau"))
                }
                "vicehustling" => Some(include_str!("../../tests/trap.luau")),
                "real-garages-vi" => Some(include_str!("../../tests/sunshine.luau")),
                _ => None,
            };
            if let (Some(harness), Some(luau)) = (harness, std::env::var_os("IFRUIT_LUAU")) {
                let mut exercise = harness
                    .replace("-- INSERT SDK", MODULE)
                    .replace("-- INSERT SCRIPT", adapted);
                if id == "palmshift" {
                    let scaled = original.contains("local basePrices,pricePercent=");
                    exercise = format!("local scaled = {scaled}\n{exercise}");
                }
                if id == "vise-trailer" {
                    let begin = adapted.find("do\n    local ok, handset = pcall").unwrap();
                    let end = adapted.find("local function app_step(dt: number)").unwrap();
                    let core = mods.join(id).join("scripts/lib/vise_trailer_core.luau");
                    exercise = exercise
                        .replace("-- INSERT HANDLER", &adapted[begin..end])
                        .replace("-- INSERT CORE", &read(&core).unwrap());
                }
                if id == "real-garages-vi" {
                    let clamps = original.contains("if msg.w >= W then msg.w else W");
                    exercise = format!("local clamps = {clamps}\n{exercise}");
                    let lib = mods.join(id).join("scripts/lib");
                    for (marker, name) in [
                        ("-- INSERT BUTTONS", "real_garages_buttons.luau"),
                        ("-- INSERT INPUT", "real_garages_input.luau"),
                    ] {
                        if exercise.contains(marker) {
                            let dependency = read(&lib.join(name)).unwrap_or_else(|| {
                                panic!("Missing Real Garages VI scripts/lib/{name}. Use the complete installed mod with its matching libraries.")
                            });
                            exercise = exercise.replace(marker, &dependency);
                        }
                    }
                }
                fs::write(&file, exercise).unwrap();
                let status = std::process::Command::new(luau)
                    .arg(&file)
                    .status()
                    .unwrap();
                assert!(status.success(), "{id} controller");
            }
            assert!(overlays(&mods, &stage).is_empty());
            assert_eq!(read(&src).unwrap().replace("\r\n", "\n"), original);
            fs::remove_file(file).unwrap();
        }
        let mail_count = marv::test_installed(&mods, &stage);
        for &(id, path, _) in APPS {
            fs::copy(mods.join(id).join("scripts").join(path), stage.join(path)).unwrap();
        }
        let dropoff = trap_offer::DROPOFF;
        let src = mods.join("vicehustling/scripts").join(dropoff);
        fs::copy(&src, stage.join(dropoff)).unwrap();
        let together = overlays(&mods, &stage);
        assert_eq!(together.len(), APPS.len() + mail_count + 1);
        let (_, delivery) = together.iter().find(|(path, _)| *path == dropoff).unwrap();
        // Without the supported Search producer neither consumer should
        // change its normal keyboard handling, even with TRAP installed.
        fs::remove_file(stage.join("palmshift_rt.luau")).unwrap();
        let standalone = overlays(&mods, &stage);
        assert!(standalone.iter().any(|(path, script)| {
            *path == dropoff
                && script.contains(trap_route::TOPIC)
                && !script.contains("ifruit:palmshift_search_v1")
        }));
        assert!(standalone.iter().any(|(path, script)| {
            *path == trap_offer::PATH && !script.contains("ifruit:palmshift_search_v1")
        }));
        fs::copy(
            mods.join("palmshift/scripts/palmshift_rt.luau"),
            stage.join("palmshift_rt.luau"),
        )
        .unwrap();
        let custom = read(&src).unwrap() + "\n-- private";
        assert!(trap_offer::dropoff(custom.clone(), true).is_none());
        fs::write(stage.join(dropoff), custom).unwrap();
        assert!(
            !overlays(&mods, &stage)
                .iter()
                .any(|(path, _)| *path == dropoff)
        );
        let (_, palm) = together
            .iter()
            .find(|(path, _)| *path == "palmshift_rt.luau")
            .unwrap();
        assert!(!palm.contains("0xDB,") && !palm.contains(",219}"));
        if let Some(luau) = std::env::var_os("IFRUIT_LUAU") {
            let block = |start: &str| {
                let body = &delivery[delivery.find(start).unwrap()..];
                &body[..body.find("\nend\n").unwrap() + 4]
            };
            let delivery_keys = include_str!("../../tests/trap-shortcuts.luau")
                .replace("-- INSERT TIMER", block("local function tell_time()"))
                .replace(
                    "-- INSERT END",
                    block("local function end_job(result, text)"),
                )
                .replace(
                    "-- INSERT UNLOAD",
                    &delivery[delivery.rfind("pcall(vise.on_unload, function()").unwrap()..],
                )
                .replace(
                    "-- INSERT LISTENERS",
                    &delivery[delivery.find("local pv_drop_hits").unwrap()
                        ..delivery.find("vise.log(TAG .. \"loaded\")").unwrap()],
                )
                .replace(
                    "-- INSERT DISPATCH",
                    &delivery[delivery.find("local act = want").unwrap()
                        ..delivery.find("if (arrest ~= nil or taken ~= nil)").unwrap()],
                );
            let (_, orders) = together
                .iter()
                .find(|(path, _)| *path == trap_offer::PATH)
                .unwrap();
            let replies = include_str!("../../tests/trap-offer.luau")
                .replace("-- INSERT SDK", MODULE)
                .replace("-- INSERT SCRIPT", orders);
            let exercise = include_str!("../../tests/palmshift.luau")
                .replace("-- INSERT SDK", MODULE)
                .replace("-- INSERT SCRIPT", palm);
            let file = stage.join("together.luau");
            let scaled = palm.contains("local basePrices,pricePercent=");
            fs::write(
                &file,
                format!("local scaled, sharedKeys = {scaled}, true\n{exercise}\n{replies}\n{delivery_keys}"),
            )
            .unwrap();
            assert!(
                std::process::Command::new(luau)
                    .arg(file)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        fs::remove_dir_all(stage).unwrap();
    }
}
