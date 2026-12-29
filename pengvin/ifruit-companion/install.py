#!/usr/bin/env python3
"""Manage a manual iFruit Companion install for PengVIn. Linux, Python 3.11+."""

import argparse
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import uuid

MOD = "ifruit-companion"
LIBRARY = "libpengvin_ifruit_companion.so"
MANIFEST = "files.sha256"
RECEIPT = "receipt.json"
ACTIONS = ("setup", "status", "install", "rollback", "remove", "resume")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def plain(path, folder=False):
    try:
        st = path.lstat()
    except FileNotFoundError:
        return False
    valid = stat.S_ISDIR(st.st_mode) if folder else stat.S_ISREG(st.st_mode) and st.st_nlink == 1
    require(valid, f"Unexpected file type or link at {path}")
    return True


def listing(root):
    """Hash the complete file set, including the installer itself."""
    entries = {}

    def visit(folder):
        children = list(folder.iterdir())
        require(children, f"Empty folder in package: {folder}")
        for path in children:
            if stat.S_ISDIR(path.lstat().st_mode):
                visit(path)
            elif path != root / MANIFEST:
                require(plain(path), f"Missing {path}")
                name = path.relative_to(root).as_posix()
                require(re.fullmatch(r"[A-Za-z0-9_./+-]+", name), f"Unexpected file: {path}")
                with path.open("rb") as stream:
                    entries[name] = hashlib.file_digest(stream, "sha256").hexdigest()

    visit(root)
    return inventory(entries)


def inventory(entries):
    return "".join(f"{entries[n]}  {n}\n" for n in sorted(entries)).encode()


def previous_build(path):
    """Read a previous official layout without extracting anything."""
    entries = {}
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            parts = member.name.split("/")
            require(parts[0] == MOD and ".." not in parts, "Unexpected path in previous archive.")
            if member.isdir():
                continue
            name = "/".join(parts[1:])
            require(member.isfile() and name and all(p not in ("", ".") for p in parts),
                    "Unexpected file in previous Linux archive.")
            require(name not in entries, f"Duplicate file in previous Linux archive: {name}")
            with archive.extractfile(member) as f:
                entries[name] = hashlib.file_digest(f, "sha256").hexdigest()
    manifest = entries.pop(MANIFEST, None)
    content = inventory(entries)
    if manifest is None:
        # Retain the identity used by older receipts for unmanifested copies.
        content = b"previous\0" + content
    else:
        require("install.py" in entries and manifest == hashlib.sha256(content).hexdigest(),
                "Previous archive manifest does not match its files. Use the original Linux archive.")
    return hashlib.sha256(content).hexdigest()


def inspect(root, *, allow_previous=False):
    if not plain(root, folder=True):
        return None
    require(not os.path.lexists(root / ".pengvin-browser.json"),
            f"PengVIn manages {root}. Use Mods in the launcher to update or remove it.")
    stamped = plain(root / MANIFEST)
    require(stamped or allow_previous,
            f"No installer manifest at {root}. For an older manual install, use --previous with its archive.")
    content = listing(root)
    if stamped:
        require(content == (root / MANIFEST).read_bytes() and plain(root / "install.py"),
                f"Changed or missing files at {root}. Preserve your edits and restore the exact package first.")
    else:
        content = b"previous\0" + content
    require(all(plain(root / name) for name in ("mod.toml", LIBRARY)),
            f"Incomplete package at {root}")
    with (root / "mod.toml").open("rb") as f:
        meta = tomllib.load(f)
    require(meta.get("library") == LIBRARY and meta.get("network") is True
            and meta.get("name") == "iFruit Companion", f"Wrong mod at {root}")
    with (root / LIBRARY).open("rb") as f:
        header = f.read(20)
    require(header.startswith(b"\x7fELF\x02\x01") and header[16:20] == b"\x03\x00\x3e\x00",
            f"Expected an x86-64 Linux shared library at {root}")
    return hashlib.sha256(content).hexdigest()


