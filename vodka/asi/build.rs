// Keep the same runtime module tree as the standalone source kit. The ASI
// supplies an in-process relay in place of the child process supervisor.
fn main() {
    // Only the Vodka source kit declares this feature in its host manifest.
    println!("cargo:rustc-check-cfg=cfg(feature, values(\"standalone\"))");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for src in [
        "../standalone/runtime.rs",
        "../standalone/wake.rs",
        "src/managed.rs",
    ] {
        println!("cargo:rerun-if-changed={src}");
        std::fs::copy(
            src,
            out.join(std::path::Path::new(src).file_name().unwrap()),
        )
        .unwrap();
    }
    println!(
        "cargo:rustc-env=IFRUIT_PLUGIN_VERSION={}",
        env!("CARGO_PKG_VERSION")
    );
    std::fs::write(
        out.join("runtime_mod.rs"),
        "#[allow(dead_code)] #[path=\"runtime.rs\"] mod ifruit;",
    )
    .unwrap();
}
