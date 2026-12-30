// The launcher builds a single cdylib. Embed the Linux helper so a verified
// prebuilt needs neither Go nor an executable bit preserved by an unpacker.
use std::{env, path::PathBuf, process::Command};

fn main() {
    // Only the Vodka source kit declares this feature in its host manifest.
    println!("cargo:rustc-check-cfg=cfg(feature, values(\"standalone\"))");
    println!("cargo:rerun-if-changed=native");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ifruit-relay");
    let status = Command::new("go")
        .current_dir("native")
        .env("CGO_ENABLED", "0")
        .env("GOOS", "linux")
        .env("GOARCH", "amd64")
        .args([
            "build",
            "-mod=readonly",
            "-buildvcs=false",
            "-trimpath",
            "-ldflags=-s -w",
            "-o",
        ])
        .arg(output)
        .arg(".")
        .status()
        .expect("building the native relay requires Go 1.23 or newer");
    assert!(status.success(), "native relay build failed");
}
