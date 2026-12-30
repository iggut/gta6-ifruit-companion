#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Expose default Vodka photo storage to Gallery Exporter 1 in one Proton prefix."""

import argparse
import os
from pathlib import Path
import sys

OWNER = b"iFruit Companion Gallery Exporter link v1\n"


def directory(path):
    if path.is_symlink() or not path.is_dir() or path.resolve(strict=True) != path:
        raise ValueError(f"Expected an existing directory without redirects at {path}")


def update(action, prefix):
    if not sys.platform.startswith("linux"):
        raise ValueError("This helper only supports Proton on Linux.")
    prefix = prefix.expanduser().resolve(strict=True)
    if not (prefix / "user.reg").is_file():
        raise ValueError("Choose the Proton pfx folder containing user.reg and drive_c.")
    appdata = prefix / "drive_c/users/steamuser/AppData"
    roaming = appdata / "Roaming"
    directory(roaming)
    source = appdata / "Local/larp/data/7952987A/storage"
    root = roaming / "iFruitCompanionGallery"
    data = root / "data"
    title = data / "7952987A"
    link = title / "storage"
    marker = root / ".owner"
    target = os.path.relpath(source, title)
    matches = [p for p in roaming.iterdir() if p.name.casefold() == root.name.casefold()]
    if not matches:
        if action != "enable":
            return "Gallery Exporter link disabled."
        directory(source)
        # Create only our private tree. Never merge it with an existing directory.
        created = []
        try:
            for folder in (root, data, title):
                folder.mkdir(mode=0o700)
                created.append(folder)
            with marker.open("xb") as out:
                out.write(OWNER)
            link.symlink_to(target, target_is_directory=True)
        except OSError:
            if created and marker.is_file() and not marker.is_symlink() and marker.read_bytes() == OWNER:
                marker.unlink()
            for folder in reversed(created):
                folder.rmdir()
            raise
    else:
        if matches != [root]:
            raise ValueError(f"Conflicting folder name under {roaming}. No changes made.")
        for folder, entries in ((root, {marker, data}), (data, {title}), (title, {link})):
            directory(folder)
            if set(folder.iterdir()) != entries:
                raise ValueError(f"Unexpected contents in {folder}. No changes made.")
        if (marker.is_symlink() or not marker.is_file() or marker.stat().st_size != len(OWNER)
                or marker.read_bytes() != OWNER or not link.is_symlink() or os.readlink(link) != target):
            raise ValueError(f"Unrecognized Gallery Exporter link at {root}. No changes made.")
        if action == "disable":
            # Unlink the exact alias even after the original profile was moved.
            link.unlink()
            marker.unlink()
            for folder in (title, data, root):
                folder.rmdir()
            return "Gallery Exporter link disabled. Existing exports are unchanged."
        directory(source)
    return f"Gallery Exporter link enabled for {source}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("status", "enable", "disable"))
    parser.add_argument("prefix", type=Path, help="Proton pfx directory. Close the runner before changes.")
    args = parser.parse_args()
    try:
        print(update(args.action, args.prefix))
    except (ValueError, OSError, RuntimeError) as error:
        parser.exit(1, f"Gallery Exporter setup stopped. {error}\n")


if __name__ == "__main__":
    main()
