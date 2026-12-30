#!/usr/bin/env python3
"""Build the optional Phone Maps 0.3.2 adapter without installing it."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from build_pandamart import SDK, destination, extract, git_env, regular

COMMIT = "7a4327e7d69563645cc333d40ad65ba7ff3c8d7d"
PINNED = {
    "Cargo.lock": "7ecca9646d69f89915ae6ce81181a5d300092027",
    "Cargo.toml": "f80de8ca09ff92ae726b8c13e90ee7a79eb46ebb",
    "LICENSE": "f288702d2fa16d3cdf0035b15a9fcbc552cd88e7",
    "NOTICE": "66a53d34461cb4d7105bce157b8f6422053c42fa",
    "README.md": "e486f687bf1836e19d2d3730122d5fd36c52664a",
    "icon.svg": "b736a133bad83a5628842f8964d78f9ce084b50c",
    "mod.toml": "b92f65fc748894d114b717379a59272d0dd1b4e1",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "src": "b12b3da909d1063576737f6bf169c47073cf5f47",
}


def build(repo, output):
    repo = Path(repo).expanduser().resolve(strict=True)
    output = destination(output, repo)
    if output.exists() or not output.parent.is_dir():
        raise ValueError("Choose a new phone-maps folder under an existing directory")
    with tempfile.TemporaryDirectory(prefix="ifruit-maps-") as tmp:
        work = Path(tmp)
        source = work / "source"
        source.mkdir()
        extract(repo, source, COMMIT, PINNED)
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(work)
        subprocess.run(["git", "apply"], cwd=source, env=env, check=True,
                       input=regular(SDK / "phone-maps-0.3.2.patch").read_bytes())
        if any(p.is_symlink() for p in source.rglob("*")):
            raise ValueError("Unexpected symlink in Maps source")
        for name in ("ifruit_app.rs", "phone_maps.rs"):
            with (source / "src" / name).open("xb") as f:
                f.write(regular(SDK / name).read_bytes())
        target = work / "target"
        for key in ("CARGO_BUILD_TARGET", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
            env.pop(key, None)
        env.update(CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
        for task in ("test", "build"):
            subprocess.run(["cargo", task, "--release", "--locked", "--offline", "--lib"],
                           cwd=source, env=env, check=True)
        library = regular(target / "release/libphone_maps.so")
        with library.open("rb") as f:
            if f.read(4) != b"\x7fELF":
                raise ValueError("Expected the Linux Phone Maps library")
        with tempfile.TemporaryDirectory(prefix=".ifruit-maps-", dir=output.parent) as tmpout:
            package = Path(tmpout) / "phone-maps"
            package.mkdir()
            for name in ("mod.toml", "icon.svg", "LICENSE", "NOTICE", "README.md"):
                shutil.copy2(regular(source / name), package / name)
            shutil.copy2(library, package / library.name)
            with (package / "NOTICE").open("a", encoding="utf-8") as notice:
                notice.write("\nModified by iFruit Companion on 2026-12-30. Adds optional "
                             "direct controls, waypoint confirmation and tests. See source/.\n")
            shutil.copytree(source, package / "source")
            if output.exists() or output.is_symlink():
                raise FileExistsError(output)
            package.rename(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path, help="local Git repository for mavis140/phone-maps")
    parser.add_argument("output", type=Path, help="new destination, e.g. ./trial/phone-maps")
    args = parser.parse_args()
    try:
        build(args.repo, args.output)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built Phone Maps with optional touch controls in {args.output}")
