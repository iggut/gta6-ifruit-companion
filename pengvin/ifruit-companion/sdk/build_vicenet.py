#!/usr/bin/env python3
"""Build a separate ViceNet 2.2.3 PengVIn mod with iFruit phone controls."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile

from build_pandamart import destination, extract, git_env, regular


SDK = Path(__file__).resolve().parent
MOD = "vicenet"
COMMIT = "4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1"
PINNED = {
    MOD: "20625e9a7b101fae38284eaf2cdbeedafb0e950a",
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "vise-bridge": "2a8c1ca7e54b3b06979a238f682cf395920f8a81",
    # The ViceNet crate has its own lockfile. Both path dependencies
    # inherit package metadata and dependencies from the catalog.
    "Cargo.toml": "b1c056ac9c3253413f5404e86501cd5f50dfaac9",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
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


def build(catalog, output):
    catalog = Path(catalog).expanduser().resolve(strict=True)
    output = destination(output, catalog)
    if output.exists() or not output.parent.is_dir():
        raise ValueError(f"Provide a NEW mod folder under an existing directory, got {output}")
    patch = regular(SDK / "vicenet-2.2.3.patch").read_bytes()
    with tempfile.TemporaryDirectory(prefix="ifruit-vicenet-") as tmp:
        root = Path(tmp)
        source = root / MOD
        target = root / "target"
        extract(catalog, root, COMMIT, PINNED, executable_files=(f"{MOD}/{LAUNCHER}",))
        original = runtime_files(source)
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
        subprocess.run(["git", "apply", f"--directory={MOD}"], cwd=root, input=patch,
                       env=env, check=True)
        if any(p.is_symlink() for p in root.rglob("*")):
            raise ValueError("Refusing a symlink in the patched source")
        runtime = runtime_files(source)
        # Preserve the disabled manifest, launcher, data and original notices.
        for path in original.keys() | runtime.keys():
            if path.as_posix() in PHONE_FILES and path in runtime:
                continue
            if original.get(path) != runtime.get(path):
                raise ValueError(f"Unexpected change to ViceNet runtime file {path}")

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
    args = parser.parse_args()
    try:
        build(args.catalog, args.output)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built ViceNet with iFruit phone controls in {args.output}")


if __name__ == "__main__":
    main()
