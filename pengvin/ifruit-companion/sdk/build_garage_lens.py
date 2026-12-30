#!/usr/bin/env python3
"""Build a separate Garage Lens with iFruit vehicle previews and adjacent-row controls."""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

from build_pandamart import destination, extract, git_env, regular

SDK = Path(__file__).resolve().parent
MOD = "garage-lens"
COMMON = {
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "vise-bridge": "edaef26c6e4588fe14baf80c16187bec1c2dabbb",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
}
RELEASES = {
    "0.6.0-pengvin.1": ("0f156c3220d27042a2ae5715fb738388c809773a", {
        **COMMON,
        MOD: "7366a4a0036e9fc50e2c780d656eb22cb6041024",
        "Cargo.toml": "d87d650f3db56edabbbb0e5f7126c10be84a44a5",
    }),
    "0.6.0-pengvin.2": ("4a961c4a73d8f35ee4087bbd051fc7af230a280d", {
        **COMMON,
        MOD: "467d92f2a59af9facec623bcf4aeac79eb05db72",
        "Cargo.toml": "be847aaac195895f69008ae0efa31092d5a401af",
    }),
}


def prepare(catalog, installed, root):
    # Use the version line only to select a pin. Verify both files in full
    # before applying the adapter, even when the two scripts are identical.
    manifest = regular(installed / "mod.toml").read_bytes()
    lines = manifest.splitlines()
    matches = [pin for version, pin in RELEASES.items()
               if f'version = "{version}"'.encode() in lines]
    if len(matches) != 1:
        raise ValueError("Expected Garage Lens 0.6.0-pengvin.1 or 0.6.0-pengvin.2")
    extract(catalog, root, *matches[0])
    source = root / MOD
    script = "scripts/GarageLens.luau"
    if (manifest != regular(source / "mod.toml").read_bytes()
            or regular(installed / script).read_bytes() != regular(source / script).read_bytes()):
        raise ValueError("Installed Garage Lens manifest or script differs from the pinned release")
    env = git_env()
    env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
    patch = regular(SDK / "garage-lens-0.6.0.patch").read_bytes()
    subprocess.run(["git", "apply", "--directory=" + MOD], cwd=root, input=patch, env=env, check=True)
    if any(p.is_symlink() for p in root.rglob("*")):
        raise ValueError("Refusing symlinks in the patched source")
    with (source / "src/ifruit_phone.rs").open("xb") as out:
        out.write(regular(SDK / "ifruit_phone.rs").read_bytes())
    return env


def build(catalog, installed, output):
    catalog = Path(catalog).expanduser().resolve(strict=True)
    output = destination(output, catalog)
    if output.exists() or output.is_symlink() or not output.parent.is_dir():
        raise ValueError("Choose a new mod folder under an existing directory")
    installed = Path(installed).expanduser().resolve(strict=True)
    if installed in output.parents:
        raise ValueError("Keep the new build outside the installed mod")
    with tempfile.TemporaryDirectory(prefix="ifruit-lens-") as tmp:
        root = Path(tmp)
        source, target = root / MOD, root / "target"
        env = prepare(catalog, installed, root)
        for key in ("RUSTUP_TOOLCHAIN", "CARGO_BUILD_TARGET", "CARGO_BUILD_DIR", "CARGO_BUILD_TARGET_DIR"):
            env.pop(key, None)
        env.update(CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
        for command in ("test", "build"):
            subprocess.run(["cargo", command, "--offline", "--locked", "--profile", "quick"],
                           cwd=source, env=env, check=True)
        library = regular(target / "quick/libgarage_lens.so")
        if library.read_bytes()[:4] != b"\x7fELF" or target.is_symlink() or library.parent.is_symlink():
            raise ValueError("Expected a Linux Garage Lens library")
        with tempfile.TemporaryDirectory(prefix=".lens-", dir=output.parent) as stage:
            package = Path(stage) / MOD
            package.mkdir()
            for name in ("mod.toml", "LICENSE", "README.md"):
                shutil.copy2(regular(source / name), package / name)
            shutil.copytree(source / "scripts", package / "scripts")
            for name in ("badges.png", "studio.png", "GarageLens.ini"):
                shutil.copy2(regular(installed / name), package / name)
            for folder in ("portraits", "standouts"):
                images = installed / folder
                if images.is_symlink() or not images.is_dir():
                    raise ValueError("Expected a local artwork directory")
                (package / folder).mkdir()
                for image in images.glob("*.png"):
                    shutil.copy2(regular(image), package / folder / image.name)
            shutil.copy2(regular(root / "sdk/pengvin-mod/LICENSE"), package / "LICENSE-pengvin-mod-MIT.txt")
            shutil.copy2(regular(SDK.parent / "LICENSE"), package / "LICENSE-GPL-3.0.txt")
            shutil.copy2(library, package / library.name)
            if output.exists() or output.is_symlink():
                raise FileExistsError(output)
            package.rename(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("catalog", type=Path)
    parser.add_argument("installed", type=Path, help="Existing Garage Lens folder with artwork")
    parser.add_argument("output", type=Path, help="New folder in a separate profile")
    args = parser.parse_args()
    try:
        build(args.catalog, args.installed, args.output)
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"Build failed. {exc}\n")
