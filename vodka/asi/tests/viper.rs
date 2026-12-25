// SPDX-License-Identifier: GPL-3.0-or-later
// Run as an example inside a clean viper-patch checkout. Pass the built
// archive, an unused directory and optionally the old VIper 0.2.9 ZIP.
use viper_patch::vise::*;
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let home = std::path::Path::new(&args[2]);
    std::fs::create_dir(home).unwrap();
    let id = "ifruit-companion";
    let filename = "ifruit-companion.zip";
    validate_mod_bytes(filename, &bytes).unwrap();
    let plan = plan_zip_mod(&bytes).unwrap();
    assert_eq!(plan.len(), 1);
    let asi = plan.get("plugins/ifruit-companion.asi").unwrap();
    validate_mod_bytes("ifruit-companion.asi", asi).unwrap();
    let root = root_dir(home);
    let active = root.join("plugins/ifruit-companion.asi");
    if let Some(path) = args.get(3) {
        let previous = std::env::var("IFRUIT_PREVIOUS").unwrap_or_else(|_| "0.2.9".into());
        install_store_mod(
            home,
            id,
            &previous,
            filename,
            &std::fs::read(path).unwrap(),
            &[],
        )
        .unwrap();
        if previous == "0.2.9" {
            assert!(root.join("plugins/ifruit-thirdperson.asi").exists());
        }
    }
    install_store_mod(
        home,
        id,
        &std::env::var("IFRUIT_VERSION").unwrap(),
        filename,
        &bytes,
        &[],
    )
    .unwrap();
    assert!(!root.join("plugins/ifruit-thirdperson.asi").exists());
    assert!(!root.join("scripts/ifruit_companion_helper.luau").exists());
    assert_eq!(&std::fs::read(&active).unwrap(), asi);
    set_mod_enabled(home, id, false, &[]).unwrap();
    assert!(!active.exists());
    set_mod_enabled(home, id, true, &[]).unwrap();
    assert_eq!(&std::fs::read(&active).unwrap(), asi);
    remove_mod(home, id, &[]).unwrap();
    assert!(!active.exists());
    println!("VIper validated and installed one ASI, toggled off/on and removed it.");
}
