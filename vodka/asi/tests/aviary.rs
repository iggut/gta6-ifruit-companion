// SPDX-License-Identifier: GPL-3.0-or-later
// Run as an example inside aVIary's registry-tools to check an unpublished ZIP.
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let entry: aviary_core::model::ModEntry =
        serde_json::from_slice(&std::fs::read(&args[1]).unwrap()).unwrap();
    let issues = aviary_core::validate::check_asset(
        &entry,
        &std::env::var("IFRUIT_VERSION").unwrap(),
        std::path::Path::new(&args[2]),
    );
    assert!(issues.is_empty(), "{issues:?}");
    println!("aVIary asset check passed");
}
