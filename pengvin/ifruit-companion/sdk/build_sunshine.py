#!/usr/bin/env python3
"""Build a separate Real Garages VI mod with Sunshine phone controls."""
import argparse
import hashlib
import io
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
from typing import NamedTuple
import zipfile

from build_pandamart import destination, extract, git_env, regular


SDK = Path(__file__).resolve().parent
MOD = "real-garages-vi"
# Each ZIP is paired with one catalog snapshot. The two path dependencies
# inherit metadata from its workspace. The garage crate has its own lockfile.
COMMON = {
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
}


class Release(NamedTuple):
    commit: str
    pinned: dict
    size: int
    sha256: str
    modules: int


RELEASES = {
    "0.17.2": Release(
        "4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1",
        {**COMMON, MOD: "3f56dccccd7beeba8049608e1222d11b90981a3d",
         "vise-bridge": "2a8c1ca7e54b3b06979a238f682cf395920f8a81",
         "Cargo.toml": "b1c056ac9c3253413f5404e86501cd5f50dfaac9"},
        1_450_485, "4e2a7e83b6c44828654c0776781248862ae8c387887ad842d30b737b12a96c2a", 32),
    "0.23.1": Release(
        "25d047b56fc2f570e0f973dbab9b5905a30c6a59",
        {**COMMON, MOD: "e9b94727918f9318cbe03f5c31e89a3f93edf2e7",
         "sdk": "08178657e9829506496f8416448bf1bc12ffbfa0",
         "vise-bridge": "edaef26c6e4588fe14baf80c16187bec1c2dabbb",
         "Cargo.toml": "59b6e4f11539d5dac6de79c1403f0104aab8f6c4"},
        2_141_843, "d08c02a9aa6e990be496137455ea867d8526282c0b7ab1cab7101bf661756395", 92),
    "0.20.0": Release(
        "8c8e419bbe311e4fa19d88914a4ad8b2f41d4aaf",
        {**COMMON, MOD: "f26996c1342ca12b215f4403674ca89e88926c6c",
         "vise-bridge": "edaef26c6e4588fe14baf80c16187bec1c2dabbb",
         "Cargo.toml": "9c1b19e882d8c9b09f4732ecb812f430869f52a5"},
        2_104_294, "ff48ab3050830f2daa808c35ed153785297a847d7317cbf35e87ce27e8ca62ee", 87),
}
FILES = ("mod.toml", "README.md", "LICENSE", "LICENSE-Gelasio-OFL.txt",
         "LICENSE-Kerosene.txt", "LICENSE-Selawik-OFL.txt", "LICENSE-VISE.txt",
         "LICENSE-phone-kit.txt", "LICENSE-rust-libraries.txt")


def identify(archive):
    with regular(archive).open("rb") as file:
        data = file.read(max(r.size for r in RELEASES.values()) + 1)
    digest = hashlib.sha256(data).hexdigest()
    for version, release in RELEASES.items():
        if len(data) == release.size and digest == release.sha256:
            return version, release, data
    raise ValueError("Expected the original Real Garages VI 0.17.2, 0.20.0 or 0.23.1 ZIP from korpsicle")


def patch_source(root, version, env):
    def apply(name, exclude=()):
        patch = regular(SDK / f"{MOD}-{name}.patch").read_bytes()
        subprocess.run(["git", "apply", f"--directory={MOD}",
                        *(f"--exclude={MOD}/port/{file}" for file in exclude)],
                       cwd=root, input=patch, env=env, check=True)

    if version in ("0.20.0", "0.23.1"):
        # Reuse the touch protocol and worker. Replace only the obsolete
        # tick wiring and adapt the new starter screen and cash display.
        apply("0.17.2", ("entry.cpp", "platform.h", "rgvi_loadout.cpp"))
    if version == "0.23.1":
        # Keep the receipt protocol but use this release's startup and loadout code.
        apply("0.20.0", ("entry.cpp", "rgvi_loadout.cpp"))
    apply(version)


def release_files(data, source, modules_expected):
    """Use only the catalog's upstream scripts/lib and phone-kit notice."""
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
        if len(list(modules.iterdir())) != modules_expected or not (modules / "real_garages_core.luau").is_file():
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
    version, release, data = identify(Path(archive).expanduser())
    with tempfile.TemporaryDirectory(prefix="ifruit-sunshine-") as tmp:
        root = Path(tmp)
        source = root / MOD
        target = root / "target"
        extract(catalog, root, release.commit, release.pinned,
                executable_files={f"{MOD}/tests/luau/run.sh"})
        notice = release_files(data, source, release.modules)
        runtime = script_manifest(source)
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
        patch_source(root, version, env)
        if version in ("0.20.0", "0.23.1"):
            with (source / "src/ifruit_phone.rs").open("xb") as out:
                out.write(regular(SDK / "ifruit_phone.rs").read_bytes())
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
    parser.add_argument("archive", type=Path, help="original Real Garages VI ZIP (0.23.1, 0.20.0 or 0.17.2)")
    parser.add_argument("output", type=Path, help="new mod folder, e.g. /tmp/test-profile/real-garages-vi")
    args = parser.parse_args()
    try:
        build(args.catalog, args.archive, args.output)
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built Real Garages VI with Sunshine controls in {args.output}")


if __name__ == "__main__":
    main()
