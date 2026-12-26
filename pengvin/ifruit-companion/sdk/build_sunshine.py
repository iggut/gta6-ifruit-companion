#!/usr/bin/env python3
"""Build a separate Real Garages VI 0.17.2 mod with Sunshine phone controls."""
import argparse
import hashlib
import io
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
import zipfile

from build_pandamart import destination, extract, git_env, regular


SDK = Path(__file__).resolve().parent
MOD = "real-garages-vi"
COMMIT = "4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1"
PINNED = {
    MOD: "3f56dccccd7beeba8049608e1222d11b90981a3d",
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "vise-bridge": "2a8c1ca7e54b3b06979a238f682cf395920f8a81",
    # The standalone crate has its own lockfile. Its two path dependencies
    # inherit their versions, lints and dependency metadata from this workspace.
    "Cargo.toml": "b1c056ac9c3253413f5404e86501cd5f50dfaac9",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
}
FILES = ("mod.toml", "README.md", "LICENSE", "LICENSE-Gelasio-OFL.txt",
         "LICENSE-Kerosene.txt", "LICENSE-Selawik-OFL.txt", "LICENSE-VISE.txt",
         "LICENSE-phone-kit.txt", "LICENSE-rust-libraries.txt")
ZIP_SIZE = 1_450_485
ZIP_SHA256 = "4e2a7e83b6c44828654c0776781248862ae8c387887ad842d30b737b12a96c2a"


def release_files(archive, source):
    """Use only the catalog's upstream scripts/lib and phone-kit notice."""
    with regular(archive).open("rb") as file:
        data = file.read(ZIP_SIZE + 1)
    if len(data) != ZIP_SIZE or hashlib.sha256(data).hexdigest() != ZIP_SHA256:
        raise ValueError("Expected the original real-garages-vi-0.17.2.zip from korpsicle")
    modules = source / "scripts/lib"
    modules.mkdir()
    with zipfile.ZipFile(io.BytesIO(data)) as release:
        for item in release.infolist():
            if not item.filename.startswith("scripts/lib/"):
                continue
            if (not re.fullmatch(r"scripts/lib/real_garages_[a-z0-9_]+\.luau", item.filename)
                    or stat.S_IFMT(item.external_attr >> 16) not in (0, stat.S_IFREG)):
                raise ValueError(f"Unexpected script entry {item.filename!r}")
            with (source / item.filename).open("xb") as out:
                out.write(release.read(item))
        if len(list(modules.iterdir())) != 32 or not (modules / "real_garages_core.luau").is_file():
            raise ValueError("Incomplete Real Garages VI scripts/lib")
        return release.read("third_party/phone-kit/NOTICE.md")


def script_manifest(source):
    # The companion recognizes the unmodified Luau script by hash. Preserve
    # all entry points, upstream modules and Sunshine image assets together.
    return {p.relative_to(source): hashlib.sha256(regular(p).read_bytes()).digest()
            for p in (source / "scripts").rglob("*") if not p.is_dir()}


def build(catalog, archive, output):
    catalog = Path(catalog).expanduser().resolve(strict=True)
    output = destination(output, catalog)
    if output.exists() or not output.parent.is_dir():
        raise ValueError(f"Provide a NEW mod folder under an existing directory, got {output}")
    patch = regular(SDK / "real-garages-vi-0.17.2.patch").read_bytes()
    with tempfile.TemporaryDirectory(prefix="ifruit-sunshine-") as tmp:
        root = Path(tmp)
        source = root / MOD
        target = root / "target"
        extract(catalog, root, COMMIT, PINNED, executable_files={f"{MOD}/tests/luau/run.sh"})
        notice = release_files(Path(archive).expanduser(), source)
        runtime = script_manifest(source)
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
        subprocess.run(["git", "apply", f"--directory={MOD}"], cwd=root, input=patch,
                       env=env, check=True)
        if any(p.is_symlink() for p in root.rglob("*")):
            raise ValueError("Refusing a symlink in the patched source")
        # RGVI_PREVIEW makes the tests write screenshots outside the build.
        for key in ("RGVI_PREVIEW", "RUSTUP_TOOLCHAIN", "CARGO_BUILD_TARGET",
                    "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
            env.pop(key, None)
        env.update(CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
        # Include the integration tests against the fake VISE and C++ plugin.
        for command in ("test", "build"):
            subprocess.run(["cargo", command, "--offline", "--locked", "--profile", "quick"],
                           cwd=source, env=env, check=True)

        library = regular(target / "quick/libreal_garages_vi.so")
        with library.open("rb") as binary:
            if binary.read(4) != b"\x7fELF":
                raise ValueError("Expected a Linux libreal_garages_vi.so")
        if any(p.is_symlink() for p in (target, library.parent, source)) or any(
                p.is_symlink() for p in source.rglob("*")):
            raise ValueError("Unsafe mod contents")
        if script_manifest(source) != runtime:
            raise ValueError("The build changed or lost Sunshine scripts or assets")
        with tempfile.TemporaryDirectory(prefix=".sunshine-", dir=output.parent) as stage:
            package = Path(stage) / MOD
            package.mkdir()
            for name in FILES:
                shutil.copy2(regular(source / name), package / name)
            shutil.copy2(regular(root / "sdk/pengvin-mod/LICENSE"), package / "LICENSE-pengvin-mod-MIT.txt")
            shutil.copy2(regular(SDK.parent / "LICENSE"), package / "LICENSE-GPL-3.0.txt")
            (package / "NOTICE-phone-kit.md").write_bytes(notice)
            shutil.copy2(library, package / library.name)
            shutil.copytree(source / "scripts", package / "scripts")
            if output.exists() or output.is_symlink():
                raise FileExistsError(output)
            package.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     epilog="Requires cached Cargo dependencies, Rust 1.100.1 "
                                     "and a C++20 compiler. Builds offline.")
    parser.add_argument("catalog", type=Path, help="local community catalog repository")
    parser.add_argument("archive", type=Path, help="original real-garages-vi-0.17.2.zip from korpsicle")
    parser.add_argument("output", type=Path, help="new mod folder, e.g. /tmp/test-profile/real-garages-vi")
    args = parser.parse_args()
    try:
        build(args.catalog, args.archive, args.output)
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built Real Garages VI with Sunshine controls in {args.output}")


if __name__ == "__main__":
    main()
