#!/usr/bin/env python3
"""Build a separate ViceNet PengVIn mod with iFruit phone controls."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile

from build_pandamart import destination, extract, git_env, regular


SDK = Path(__file__).resolve().parent
MOD = "vicenet"
# The mod uses its own lockfile. The two path dependencies inherit
# package metadata and dependencies from the selected catalog commit.
TOOLCHAIN = "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265"
RELEASES = {
    "2.2.3": ("4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1", {
        MOD: "20625e9a7b101fae38284eaf2cdbeedafb0e950a",
        "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
        "vise-bridge": "2a8c1ca7e54b3b06979a238f682cf395920f8a81",
        "Cargo.toml": "b1c056ac9c3253413f5404e86501cd5f50dfaac9",
        "rust-toolchain.toml": TOOLCHAIN,
    }),
    "2.2.40": ("0f156c3220d27042a2ae5715fb738388c809773a", {
        MOD: "6dc36cf1269c72d789c3bf94c534a2827a46d0c3",
        "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
        "vise-bridge": "edaef26c6e4588fe14baf80c16187bec1c2dabbb",
        "Cargo.toml": "d87d650f3db56edabbbb0e5f7126c10be84a44a5",
        "rust-toolchain.toml": TOOLCHAIN,
    }),
    "2.3.2": ("674a586f9862bf3a91a8e19b49a81423c0321396", {
        MOD: "4283307679be7838391809820995b633df09a9d4",
        "sdk": "08178657e9829506496f8416448bf1bc12ffbfa0",
        "vise-bridge": "edaef26c6e4588fe14baf80c16187bec1c2dabbb",
        "Cargo.toml": "2d97ac3994c1577648fa88a0fd74dca7a4efea04",
        "rust-toolchain.toml": TOOLCHAIN,
    }),
}
FILES = ("mod.toml", "README.md", "third_party/modmee/LICENSE", "third_party/modmee/NOTICE.md")
LAUNCHER = "ViceNet/run-companion.sh"
PHONE_FILES = {
    "scripts/lib/vicenet_phone_screen.luau",
    "ViceNet/companion/game.go",
    "ViceNet/companion/link_other.go",
    "ViceNet/companion/phoneapp.go",
    "ViceNet/companion/ui.go",
    "ViceNet/companion/ifruit_touch.go",
    "ViceNet/companion/ifruit_touch_test.go",
}


def runtime_files(source):
    """Snapshot only the mod files, scripts, companion sources and bundled data."""
    files = [source / name for name in FILES]
    for name in ("scripts", "ViceNet"):
        files.extend(p for p in (source / name).rglob("*") if not p.is_dir())
    return {p.relative_to(source): hashlib.sha256(regular(p).read_bytes()).digest() for p in files}


def prepare_source(catalog, root, version):
    if version not in RELEASES:
        raise ValueError(f"Unsupported ViceNet version {version}")
    commit, pinned = RELEASES[version]
    source = root / MOD
    extract(catalog, root, commit, pinned, executable_files=(f"{MOD}/{LAUNCHER}",))
    original = runtime_files(source)
    env = git_env()
    env["GIT_CEILING_DIRECTORIES"] = str(root.parent)

    def apply_patch(name, *exclude):
        patch = regular(SDK / name).read_bytes()
        subprocess.run(["git", "apply", f"--directory={MOD}", *exclude], cwd=root,
                       input=patch, env=env, check=True)

    if version != "2.2.3":
        # Reuse the shared bridge and tests. The two upstream files below
        # changed their contact format and notification path in 2.2.40.
        apply_patch("vicenet-2.2.3.patch", f"--exclude={MOD}/port/vicenet.cpp",
                    f"--exclude={MOD}/ViceNet/companion/phoneapp.go")
        apply_patch("vicenet-2.2.40.patch")
    else:
        apply_patch("vicenet-2.2.3.patch")
    if any(p.is_symlink() for p in root.rglob("*")):
        raise ValueError("Refusing a symlink in the patched source")
    runtime = runtime_files(source)
    # Preserve the disabled manifest, launcher, data and original notices.
    for path in original.keys() | runtime.keys():
        if path.as_posix() in PHONE_FILES and path in runtime:
            continue
        if original.get(path) != runtime.get(path):
            raise ValueError(f"Unexpected change to ViceNet runtime file {path}")

    return runtime


def build(catalog, output, version="2.2.3"):
    catalog = Path(catalog).expanduser().resolve(strict=True)
    output = destination(output, catalog)
    if output.exists() or not output.parent.is_dir():
        raise ValueError(f"Provide a NEW mod folder under an existing directory, got {output}")
    with tempfile.TemporaryDirectory(prefix="ifruit-vicenet-") as tmp:
        root = Path(tmp)
        source = root / MOD
        target = root / "target"
        runtime = prepare_source(catalog, root, version)
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
        for key in ("VICENET_SOCK", "VICENET_MOCK", "RUSTUP_TOOLCHAIN", "CARGO_BUILD_TARGET",
                    "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR", "GOFLAGS", "GOCACHEPROG"):
            env.pop(key, None)
        env.update(CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0",
                   GOENV="off", GOWORK="off", GOTOOLCHAIN="local", GOPROXY="off", GOSUMDB="off",
                   CGO_ENABLED="0", GOCACHE=str(root / "go-cache"))
        checker = root / "ifruit-touch-test"
        subprocess.run(["c++", "-std=c++17", "-Wall", "-Wextra", "-Werror",
                        "port/ifruit_touch_test.cpp", "-o", str(checker)], cwd=source, env=env, check=True)
        subprocess.run([str(checker)], cwd=source, env=env, check=True)
        # Use the same native port as build.rs. The host test links only
        # the callbacks under test and supplies a fake pipe and local input.
        host = root / "ifruit-touch-host-test"
        subprocess.run(["c++", "-std=c++17", "-DPENGVIN_NATIVE=1", "-ffunction-sections",
                        "-fdata-sections", "-Wl,--gc-sections", "-Iport", "-Ithird_party",
                        "-Ithird_party/vicehook", "-I../vise-bridge/sdk/include",
                        "-I../sdk/pengvin-mod/include", "port/ifruit_touch_host_test.cpp",
                        "-o", str(host)], cwd=source, env=env, check=True)
        subprocess.run([str(host)], cwd=source, env=env, check=True)
        companion = source / "ViceNet/companion"
        regular(companion / "ifruit_touch.go")
        regular(companion / "ifruit_touch_test.go")
        subprocess.run(["go", "test", ".", "-run", "^TestIFruit"], cwd=companion, env=env, check=True)
        # The upstream fake host needs short, private Unix socket paths even
        # when the caller builds under a long TMPDIR. Never use a live socket.
        with tempfile.TemporaryDirectory(prefix="vn-", dir="/tmp") as sockets:
            subprocess.run(["cargo", "test", "--offline", "--locked", "--release"], cwd=source,
                           env=dict(env, TMPDIR=sockets, XDG_RUNTIME_DIR=sockets), check=True)
        subprocess.run(["cargo", "build", "--offline", "--locked", "--release"],
                       cwd=source, env=env, check=True)

        library = target / "release/libvicenet.so"
        if any(p.is_symlink() for p in (target, library.parent, source)) or any(
                p.is_symlink() for p in source.rglob("*")):
            raise ValueError("Unsafe mod contents")
        with regular(library).open("rb") as binary:
            if binary.read(4) != b"\x7fELF":
                raise ValueError("Expected a Linux libvicenet.so")
        if runtime_files(source) != runtime:
            raise ValueError("The build changed the ViceNet runtime files")
        with tempfile.TemporaryDirectory(prefix=".vicenet-", dir=output.parent) as stage:
            package = Path(stage) / MOD
            package.mkdir()
            for name in runtime:
                dest = package / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(regular(source / name), dest)
            # Extraction strips the executable bit. Restore it in the finished mod only.
            (package / LAUNCHER).chmod(0o755)
            shutil.copy2(regular(root / "sdk/pengvin-mod/LICENSE"), package / "LICENSE-pengvin-mod-MIT.txt")
            shutil.copy2(regular(SDK / "LICENSE-ViceNet-MIT.txt"), package / "LICENSE-ViceNet-MIT.txt")
            shutil.copy2(regular(SDK.parent / "LICENSE"), package / "LICENSE-GPL-3.0.txt")
            shutil.copy2(library, package / library.name)
            if output.exists() or output.is_symlink():
                raise FileExistsError(output)
            package.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     epilog="Requires cached Cargo dependencies, Rust 1.100.1, "
                                     "a C++17 compiler and Go 1.24 or later. Builds offline.")
    parser.add_argument("catalog", type=Path, help="local community catalog repository")
    parser.add_argument("output", type=Path, help="new mod folder, e.g. /tmp/test-profile/vicenet")
    parser.add_argument("--version", choices=RELEASES, default="2.2.3",
                        help="default 2.2.3. Experimental 2.2.40 and 2.3.2 builds are for isolated testing only.")
    args = parser.parse_args()
    try:
        if args.version != "2.2.3":
            print("Experimental build for isolated testing only. Use VISE with the native layout "
                  "fix from catalog commit 10fb250. Older and corrected builds both report 1.1.0. "
                  "The player back weapon hint is omitted.")
        build(args.catalog, args.output, args.version)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built ViceNet {args.version} with iFruit phone controls in {args.output}")


if __name__ == "__main__":
    main()
