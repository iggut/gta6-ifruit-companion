#!/usr/bin/env python3
"""Build a separate PandaMart and Pandakea mod from a local PengVIn community Git catalog."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


SDK = Path(__file__).resolve().parent
COMMON = {
    "sdk": "85792a0fa01c541a996dcedf607ca6c8a62ae6a3",
    "Cargo.lock": "29b8d5b35bba63c1974e4daf24baf5e47cdb7acd",
    "rust-toolchain.toml": "c8afd14d5eb5b9e47a2aebd44229f6ed36b54265",
}
RELEASES = {
    "7.0.1": ("4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1", {
        **COMMON,
        "pandamart": "6b4ac2837816a995e600a335ce4ef07b9d44e301",
        "Cargo.toml": "b1c056ac9c3253413f5404e86501cd5f50dfaac9",
    }),
    "8.0.0": ("6781d7315aa2f83913c953dc3605f3a7469ff34b", {
        **COMMON,
        "pandamart": "f8633dbfb92eab8b9462bd1c21c1a8fef850768e",
        "Cargo.toml": "5323f75e9a1d2336fe22f516666fdeb162fd7ef7",
    }),
}
FILES = ("mod.toml", "pandamart.ini", "README.md", "NOTICE.txt",
         "LICENSE-PandaMart-MIT.txt", "LICENSE-VODKA.txt", "LICENSE-GPL-3.0.txt")


def git_env():
    # Only the specified local repository. Avoid replacements, lazy network fetches,
    # inherited Git directories, checkout filters and user-supplied patch options.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="",
               GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    return env


def extract(catalog, workspace, commit, pinned, *, executable_files=()):
    """Read only the pinned Git objects. Never use HEAD, the index or working files."""
    with subprocess.Popen(["git", "cat-file", "--batch"], cwd=catalog, env=git_env(),
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as git:
        def read(oid, kind):
            git.stdin.write(oid.encode("ascii") + b"\n")
            git.stdin.flush()
            header = git.stdout.readline().split()
            if len(header) != 3 or header[:2] != [oid.encode(), kind]:
                raise ValueError(f"Catalog lacks {kind.decode()} {oid} at {commit}")
            size = int(header[2])
            data = git.stdout.read(size)
            # Also detect local object corruption, including a substituted loose blob.
            digest = hashlib.sha1(kind + b" " + header[2] + b"\0" + data).hexdigest()
            if digest != oid or git.stdout.read(1) != b"\n":
                raise ValueError(f"Invalid Git object {oid}")
            return data

        def tree(oid, dest, selected=None):
            data = read(oid, b"tree")
            pos = 0
            found = {}
            while pos < len(data):
                end = data.index(b"\0", pos)
                mode, raw = data[pos:end].split(b" ", 1)
                child = data[end + 1:end + 21].hex()
                pos = end + 21
                name = os.fsdecode(raw)
                if selected is not None and name not in selected:
                    continue
                if name.lower() in ("", ".", "..", ".git") or "/" in name or "\\" in name:
                    raise ValueError(f"Unsafe Git path {name!r}")
                if selected is not None and child != selected[name]:
                    raise ValueError(f"Unexpected catalog object for {name}")
                found[name] = child
                path = dest / name
                if mode == b"40000":
                    path.mkdir()
                    tree(child, path)
                elif mode == b"100644" or (
                        mode == b"100755" and path.relative_to(workspace).as_posix() in executable_files):
                    # Copy allowlisted executable blobs as plain files. Never run them.
                    with path.open("xb") as out:
                        out.write(read(child, b"blob"))
                else:
                    raise ValueError(f"Unexpected Git mode at {name!r}")
            if selected is not None and found != selected:
                raise ValueError("Incomplete catalog snapshot")

        snapshot = read(commit, b"commit")
        tree(snapshot.splitlines()[0].removeprefix(b"tree ").decode("ascii"), workspace, pinned)
        git.stdin.close()
        if git.wait():
            raise ValueError("Could not read the local Git catalog")


def regular(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Expected a regular file at {path}")
    return path


def destination(path, catalog):
    path = Path(path).expanduser().absolute()
    if ".." in path.parts or any(p.is_symlink() for p in (path, *path.parents)):
        raise ValueError(f"Unsafe destination {path}")
    if path.is_relative_to(catalog) or path.is_relative_to(SDK) or any(
            (p / ".git").exists() for p in (path, *path.parents)):
        raise ValueError(f"Choose a destination outside the source trees for {path}")
    return path


def build(catalog, output, *, version="7.0.1"):
    if version not in RELEASES:
        raise ValueError(f"Unsupported PandaMart version {version}")
    commit, pinned = RELEASES[version]
    files = FILES + (("LICENSE-VISE.txt",) if version == "8.0.0" else ())
    catalog = Path(catalog).expanduser().resolve(strict=True)
    output = destination(output, catalog)
    if output.exists() or not output.parent.is_dir():
        raise ValueError(f"Provide a NEW mod folder under an existing directory, got {output}")
    patches = [regular(SDK / f"pandamart-{name}.patch").read_bytes()
               for name in ("common", version)]
    adapter = regular(SDK / "ifruit_phone.rs").read_bytes()
    with tempfile.TemporaryDirectory(prefix="ifruit-pandamart-") as tmp:
        root = Path(tmp)
        source = root / "pandamart"
        target = root / "target"
        extract(catalog, root, commit, pinned)
        if f'version = "{version}"' not in regular(source / "mod.toml").read_text().splitlines():
            raise ValueError("PandaMart manifest does not match the requested release")
        env = git_env()
        env["GIT_CEILING_DIRECTORIES"] = str(root.parent)
        for patch in patches:
            subprocess.run(["git", "apply", "--directory=pandamart"], cwd=root, input=patch,
                           env=env, check=True)
        if any(p.is_symlink() for p in root.rglob("*")):
            raise ValueError("Refusing a symlink in the patched source")
        with (source / "port/crates/phonemod-hle/src/ifruit_phone.rs").open("xb") as out:
            out.write(adapter)

        # Both packages must see precisely the same layout definitions and catalog.
        # Never reuse a target tree or embed a private furniture photo directory.
        for key in ("PANDAKEA_PHOTOS", "PANDAMART_HUD_PREVIEW", "LARP_PANDAMART_INI",
                    "CARGO_BUILD_TARGET", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
            env.pop(key, None)
        env.update(CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
        subprocess.run(["cargo", "test", "--offline", "--locked", "--lib",
                        "-p", "phonemod-hle", "-p", "phonemod-gpu"], cwd=source, env=env, check=True)
        # The VISE host-to-script handoff is part of the mod itself. The HLE
        # and renderer suites don't exercise ownership or delayed launches.
        subprocess.run(["cargo", "test", "--offline", "--locked", "--lib", "-p",
                        "pandamart", "shopphonepage::visephone"], cwd=source, env=env, check=True)
        subprocess.run(["cargo", "build", "--offline", "--locked", "--profile", "quick"],
                       cwd=source, env=env, check=True)

        # build.rs expands each committed WebP into the in-game catalog. Never
        # publish a partial build, a cached source tree, or an extra cache file.
        library = regular(target / "quick/libpandamart.so")
        with library.open("rb") as binary:
            if binary.read(4) != b"\x7fELF":
                raise ValueError("Expected a Linux libpandamart.so")
        photos = source / "port/photos"
        images = [p.relative_to(photos).with_suffix(".png") for p in photos.glob("*/*.webp")]
        if not images or any(p.is_symlink() for p in source.rglob("*")):
            raise ValueError("Missing photos or unsafe build output")
        with tempfile.TemporaryDirectory(prefix=".pandamart-", dir=output.parent) as stage:
            package = Path(stage) / "pandamart"
            package.mkdir()
            for name in files:
                shutil.copy2(regular(source / name), package / name)
            shutil.copy2(library, package / library.name)
            for image in images:
                png = regular(source / "catalog" / image)
                with png.open("rb") as file:
                    if file.read(8) != b"\x89PNG\r\n\x1a\n":
                        raise ValueError(f"Invalid catalog image {image}")
                dest = package / "catalog" / image
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(png, dest)
            if output.exists() or output.is_symlink():
                raise FileExistsError(output)
            package.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     epilog="Requires cached Cargo dependencies and Rust 1.100.1. "
                                     "Build artifacts stay in a fresh temporary directory.")
    parser.add_argument("catalog", type=Path, help="local community catalog repository")
    parser.add_argument("output", type=Path, help="new mod folder, e.g. /tmp/test-profile/pandamart")
    parser.add_argument("--version", choices=RELEASES, default="7.0.1",
                        help="PandaMart version to build (default: %(default)s)")
    args = parser.parse_args()
    try:
        build(args.catalog, args.output, version=args.version)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed. {error}\n")
    print(f"Built PandaMart {args.version} and Pandakea in {args.output}")


if __name__ == "__main__":
    main()