def sync_dir(path):
    fd = os.open(path, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def save(vault, state):
    with tempfile.NamedTemporaryFile(dir=vault, delete=False) as out:
        out.write(json.dumps(state, sort_keys=True).encode() + b"\n")
        out.flush()
        os.fsync(out)
    os.replace(out.name, vault / RECEIPT)
    sync_dir(vault)


def read(vault):
    if not plain(vault / RECEIPT):
        return dict(current=None, backup=None, pending=None)
    state = json.loads((vault / RECEIPT).read_bytes())

    def digest(value):
        return isinstance(value, str) and re.fullmatch("[0-9a-f]{64}", value)

    def slot(value):
        return (isinstance(value, dict) and isinstance(value.get("slot"), str)
                and re.fullmatch("build-[0-9a-f]{32}", value["slot"]))

    error = f"Invalid installer receipt in {vault}. Keep the folder for recovery."
    require(isinstance(state, dict) and set(state) == {"current", "backup", "pending"}, error)
    current, old, pending = state["current"], state["backup"], state["pending"]
    require(current is None or digest(current), error)
    require(old is None or (slot(old) and digest(old.get("id")) and old["id"] != current), error)
    if pending is not None:
        require(slot(pending) and set(pending) == {"op", "slot", "id"}, error)
        op, new = pending["op"], pending["id"]
        require(op in ("install", "remove", "rollback") and new != current, error)
        require(new is None if op == "remove" else digest(new), error)
        if op == "rollback":
            require(old == dict(slot=pending["slot"], id=new), error)
        elif old:
            require(pending["slot"] != old["slot"], error)
    return state


def move(source, dest, exchange):
    # No window with a half-installed mod. Never fall back to copying in place.
    rename = getattr(ctypes.CDLL(None, use_errno=True), "renameat2", None)
    require(rename is not None, "This Linux system lacks renameat2. Use the launcher instead.")
    flags = 2 if exchange else 1  # RENAME_EXCHANGE or RENAME_NOREPLACE
    if rename(-100, os.fsencode(source), -100, os.fsencode(dest), flags):
        code = ctypes.get_errno()
        raise OSError(code, f"Cannot switch the mod directory: {os.strerror(code)}")


def phase(target, vault, state):
    current = state["current"]
    pending = state["pending"]
    # An unstamped tree can only match an exact previously supplied archive.
    live = inspect(target, allow_previous=bool(current or pending))
    if pending:
        stored = inspect(vault / pending["slot"], allow_previous=True)
        if (live, stored) == (pending["id"], current):
            return "switched"
        require((live, stored) == (current, pending["id"]),
                "Interrupted operation changed on disk. Preserve both folders for inspection.")
        return "prepared"
    require(live == current, "The installed folder does not match this profile's receipt. "
            "Keep existing files in place and check which installer manages this mod.")
    old = state["backup"]
    if old:
        require(inspect(vault / old["slot"], allow_previous=True) == old["id"], "The rollback copy is missing or changed.")
    return None


def finish(target, vault, state):
    pending = state["pending"]
    slot = vault / pending["slot"]
    if phase(target, vault, state) == "prepared":
        if pending["op"] == "remove":
            move(target, slot, False)
        else:
            move(slot, target, state["current"] is not None)
    sync_dir(target.parent)
    sync_dir(vault)
    require(phase(target, vault, state) == "switched", "Could not verify the completed operation.")
    backup = None
    if state["current"] and pending["op"] != "rollback":
        backup = dict(slot=slot.name, id=state["current"])
    save(vault, dict(current=pending["id"], backup=backup, pending=None))
    print(f"Completed {pending['op']}.")
    if pending["id"]:
        print("Open PengVIn → Mods, enable iFruit Companion and allow relay network access.")
    else:
        print("Mod removed. Settings and pairing data were kept.")
    if backup:
        print(f"Rollback available in {slot}")


def stage(package, slot, expected):
    shutil.copytree(package, slot, symlinks=True)
    require(inspect(slot) == expected, "Package changed during staging.")
    for folder, _, files in os.walk(slot, topdown=False):
        for name in files:
            with (Path(folder) / name).open("rb") as f:
                os.fsync(f.fileno())
        sync_dir(folder)


def choose(choices):
    print("Close the game and launcher before making changes.")
    for n, (action, label) in enumerate(choices, 1):
        print(f"  {n}. {label}")
    choice = input("Choose a number, or press Enter to cancel: ").strip()
    if choice in map(str, range(1, len(choices) + 1)):
        action, label = choices[int(choice) - 1]
        if input(f"{label}? Type yes to continue: ").strip().lower() == "yes":
            return action
    print("Cancelled. No changes made.")
    return None


def check_idle(target, proc=Path("/proc")):
    """Best effort. PengVIn maps a private copy and unlinks it immediately."""
    message = "The installed mod is in use. Close PengVIn and retry."
    library = os.fsencode(target / LIBRARY)
    copy = os.fsencode(target / (".pengvin-mod-" + Path(LIBRARY).stem + "-"))
    for process in proc.glob("[0-9]*"):
        try:
            if process.stat().st_uid != os.getuid() or (process / "comm").read_bytes().strip() != b"pengvin":
                continue
            with (process / "maps").open("rb") as maps:
                for line in maps:
                    fields = line.rstrip(b"\n").split(None, 5)
                    if len(fields) == 6:
                        path = fields[5].removesuffix(b" (deleted)")
                        require(path != library and not path.startswith(copy), message)
        except OSError:
            continue  # Process exited or procfs restricts access.
    if shutil.which("fuser"):
        require(subprocess.run(["fuser", "-s", str(target / LIBRARY)]).returncode != 0, message)


def manage(action, mods, package, previous=None):
    target = mods / MOD
    private = mods / ".pengvin"
    vault = private / "ifruit-installer"
    print(f"Mod folder: {target}")
    plain(private, folder=True)
    plain(vault, folder=True)
    state = read(vault)
    if previous:
        require(action in ("install", "status", "setup") and not any(state.values()),
                "--previous is only for the first upgrade of an older manual installation.")
        state["current"] = previous_build(previous)
    step = phase(target, vault, state)
    current = state["current"]
    print("Installed SHA-256:", current or "absent")
    options = []
    if step:
        operation = state["pending"]["op"]
        print(f"Interrupted {operation} ({step}). Run resume.")
        options.append(("resume", f"Finish interrupted {operation}"))
    else:
        if action in ("setup", "status", "install"):
            require(not package.is_relative_to(mods) and not mods.is_relative_to(package),
                    "Extract the package outside the mods folder.")
            expected = inspect(package)
            require(expected, f"Package missing at {package}")
            print("Package SHA-256:", expected)
            if current != expected:
                options.append(("install", "Upgrade iFruit Companion" if current else "Install iFruit Companion"))
            else:
                print("Already installed and verified.")
        if state["backup"]:
            print("Verified rollback SHA-256:", state["backup"]["id"])
            options.append(("rollback", "Restore the previous build"))
        if current and not previous:
            options.append(("remove", "Remove the managed mod and keep settings"))
    if action == "status":
        return
    if action == "setup":
        action = choose(options)
        if not action:
            return
    if action == "install" and not step and current == expected:
        return
    require(action in dict(options), "Action unavailable. Run status to see the current state.")
    if target.exists() and step != "switched":
        check_idle(target)
    operation = state["pending"]["op"] if step else action
    if operation == "remove" and step != "switched":
        units = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "systemd/user"
        service = units / "ifruit-pengvin-renderer.service"
        if service.is_file():
            require(os.fsencode(target / "renderer.py") not in service.read_bytes(),
                    "Uninstall this profile's optional renderer helper first. See README.md.")
        settings = private / "state.toml"
        if plain(settings):
            with settings.open("rb") as f:
                enabled = tomllib.load(f).get("enabled", {})
                require(isinstance(enabled, dict) and enabled.get(MOD) is not True,
                        "Disable iFruit Companion in PengVIn, close the launcher and try again.")
    if action == "resume":
        finish(target, vault, state)
        return
    for directory in (private, vault):
        directory.mkdir(mode=0o700, exist_ok=True)
        sync_dir(directory.parent)
    name = "build-" + uuid.uuid4().hex
    new = None
    if action == "install":
        stage(package, vault / name, expected)
        new = expected
    elif action == "rollback":
        name, new = state["backup"]["slot"], state["backup"]["id"]
    state["pending"] = dict(op=action, slot=name, id=new)
    require(phase(target, vault, state) == "prepared", "Installation changed. Run status.")
    save(vault, state)
    finish(target, vault, state)


def main():
    default = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "PengVIn/mods"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=ACTIONS, nargs="?", default="setup")
    parser.add_argument("--mods", type=Path, default=default, help="Existing PengVIn mods directory")
    parser.add_argument("--previous", type=Path,
                        help="Exact original .tar.gz for the first upgrade of an older manual install")
    args = parser.parse_args()
    mods = args.mods.expanduser().absolute()
    require(plain(mods, folder=True), f"Missing {mods}. Open PengVIn first or set --mods.")
    mods = mods.resolve(strict=True)
    require(mods.name == "mods" or plain(mods / ".pengvin", folder=True),
            "Choose the launcher's mods folder, not the game or mod itself.")
    fd = os.open(mods, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ValueError("Another installation is in progress.") from None
        manage(args.action, mods, Path(__file__).resolve().parent, args.previous)
    finally:
        os.close(fd)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, EOFError, KeyboardInterrupt, tarfile.TarError) as exc:
        sys.exit(f"Setup stopped. {exc or 'Run status before trying again.'}")
