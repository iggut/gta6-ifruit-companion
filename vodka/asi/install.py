#!/usr/bin/env python3
"""Install the extracted VISE package into a stopped runner. Python 3.9+."""

import argparse
import hashlib
import json
import os
from datetime import datetime, timezone
from pathlib import Path
import re
import stat
import sys
import tempfile
from typing import NamedTuple, Optional

EXPECTED = "@ASI_SHA256@"
EXPECTED_APK = "@APK_SHA256@"
SETUP_TIMEOUT = 3
SETUP_TIMEOUT_MESSAGE = "Desktop setup timed out on port 18767. Check for loading progress and retry."
# SHA-256 of plugins/ifruit-companion.asi inside the original VISE releases.
# This identifies the build only. The user must opt into taking over a manual copy.
MANUAL_080 = "aa9a56dc1a61594c78073f68f2513dd6a138e391048082d541dc40d454ad2214"
MANUAL_090 = "d9212243a0fc5879e36f53de8ce76534c0a40844e11f83a9a8ac53e42afc2d94"
MANUAL_RC1 = "49cf07984c50b7dfe494c414c388a067b96be27e718264d92d7484800b92aba8"
MANUAL_RELEASES = {
    MANUAL_080: "0.8.0",
    MANUAL_090: "0.9.0",
    MANUAL_RC1: "1.0.0-rc.1 (prerelease)",
}
PLUGIN = "ifruit-companion.asi"
STANDALONE_DLL = "version.dll"
RUNNERS = ("vodka.exe", "victory-amd.exe", "suspect-native.exe")


def is_vise_present(root):
    return any((
        plain(member(root, "vise-bundle.json")),
        plain(member(root, "vise_core.dll")),
        plain(member(root, "plugins"), directory=True),
    ))


def has_standalone_receipt(root):
    try:
        vault = member(root, ".ifruit-companion")
        if not plain(vault, directory=True):
            return False
        receipt = member(vault, "receipt.json")
        if not plain(receipt):
            return False
        record = json.loads(read(receipt))
    except (OSError, ValueError):
        return False
    return isinstance(record, dict) and record.get("mode") == "standalone"


def is_standalone_folder(root):
    try:
        if not plain(root, directory=True):
            return False
        if has_standalone_receipt(root):
            return True
        if is_vise_present(root) or plain(member(root, "victory.exe")):
            return False
        return any(plain(member(root, name)) for name in RUNNERS)
    except (OSError, ValueError):
        return False


def standalone_dll_dir(root):
    """Return where the game process actually loads version.dll from."""
    if plain(member(root, "suspect-native.exe")):
        native = member(root, "native")
        if plain(native, directory=True) and plain(member(native, "suspect-native.exe")):
            return native
    return root


def standalone_locations(root):
    check(plain(root, directory=True), f"Missing runner folder {root}")
    target = member(standalone_dll_dir(root), STANDALONE_DLL)
    vault = member(root, ".ifruit-companion")
    receipt = member(vault, "receipt.json") if plain(vault, directory=True) else vault / "receipt.json"
    return target, vault, receipt


def standalone_preflight(root):
    check(not plain(member(root, "victory.exe")),
          "Unsupported victory.exe. VIvidia hit a GPU timeout in testing. See INSTALL.md.")
    check(not is_vise_present(root),
          "VISE detected in this folder. Install in VISE mode (without --standalone) "
          "to keep full VISE mod compatibility.")
    matches = [path for path in (member(root, name) for name in RUNNERS) if plain(path)]
    check(len(matches) == 1, "Choose a folder containing exactly one of " + ", ".join(RUNNERS))
    x64(matches[0])
    if matches[0].name.casefold() == "victory-amd.exe":
        print("Experimental Bogdy profile. See INSTALL.md for tested build and limits.")
    print(f"Found {matches[0].name} (standalone mode via {STANDALONE_DLL}, no VISE required). "
          "Runtime compatibility requires a game test.")


def standalone_diagnose(root, target=None):
    print("Standalone mode (version.dll)")
    candidates = []
    if target is not None:
        candidates.append(target.parent / "ifruit-companion-standalone.log")
    dll_dir = standalone_dll_dir(root)
    candidates.append(member(dll_dir, "ifruit-companion-standalone.log"))
    candidates.append(member(root, "ifruit-companion-standalone.log"))
    local = os.environ.get("LOCALAPPDATA")
    if local:
        candidates.append(Path(local) / "larp" / "ifruit-companion-standalone.log")
    seen = set()
    unique = []
    for p in candidates:
        key = str(p)
        if key not in seen:
            seen.add(key)
            unique.append(p)
    log_path = next((p for p in unique if plain(p)), None)
    if log_path is None:
        print("No ifruit-companion-standalone.log found yet. Launch the game once to verify startup.")
        return
    try:
        data = read(log_path)
        print(f"Standalone log: {log_path} ({len(data)} bytes)")
        if target is not None and plain(target):
            if log_path.lstat().st_mtime_ns < target.lstat().st_mtime_ns:
                print("This log predates the installed version.dll. Launch again to check the current build.")
        for marker, label in (
            (b"ready (standalone)", "Standalone runtime ready."),
            (b"verified ", "Retail 1.0.2.1 native table verified."),
            (b"iFruit virtual gamepad ready (", "Virtual gamepad ready."),
            (b"VISE detected", "Standalone version.dll yielded to VISE."),
            (b"D3D12 initialization failed", "D3D12 initialization failed."),
            (b"startup failed", "Standalone startup failed."),
        ):
            if marker in data:
                print(label)
    except (OSError, ValueError):
        print("Could not read standalone log.")


def standalone_state(receipt, current):
    if not plain(receipt):
        check(current is None, f"Unmanaged {STANDALONE_DLL} found. Back it up or remove it before installing.")
        return Receipt(None, None)
    record = json.loads(read(receipt))
    check(isinstance(record, dict) and record.get("mode") == "standalone",
          "Invalid standalone installer receipt.")
    stripped = {k: v for k, v in record.items() if k != "mode"}
    check(set(stripped) in (
        {"installed", "previous"}, {"installed", "previous", "pending"},
        {"installed", "previous", "pending", "operation"}
    ) and all(v is None or isinstance(v, str) and re.fullmatch("[0-9a-f]{64}", v)
              for key, v in stripped.items() if key != "operation"), "Invalid installer receipt.")
    if "pending" in stripped:
        dest = stripped["pending"]
        if "operation" not in stripped:
            stripped["operation"] = ("remove" if dest is None else
                                     "rollback" if dest == stripped["previous"] else "install")
        action = stripped["operation"]
        check(dest != stripped["installed"] and action in ("install", "remove", "rollback")
              and (dest is None) == (action == "remove")
              and (action != "rollback" or dest == stripped["previous"]), "Invalid pending action.")
        if current == dest:
            return Receipt(**stripped)
    check(current == stripped["installed"], f"{STANDALONE_DLL} changed outside the installer. No files replaced.")
    return Receipt(**stripped)


def replace_standalone(target, receipt, current, previous, payload, action):
    new = digest(payload) if payload is not None else None

    def save(**fields):
        fields["mode"] = "standalone"
        write(receipt, json.dumps(fields).encode())

    save(installed=current, previous=previous, pending=new, operation=action)
    if payload is None:
        target.unlink()
    else:
        write(target, payload)
        check(read(target) == payload, f"Installed {STANDALONE_DLL} verification failed.")
    save(installed=new, previous=None if action == "rollback" else current)


def manage_standalone(action, root):
    if action in ADAPTERS:
        raise ValueError("Script touch adapters require VISE. Install VISE and re-run without --standalone.")
    if action == "upgrade-manual":
        raise ValueError("upgrade-manual applies only to unmanaged VISE plugins.")
    if action == "diagnose":
        target, _, _ = standalone_locations(root)
        standalone_diagnose(root, target)
        return
    check(action in ("status", "setup", "install", "remove", "rollback"), "Unknown action.")
    target, vault, receipt = standalone_locations(root)
    old = read(target) if plain(target) else None
    current = digest(old) if old is not None else None
    record = standalone_state(receipt, current)

    def recheck():
        check(standalone_locations(root) == (target, vault, receipt)
              and (read(target) if plain(target) else None) == old
              and standalone_state(receipt, current) == record,
              "Installation changed. Try again.")

    applied = record.operation is not None and current == record.pending
    previous = record.previous
    if applied:
        previous = None if record.operation == "rollback" else record.installed
    resume = record.operation if applied else None
    if resume == "install" and current != EXPECTED:
        resume = None
    if action != "remove":
        standalone_preflight(root)
    if action in ("install", "status", "setup"):
        payload = verified_package()
    if action in ("status", "setup"):
        if record.operation:
            phase = "file change complete" if applied else "file change pending"
            print(f"Interrupted {record.operation} ({phase}). Repeat that command with the same package.")
        if previous:
            verified_backup(vault, previous)
        print("Standalone DLL:", "absent" if current is None else
              "matches this package" if current == EXPECTED else "different managed build")
        standalone_diagnose(root, target)
        if action == "status":
            print("Managed SHA-256:", current or "absent")
            print("Package SHA-256:", EXPECTED)
            print("Verified backup SHA-256:", previous or "none")
            return
        action = guide(target, current, previous, resume)
        if not action:
            print("No files changed.")
            return
        recheck()
        if action != "remove":
            standalone_preflight(root)

    finish = action == resume
    if action == "install":
        if current == EXPECTED and not finish:
            print("Already installed.")
            return
    elif action == "rollback":
        if not finish:
            payload = verified_backup(vault, previous)
    else:
        if current is None and not finish:
            print("Already removed.")
            return
        payload = None

    vault.mkdir(exist_ok=True)
    lock = member(vault, "setup.lock")
    plain(lock)
    with lock.open("a+b") as guard:
        if os.name == "nt":
            import msvcrt
            guard.seek(0)
            msvcrt.locking(guard.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        recheck()
        if finish and previous:
            verified_backup(vault, previous)
        if not finish and old is not None:
            backup = member(vault, current + ".bak")
            if not plain(backup):
                write(backup, old)
            check(read(backup) == old, "Backup verification failed. No files replaced.")
        if finish:
            write(receipt, json.dumps(dict(mode="standalone", installed=current, previous=previous)).encode())
            print(f"Completed interrupted {action}. {STANDALONE_DLL} already matched the requested state.")
            return
        replace_standalone(target, receipt, current, previous, payload, action)
    print(f"Verified standalone {action} at {target}. Backups and receipt in {vault}.")
    if action == "install":
        print('Proton note: set WINEDLLOVERRIDES="version=n,b" when launching under Wine/Proton. '
              "Native Windows needs no override.")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check(ok, message):
    if not ok:
        raise ValueError(message)


def plain(path, directory=False):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return False
    valid = stat.S_ISDIR if directory else stat.S_ISREG
    check(valid(info.st_mode) and not getattr(info, "st_file_attributes", 0)
          & stat.FILE_ATTRIBUTE_REPARSE_POINT, f"Unexpected file type or link at {path}")
    return True


def member(folder, name):
    """Match Windows filenames on Proton hosts without guessing between aliases."""
    key = name.casefold()
    matches = [p for p in folder.iterdir() if p.name.casefold() == key]
    check(len(matches) <= 1, f"Ambiguous {name} in {folder}. Resolve duplicate names first.")
    return matches[0] if matches else folder / name


def locations(root):
    check(plain(root, directory=True), f"Missing runner folder {root}")
    plugins = member(root, "plugins")
    check(plain(plugins, directory=True), "Install VISE first. Missing plugins folder.")
    target = member(plugins, PLUGIN)
    vault = member(root, ".ifruit-companion")
    receipt = member(vault, "receipt.json") if plain(vault, directory=True) else vault / "receipt.json"
    return target, vault, receipt


def read(path):
    check(plain(path), f"Missing {path}")
    return path.read_bytes()


def x64(path):
    check(plain(path), f"Missing {path}")
    with path.open("rb") as file:
        header = file.read(64)
        check(len(header) == 64 and header.startswith(b"MZ"), f"Invalid PE file {path}")
        file.seek(int.from_bytes(header[60:64], "little"))
        check(file.read(6) == b"PE\x00\x00\x64\x86", f"Expected Windows x64 at {path}")


def preflight(root):
    check(not plain(member(root, "victory.exe")),
          "Unsupported victory.exe. VIvidia hit a GPU timeout in testing. See INSTALL.md.")
    matches = [path for path in (member(root, name) for name in RUNNERS) if plain(path)]
    check(len(matches) == 1, "Choose a folder containing exactly one of " + ", ".join(RUNNERS))
    bundle = json.loads(read(member(root, "vise-bundle.json")))
    check(isinstance(bundle, dict), "Invalid VISE bundle manifest.")
    version = bundle.get("version", "")
    runner = matches[0].name.casefold()
    legacy = (isinstance(version, str) and re.fullmatch(r"0\.\d+\.\d+", version)
              and tuple(map(int, version.split("."))) >= (0, 9, 8))
    stock_12 = (version in ("1.2.1", "1.2.2")
                and runner == "vodka.exe"
                and bundle.get("schema") == "vise.bundle_manifest.v1")
    suspect = (version == "1.2.6" and runner == "suspect-native.exe"
               and bundle.get("schema") == "vise.bundle_manifest.v1")
    if runner == "suspect-native.exe":
        supported = suspect
    else:
        supported = legacy or stock_12
    check(supported
          and bundle.get("target_build") == "1.0.2.1"
          and bundle.get("platform") == "windows-x64"
          and bundle.get("entry_proxy") == "xinput1_4.dll"
          and bundle.get("core_library") == "vise_core.dll",
          "Use a Windows x64 VISE bundle for retail 1.0.2.1 with the XInput proxy. "
          "Suspect Native requires VISE 1.2.6. Stock Vodka also accepts 1.2.1 and 1.2.2.")
    x64(matches[0])
    for name in ("SDL3.dll", "vise_core.dll", "xinput1_4.dll"):
        x64(member(root, name))
    profiles = member(root, "profiles")
    check(plain(profiles, directory=True), "Missing VISE profiles directory.")
    for prefix, schema in (("", "vise.profile.v1"), ("natives.", "vise.native_map.v1")):
        path = member(profiles, prefix + "1.0.2.1.json")
        profile = json.loads(read(path))
        check(isinstance(profile, dict) and profile.get("schema") == schema
              and profile.get("build") == "1.0.2.1", f"Wrong VISE profile at {path}")
        if not prefix:
            check(profile.get("pe_image_size") == 184995840
                  and str(profile.get("coff_timestamp")).lower() == "0x6af783d4",
                  f"Unsupported retail image in {path}")
    for name in ("plugins", "scripts", "mods"):
        folder = member(root, name)
        if plain(folder, directory=True):
            for file in folder.iterdir():
                if file.name.casefold() == PLUGIN and name == "plugins":
                    continue
                stem = re.sub("[^a-z0-9]", "", file.stem.lower())
                check(not stem.startswith(("ifruit", "phone2d", "fruitbowl")),
                      f"Move the potential conflicting mod outside the runner first: {file}")
    if runner == "victory-amd.exe":
        print("Experimental Bogdy profile. See INSTALL.md for tested build and limits.")
    print(f"Found {matches[0].name} and VISE {version}. Runtime compatibility requires a game test.")


def startup_report(lines):
    """Summarize the last bootstrap using known messages only. Never echo log text."""
    last = next((i for i in range(len(lines) - 1, -1, -1)
                 if lines[i].startswith(b"[INFO] vise_core bootstrap started")), None)
    if last is None:
        return ["No VISE startup header in the last 4 MiB. Check the runner folder and log level."]
    session = [line[7:] for line in lines[last:] if line.startswith(b"[INFO] ")]
    # A second attachment could be a hot reload. Never combine readiness
    # markers across attachments, even within a single VISE process.
    for i in range(len(session) - 1, -1, -1):
        if session[i].startswith(b"iFruit host: "):
            session = session[i:]
            break

    if b"iFruit D3D12 initialization failed" in session:
        return ["iFruit D3D12 initialization failed. Check graphics setup and conflicting plugins."]
    if b"iFruit startup failed" in session:
        return ["iFruit startup failed. Check the runner, retail build and plugin conflicts in INSTALL.md."]

    loaded = next((i for i, line in enumerate(session)
                   if line.lower() == b"loaded plugin 'ifruit-companion.asi'"), None)
    if loaded is None:
        if session[0].startswith(b"iFruit host: ") or any(
                line.startswith(b"iFruit ") and line.endswith(b" ready") for line in session):
            return ["iFruit initialization started, load unconfirmed. Check the next VISE messages."]
        if any(line.startswith(b"plugin directory load complete:") for line in session):
            return ["VISE finished scanning plugins without confirming iFruit.",
                    "Check the active plugins folder and whether the manager enabled the plugin."]
        # These markers occur during normal launches too. Only name a stage
        # when the log ends there, and never print arbitrary text from the log.
        stage = {
            b"[INFO] game ui pause rows: ready": "pause menu row setup",
            b"[INFO] game ui: phone home and grid hooks installed": "phone home and grid setup",
            b"[INFO] game ui: phone flow hook installed": "phone flow setup",
            b"[INFO] game ui phone: ready": "phone UI readiness",
            b"[INFO] game ui map sprites: ready": "map sprite setup",
            b"[INFO] VISE::_CREATE_VEHICLE ready (found by the profile's code patterns)": "vehicle native setup",
        }.get(lines[-1])
        if stage:
            return [f"Log ends at VISE {stage}, before any confirmed iFruit load.",
                    "If loading is progressing, let it finish and check again.",
                    "If startup stays blank, save the log privately. "
                    "Once the game closes, retry once with the same settings.",
                    "Keep your pairing and saves. The last message alone cannot identify the cause."]
        return ["VISE startup recorded, iFruit load unconfirmed. Check again when loading finishes."]

    version = next((line.decode("ascii") for line in session[:loaded]
                    if re.fullmatch(rb"iFruit [0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5} ready", line)), None)
    report = ["VISE loaded ifruit-companion.asi. " + (version or "iFruit readiness unconfirmed.")]
    if b"iFruit Companion: Pause Menu entry unavailable" in session:
        if b"iFruit Companion: Shift+P pairing shortcut ready" in session:
            report.append("Pause Menu entry unavailable. Press Shift+P in the game for pairing.")
        else:
            report.append("Pause Menu entry unavailable. Check desktop setup on the PC.")
    elif b"iFruit Companion: keyboard shortcut unavailable" in session:
        report.append("Keyboard shortcut unavailable. Check the Pause Menu or desktop setup on the PC.")
    if b"Positional touch unavailable" in session:
        report.append("Positional touch unavailable. Try button navigation and check the game build.")
    elif b"Positional touch ready" in session:
        report.append("Positional touch ready.")
    else:
        report.append("Positional touch unconfirmed.")
    pad_ready = any(line.startswith(b"iFruit virtual gamepad ready (") for line in session)
    if pad_ready:
        report.append("Virtual gamepad ready.")
    elif any(line.startswith(b"Gamepad injection unavailable.") for line in session):
        report.append("Gamepad unavailable. Enable SDL3 or XInput and restart the game.")
    else:
        report.append("Gamepad readiness unconfirmed. The plugin can load before phone controls work.")
        report.append("If the shader counter is advancing, let it finish. Check again in Story Mode.")

    # Registration happens on a game tick. It says nothing about pairing
    # or whether a screen sharing session is currently open.
    if b"Android tile registered" in session:
        report.append("Android tile registered.")
    elif b"Android tile unavailable: update VISE GameUI" in session:
        report.append("Android tile unavailable. Close the game and update VISE GameUI.")
    elif pad_ready:
        report.append("Android tile registration unconfirmed. Check the in-game phone in Story Mode.")
    return report


def setup_response():
    """Check only the fixed loopback download. No proxies, redirects, pairing or file writes."""
    from http.client import HTTPConnection, HTTPException
    from socket import timeout as socket_timeout

    conn = HTTPConnection("127.0.0.1", 18767, timeout=SETUP_TIMEOUT)
    try:
        conn.request("GET", "/iFruitCompanion.apk", headers={"Connection": "close"})
        with conn.getresponse() as response:
            if (response.status != 200
                    or response.headers.get_content_type() != "application/vnd.android.package-archive"
                    or response.length is None or not 0 < response.length <= 16 * 1024 * 1024):
                return "Unexpected response on port 18767. Check which application is using the port."
            if digest(response.read()) != EXPECTED_APK:
                return "Desktop setup served a different APK. Check which runner and package are active."
            return ("Desktop setup responded with the APK from this package. "
                    "This does not confirm which game is running or whether a phone is paired.")
    except ConnectionRefusedError:
        return "No listener on desktop setup port 18767. Check the game and relay startup."
    except (TimeoutError, socket_timeout):
        return SETUP_TIMEOUT_MESSAGE
    except (OSError, HTTPException, ValueError):
        return "Could not read the complete desktop setup response on port 18767."
    finally:
        conn.close()


def check_setup():
    # A socket timeout only limits individual reads. Also bound the total
    # wait if a different application on the port trickles a response.
    from threading import Thread

    if not re.fullmatch("[0-9a-f]{64}", EXPECTED_APK):
        print("Use install.py from the extracted VISE ZIP to check desktop setup.")
        return
    results = []
    worker = Thread(target=lambda: results.append(setup_response()), daemon=True)
    worker.start()
    worker.join(SETUP_TIMEOUT)
    print(results[0] if results else SETUP_TIMEOUT_MESSAGE)


def plugin_notice(root, target, log_mtime_ns):
    """Compare timestamps without requiring an installer receipt or opening a live ASI."""
    try:
        if target is None:
            # A copied log can be inspected in a folder without a VISE installation.
            folder = member(root, "plugins")
            if not plain(folder, directory=True):
                return
            target = member(folder, PLUGIN)
        if not plain(target):
            print("No installed plugin found here. The log may describe an earlier installation.")
        elif log_mtime_ns < target.lstat().st_mtime_ns:
            print("This log predates the installed plugin file. Launch again to check the current build.")
    except (OSError, ValueError):
        print("Plugin file could not be checked. Look for access problems, duplicate names or links.")


def diagnose(root, target=None):
    # Diagnostics are advisory. Missing, busy or rotated logs must never block
    # status, repair or removal. Do not follow links or guess between aliases.
    try:
        check(plain(root, directory=True), "Missing folder.")
        path = member(root, "vise.log")
        if not plain(path):
            print("No vise.log found. Check the runner folder after launching with VISE.")
            return
        limit = 4 * 1024 * 1024
        with path.open("rb") as file:
            info = os.fstat(file.fileno())
            offset = max(0, info.st_size - limit)
            # Include the preceding byte to recognize a line beginning
            # exactly at the window boundary. Never parse a partial header.
            file.seek(max(0, offset - 1))
            data = file.read(limit + 1)
            if offset:
                data = data.partition(b"\n")[2]
            end = os.fstat(file.fileno())
        if (info.st_size, info.st_mtime_ns) != (end.st_size, end.st_mtime_ns):
            print("VISE log changing. Check again after startup.")
            return
        stamp = datetime.fromtimestamp(info.st_mtime, timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
        print(f"VISE log last modified {stamp}. Historical evidence only. Check the time against your launch.")
        plugin_notice(root, target, info.st_mtime_ns)
        if data and not data.endswith(b"\n"):
            print("Incomplete VISE log line. Check again after startup.")
            return
        for message in startup_report(data.splitlines()):
            print(message)
    except (OSError, ValueError, OverflowError):
        print("Cannot read a unique regular vise.log. Check the folder, duplicate names and file access.")


def write(path, data):
    # Always stage beside the destination. A half-written plugin must never load.
    file = tempfile.NamedTemporaryFile(dir=path.parent, delete=False)
    temp = Path(file.name)
    try:
        with file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        os.replace(temp, path)
    finally:
        temp.unlink(missing_ok=True)


class Receipt(NamedTuple):
    installed: Optional[str]
    previous: Optional[str]
    pending: Optional[str] = None
    operation: Optional[str] = None


def state(receipt, current):
    if not plain(receipt):
        check(current is None, "Unmanaged plugin found. Check its origin. Use the original mod manager "
              "or see INSTALL.md for manual copies.")
        return Receipt(None, None)
    record = json.loads(read(receipt))
    check(isinstance(record, dict) and set(record) in (
        {"installed", "previous"}, {"installed", "previous", "pending"},
        {"installed", "previous", "pending", "operation"}
    ) and all(v is None or isinstance(v, str) and re.fullmatch("[0-9a-f]{64}", v)
              for key, v in record.items() if key != "operation"), "Invalid installer receipt.")
    if "pending" in record:
        # Old receipts stored only hashes. If the destination equals the
        # backup, never interpret a retry as a request to reverse that restore.
        dest = record["pending"]
        if "operation" not in record:
            record["operation"] = ("remove" if dest is None else
                                   "rollback" if dest == record["previous"] else "install")
        action = record["operation"]
        check(dest != record["installed"] and action in ("install", "remove", "rollback")
              and (dest is None) == (action == "remove")
              and (action != "rollback" or dest == record["previous"]), "Invalid pending action.")
        if current == dest:
            return Receipt(**record)
    check(current == record["installed"], "Plugin changed outside the installer. No files replaced.")
    return Receipt(**record)


def verified_backup(vault, previous):
    check(previous, "No prior managed version to restore.")
    payload = read(member(vault, previous + ".bak"))
    check(digest(payload) == previous, "Backup checksum mismatch. No files replaced.")
    return payload


def manual_upgrade_allowed(root):
    check(not plain(member(root, ".viper-vise-store.toml")),
          "VIper store found. Use the mod manager to upgrade this plugin.")


def guide(target, current, previous, resume, manual=None):
    choices = {}
    if manual:
        choices["upgrade-manual"] = f"Back up my manual {manual} copy and install this package."
    elif current != EXPECTED:
        choices["install"] = "Use the plugin in this package."
    if previous:
        choices["rollback"] = "Restore the previous managed plugin."
    if current is not None and not manual:
        choices["remove"] = "Remove the managed plugin and keep a backup."
    if resume:
        choices[resume] = "Finish the interrupted operation. Only the receipt will change."

    print(f"Runner folder: {target.parent.parent}")
    for name, description in choices.items():
        print(f"  {name:<10} {description}")
    action = input("Choose an action or press Enter to quit: ").strip().lower()
    if not action:
        return None
    check(action in choices, "That action is unavailable. No files changed.")
    print(f"Selected {action} for {target}")
    prompt = ("Did you copy this plugin yourself and close the game? Type yes: " if manual else
              "Is the game closed and do you want to continue? Type yes: ")
    if input(prompt).strip().lower() == "yes":
        return action
    return None


def verified_package():
    payload = read(Path(__file__).parent / "plugins" / PLUGIN)
    check(digest(payload) == EXPECTED, "Package mismatch. Extract a fresh copy of the VISE ZIP.")
    return payload


# Only adapt exact original libraries. Preserve line endings and
# keep a byte-for-byte original outside the scripts tree, including on retry.
COMMS = "843f04a13a14cce2f59d864b6f6c7dfc2521ad511a81316375e1858bf880796b"
PREVIOUS_CONTROLLED = "3863947093259cfe7b56f7e3015663cadc9e00f07bf0ece0eb61fd9082ac16ef"
CONTROLLED = "0ff03ee37d67d2cdeed5fa2d55ca9bdfc957d9b78ceab45ee252ad4b1779d75f"


# VISE 1.2.1 and 1.2.2 ship the same UTF-8-safe preview truncation.
# Do not accept the 0.9.8 adapter against either newer backup.
CALL_ADAPTERS = {
    COMMS: CONTROLLED,
    "26d9898e08c9e30b056e9644c61b832889c0a9945ea0b4e3420c76b937f1cd5a":
        "0acb825f23a8597ea755e9fd147ec6a2ed8249bd6fdb330e5353a73a6da8e5af",
}


def script_library(root, filename, name):
    directory = root
    for part in ("scripts", "lib"):
        directory = member(directory, part)
        check(plain(directory, directory=True), "Missing VISE scripts/lib folder.")
    path = member(directory, filename)
    check(plain(path) and path.stat().st_nlink == 1 and path.stat().st_size <= 256 * 1024,
          f"Expected a single regular {name} library.")
    return path


def call_library(root):
    return script_library(root, "phone_comms.luau", "PhoneComms")


def folder_library(root):
    return script_library(root, "vise_phone_folder_app.luau", "VISE Apps")


def with_controls(original):
    data = original.replace(b"\r\n", b"\n")
    expected = CALL_ADAPTERS.get(digest(data))
    check(expected and (original == data or original == data.replace(b"\n", b"\r\n")),
          "Unknown or modified PhoneComms library. Left the file unchanged.")
    source = data.decode()
    helper = read(Path(__file__).with_name("phone_controls.txt")).decode().replace("\r\n", "\n")

    def insert(anchor, before="", after=""):
        nonlocal source
        check(source.count(anchor) == 1, "Unexpected PhoneComms layout.")
        source = source.replace(anchor, before + anchor + after)

    insert("type CallState = {", after="\n    ifruit_attempt: number?,\n    ifruit_retired: boolean?,")
    insert("local function native_call_show(call: CallState, rec: ContactRec?)", before=helper + "\n")
    insert("    live_call = call", before='''    if direction == "out" then
        remote.serial += 1
        call.ifruit_attempt = remote.serial
    end
''')
    insert("local function native_call_end(call: CallState)", after='\n    report_call(call, "closed")')
    insert("        pcall(call.on_answer, rec.handle)\n    end", after="\n    report_call(call, call.phase)")
    insert("        direction = direction,\n    })", after="\n    if incoming then report_call(call, call.phase) end")
    insert('            end_call(if incoming then "decline" elseif call.phase == "ringing" then "cancel" else "hangup")',
           after="\n        elseif remote.token then\n            remote_input(call, connect_call, end_call)")
    insert("    release_native()", after='''
    local token = remote.token
    remote.token, remote.pending = nil, nil
    if token and type(bus.off) == "function" then pcall(bus.off, token) end''')
    result = source.encode()
    check(digest(result) == expected, "Wrong call adapter. Extract the complete matching ZIP.")
    return result if data == original else result.replace(b"\n", b"\r\n")


WALLPAPER = "9ab3bf3e5f59e4c107dc9c68becda644feaae7e8a6f8d7344121b9058c89b8d9"
PREVIOUS_WALLPAPER = "614eb202be735e66ed5ad8d3ebb38e848a8e085d1076662999fd19120fa43183"


WIRED_WALLPAPER = "05da2a3c2edc8e7e9c98bb9b17460dd41ddfb66c767b2752b852b9aed1a6df61"


def wallpaper_script(root):
    folder = member(root, "scripts")
    check(plain(folder, directory=True), "Missing VISE scripts folder.")
    path = member(folder, "phone_background.luau")
    check(plain(path) and path.stat().st_nlink == 1 and path.stat().st_size <= 256 * 1024,
          "Expected a single regular Phone Wallpaper script.")
    return path


def with_wallpaper(original):
    data = original.replace(b"\r\n", b"\n")
    check(digest(data) == WALLPAPER and original in (data, data.replace(b"\n", b"\r\n")),
          "Unknown or modified Phone Wallpaper script. Use version 1.0.0.")
    helper = read(Path(__file__).with_name("wallpaper_controls.txt")).replace(b"\r\n", b"\n")
    result = data
    for anchor, before in (
        (b"local function paint()", helper + b"\n"),
        (b'        if clock - view.touched > 0.6 then art("edit")',
         b'        if remote.hidden then return end\n        if clock - view.touched > 0.6 then zoom_bar() end\n'),
        (b"    return yes\n", b'    if not yes and remote.key and select(1, ...) == remote.key then return true end\n'),
        (b'    if dir == "" then', b'    if dir == "" and remote.step then return remote.step end\n'),
        (b"    read_input(math.min", b"    remote_input()\n"),
        (b"    local heard = tell()", b"    report_screen()\n"),
    ):
        check(result.count(anchor) == 1, "Unexpected Phone Wallpaper layout.")
        result = result.replace(anchor, before + anchor)
    check(digest(result) == WIRED_WALLPAPER, "Wrong wallpaper adapter. Extract the complete ZIP.")
    return result if original == data else result.replace(b"\n", b"\r\n")


TRAP = "4722732a0b580adf1ef6b0ba76a50187f9c2a66b1ccd91775279bd6f532a343b"
WIRED_TRAP = "d08fde0b658437a53ab6f8737682d4823e075865743199a53790ee1bee40d1ea"


def trap_script(root):
    folder = member(root, "scripts")
    check(plain(folder, directory=True), "Missing VISE scripts folder.")
    path = member(folder, "drug_menu.luau")
    check(plain(path) and path.stat().st_nlink == 1 and path.stat().st_size <= 256 * 1024,
          "Expected a single regular VICEHUSTLING menu script.")
    return path


def with_trap(original):
    data = original.replace(b"\r\n", b"\n")
    check(digest(data) == TRAP and original in (data, data.replace(b"\n", b"\r\n")),
          "Unknown or modified TRAP script. Use VICEHUSTLING 1.7.1.")
    helper = read(Path(__file__).with_name("trap_controls.txt")).replace(b"\r\n", b"\n")
    result = data
    for anchor, replacement in (
        (b"-- ---- Drawing ----", helper),
        (b"for i = first, math.min(rows, first + fit - 1) do",
         b"if REAL and card then inbox.ifruit.list = {x=x, right=x+w, y=ry, h=rh, first=first, fit=fit} end\n"
         b"\tfor i = first, math.min(rows, first + fit - 1) do"),
        (b"local w = #nm * CW + 9",
         b"local w = #nm * CW + 9\n\t\tif REAL then inbox.ifruit.tabs[i] = {tx, tx+w} end"),
        (b"local function real_paint()",
         b"local function real_paint()\n\tinbox.ifruit.paint, inbox.ifruit.list = nil, nil"),
        (b"painted[i] = nil\n\tend\nend",
         b"painted[i] = nil\n\tend\n\tinbox.ifruit.paint = inbox.ifruit.model()\nend"),
        (b"elseif k_use or p_a then\n\t\tuse(sel)\n\tend",
         b"elseif k_use or p_a then\n\t\tuse(sel)\n\t\treturn\n\tend\n"
         b"\tif up or dn or hold then return end\n"
         b"\tfor i = 1, 10 do if was[i] then return end end\n"
         b"\tinbox.ifruit.idle = tick"),
        (b"if not listk then\n\t\tkeys()\n\tend",
         b"if not listk then\n\t\tkeys()\n\tend\n\tinbox.ifruit.step()"),
    ):
        check(result.count(anchor) == 1, "Unexpected TRAP layout.")
        result = result.replace(anchor, replacement)
    check(digest(result) == WIRED_TRAP, "Wrong TRAP adapter. Extract the complete ZIP.")
    return result if original == data else result.replace(b"\n", b"\r\n")


PALMSHIFT = "90cf41e7214cc7dfac0a69b6afe6b10c04eb1fda9db4695b1905b6b098cc5841"
PREVIOUS_PALMSHIFT = "a5c337003f12df27637f0c04c825e6e715053970ccc84609a4cab942cfde1aa7"
WIRED_PALMSHIFT = "2e09d0407484c84a3c461e6b1761f61cc17961a465e62c6a3636b8b73f3780d2"


def palmshift_script(root):
    folder = member(root, "scripts")
    check(plain(folder, directory=True), "Missing VISE scripts folder.")
    path = member(folder, "palmshift_rt.luau")
    check(plain(path) and path.stat().st_nlink == 1 and path.stat().st_size <= 256 * 1024,
          "Expected a single regular Palmshift RT script.")
    return path


def with_palmshift(original):
    data = original.replace(b"\r\n", b"\n")
    check(digest(data) == PALMSHIFT and original in (data, data.replace(b"\n", b"\r\n")),
          "Unknown or modified Palmshift RT script. Use Palmshift RT 2.0.0.")
    helper = read(Path(__file__).with_name("palmshift_controls.txt")).replace(b"\r\n", b"\n")
    result = data

    def replace(anchor, value, count=1):
        nonlocal result
        check(result.count(anchor) == count, "Unexpected Palmshift RT layout.")
        result = result.replace(anchor, value)

    replace(b"local function clean()", b'''local touch={boxes={},revision=0}
local function forget_touch()
    touch.page,touch.sent,touch.pending=nil,nil,nil
end
local function clean()
    forget_touch()''')
    replace(b"local function stop(reason)", b"local function stop(reason)\n    forget_touch()")
    replace(b"local function input()", helper + b"\nlocal function input()")
    replace(b'press(88,"X")', b'shortcut', 4)
    replace(b'press(0xDB,"X")', b'shortcut')
    gate = b"    if registration and registration.sent then return end"
    replace(gate, gate + b'''
    -- VICEHUSTLING treats even polling [ as a request to mask game controls.
    -- Keep the X pad edge and the alphabet loop for physical typing.
    local shortcut=if mode=="search" then padEdges.X
        elseif mode=="registered" or mode=="fleet" or mode=="grid" or mode=="details" then press(88,"X") else false
    if back or yes or dx~=0 or dy~=0 or shortcut then
        touch.pending=nil
    else
        local key,index=read_touch()
        if index then
            if mode=="grid" then
                focus=if index>0 then 0 else -1
                if index>0 then pos=index end
            else row=index end
        end
        if key=="A" then yes=true
        elseif key=="B" then back=true
        elseif key=="X" then shortcut=true
        elseif key=="up" then dy=-1
        elseif key=="down" then dy=1
        elseif key=="left" then dx=-1
        elseif key=="right" then dx=1 end
    end''')
    # Register targets while drawing. Disabled buttons and gaps stay inert.
    for anchor, after in (
        (b'local function page()', b'    table.clear(touch.boxes)'),
        (b'local function button(i,y,label,value,h,selected)', b'''    if mode=="registered" then
        hit(28,y,562,h or 78,if i==1 then "X" else "B")
    elseif not (mode=="nativeBuy" and i==1 and registration and not registration.ready) then
        hit(28,y,562,h or 78,"A",i)
    end'''),
        (b'local selected=(j==1)==native', b'        if not selected then hit(28+(j-1)*285,137,277,55,if j==1 then "left" else "right") end'),
        (b'local on=index==row', b'        hit(28,y,562,163,"A",index)'),
        (b'    tabs(true)', b'    hit(340,968,250,48,"X")'),
        (b'D.rect(28,135,562,55,if focus==-1 then mint else card)', b'''        hit(28,135,52,55,"left",-1)
        hit(80,135,207,55,"right",-1)
        hit(287,135,303,55,"A",-1)'''),
        (b'local on=focus==0 and j==pos', b'            hit(x,y,275,220,"A",j)'),
        (b'D.rect(28,901,562,61,if focus==1 then mint else card)', b'        hit(28,901,562,61,"X")'),
        (b'D.rect(x,y,61,72,if j==row then mint else card)', b'            hit(x,y,61,72,"X",j)'),
        (b'D.round_rect(28,y,562,311,19,if row==j then mint else card)', b'            hit(28,y,562,311,"A",j)'),
        (b'if not owned() then footer="< >  Palmshift" end', b'            if msg=="" and not issue then hit(28,1012,562,68,if owned() then "X" else "right") end'),
        (b'if not ok then error(err) end\n    warm+=1', b'    publish()'),
    ):
        replace(anchor, anchor + b"\n" + after)
    replace(b'text("X  +     B  "..T("delete").."     A  OK",38,788,26,ink,551)', b'''for j,label in {"X  +","B  "..T("delete"),"A  OK"} do
            local x=36+(j-1)*189
            D.rect(x,765,172,76,card)
            text(label,x+12,788,26,ink,148)
            hit(x,765,172,76,if j==1 then "X" elseif j==2 then "B" else "A")
        end''')
    replace(b'if not refreshAccount(dt) and attached and age>0.25 then input() end',
            b'if refreshAccount(dt) then forget_touch() elseif attached and age>0.25 then input() else touch.pending=nil end')
    check(digest(result) == WIRED_PALMSHIFT, "Wrong Palmshift adapter. Extract the complete ZIP.")
    return result if original == data else result.replace(b"\n", b"\r\n")


APPS = "9b3f2e2bac99d8c7a708e5988442f93fa9795cc7958f5f4d459569893e90edb8"
PREVIOUS_APPS = "11cae8a49e62a93c2836b26a6bc2ff7b0b4d9bd832c2ff46a58240d11e592cc2"
WIRED_APPS = "01b178658f6a7d1129224801df0c730fe7e73eadd0ae0459de364c2c6bad357b"


def with_apps(original):
    data = original.replace(b"\r\n", b"\n")
    check(digest(data) == APPS and original in (data, data.replace(b"\n", b"\r\n")),
          "Unknown or modified VISE Apps library. Use VISE Apps 0.2.0.")
    helper = read(Path(__file__).with_name("folder_controls.txt")).replace(b"\r\n", b"\n")
    result = data
    for anchor, before in (
        (b"    local function close_folder()", helper + b"\n"),
        (b"        folder.open = false\n        folder.release", b"        forget_grid()\n"),
        (b"        log(\"opens \" .. a.label)", b"        forget_grid()\n"),
        (b"        held = s\n", b"        folder_touch(s, press)\n"),
        (b"        local s = W / 618", b"        table.clear(remote.tiles)\n"),
        (b"            local ix = cx - icon_size / 2",
         b"            local u, v = RT_W / W, RT_H / H\n"
         b"            remote.tiles[i] = { left=(cx - cell_w/2 + 5*s)*u, right=(cx + cell_w/2 - 5*s)*u,\n"
         b"                top=(iy - 8*s)*v, bottom=(iy + icon_size + 46*s)*v }\n"),
        (b"                if ok and phone.on == nil then", b"                report_grid(ok)\n"),
        (b"            local x, y, w, h = phone_box(sw, sh)", b"            forget_grid()\n"),
    ):
        check(result.count(anchor) == 1, "Unexpected VISE Apps layout.")
        result = result.replace(anchor, before + anchor)
    check(digest(result) == WIRED_APPS, "Wrong Apps adapter. Extract the complete ZIP.")
    return result if original == data else result.replace(b"\n", b"\r\n")


CONTROLS = ("palmshift", "apps", "trap", "wallpaper", "calls")
ADAPTERS = tuple(f"{verb}-{name}" for name in CONTROLS for verb in ("enable", "disable"))


def plan_adapter(root, vault, action, *, optional=False):
    """Validate now, then recheck the files when applying the change under the setup lock."""
    if action.endswith("-palmshift"):
        name, locate, adapt = "Palmshift", palmshift_script, with_palmshift
        filename, expected, previous_digest = "palmshift-original.bin", PALMSHIFT, PREVIOUS_PALMSHIFT
        enabled = "Palmshift touch enabled."
    elif action.endswith("-apps"):
        name, locate, adapt = "VISE Apps", folder_library, with_apps
        filename, expected, previous_digest = "apps-original.bin", APPS, PREVIOUS_APPS
        enabled = "Apps touch enabled."
    elif action.endswith("-trap"):
        name, locate, adapt = "TRAP", trap_script, with_trap
        filename, expected, previous_digest = "trap-original.bin", TRAP, None
        enabled = "TRAP touch enabled."
    elif action.endswith("-wallpaper"):
        name, locate, adapt = "Phone Wallpaper", wallpaper_script, with_wallpaper
        filename, expected, previous_digest = "wallpaper-original.bin", WALLPAPER, PREVIOUS_WALLPAPER
        enabled = "Wallpaper touch enabled."
    else:
        name, locate, adapt = "PhoneComms", call_library, with_controls
        filename, expected, previous_digest = "phone-comms-original.bin", COMMS, PREVIOUS_CONTROLLED
        enabled = "PhoneComms call controls enabled."
    backup = member(vault, filename)
    saved = plain(backup)
    if optional and not saved:
        return None
    path = locate(root)
    current = read(path)
    if saved:
        check(backup.stat().st_nlink == 1 and backup.stat().st_size <= 256 * 1024,
              f"Unexpected {name} backup.")
    original = read(backup) if saved else current
    adapted = adapt(original)
    # Only upgrade the exact earlier adapter with its verified backup.
    # Mixed or externally changed line endings still count as edits.
    previous = saved and digest(current.replace(b"\r\n", b"\n")) == previous_digest
    if previous:
        check(digest(original.replace(b"\r\n", b"\n")) == expected,
              f"{name} backup version mismatch.")
        lf = current.replace(b"\r\n", b"\n")
        previous = current == (lf.replace(b"\n", b"\r\n") if b"\r\n" in original else lf)
    check(previous or current in (original, adapted), f"{name} changed. Preserved the library and backup.")
    enabling = action.startswith("enable-")
    check(enabling or saved, f"No managed {name} backup to restore.")
    wanted = adapted if enabling else original

    def apply():
        if not saved:
            with backup.open("xb") as file:
                file.write(original)
                file.flush()
                os.fsync(file.fileno())
        check(read(backup) == original and locate(root) == path and read(path) == current,
              f"{name} changed during setup.")
        if current != wanted:
            write(path, wanted)
        check(read(path) == wanted, f"Could not verify the {name} library.")
        if not enabling:
            # Only retire the active backup after the exact original is back.
            # A later VISE upgrade must not strand the plugin removal command.
            check(read(backup) == original, f"{name} backup changed during restore.")
            backup.unlink()
            print(f"Original {name} restored.")
        else:
            print(enabled)

    return apply


def manage(action, root, force_standalone=False):
    if force_standalone:
        manage_standalone(action, root)
        return
    if action == "diagnose":
        if has_standalone_receipt(root) or (
            is_standalone_folder(root) and not plain(member(root, "vise.log"))
        ):
            manage_standalone(action, root)
            return
        diagnose(root)
        return
    if is_standalone_folder(root) and not is_vise_present(root):
        manage_standalone(action, root)
        return
    check(action in ("status", "setup", "install", "upgrade-manual", "remove", "rollback", *ADAPTERS), "Unknown action.")
    target, vault, receipt = locations(root)
    old = read(target) if plain(target) else None
    current = digest(old) if old is not None else None
    # A matching digest identifies the file. Only a receipt establishes
    # installer ownership. Leave matching external installs read-only.
    unmanaged = current is not None and not plain(receipt)
    if unmanaged and current == EXPECTED:
        check(action in ("setup", "status"),
              "Plugin already matches this package. Use the original mod manager or manual method for changes.")
        preflight(root)
        verified_package()
        print("Plugin matches this package. No installer receipt. No changes needed.")
        print("For updates or removal, use the original mod manager or manual method.")
        diagnose(root, target)
        if action == "status":
            print("Unmanaged SHA-256:", current)
            print("Package SHA-256:", EXPECTED)
        return

    manual = MANUAL_RELEASES.get(current) if unmanaged else None
    if manual:
        check(action in ("setup", "status", "upgrade-manual"),
              f"Unmanaged {manual} plugin. Use upgrade-manual only for your own manual copy.")
        record = Receipt(current, None)
    else:
        record = state(receipt, current)
    # The receipt is created before replacing the plugin. Interrupted manual
    # upgrades look like installs from a known release, even after replacement.
    pending_release = record.operation == "install" and record.installed in MANUAL_RELEASES
    if manual or pending_release:
        manual_upgrade_allowed(root)
    if action == "upgrade-manual":
        check(manual or (pending_release and record.pending == EXPECTED),
              "Expected a manual copy of the original 0.8.0, 0.9.0 or 1.0.0-rc.1 plugin.")
        action = "install"

    def recheck():
        check(locations(root) == (target, vault, receipt)
              and (read(target) if plain(target) else None) == old
              and (not plain(receipt) if manual else state(receipt, current) == record),
              "Installation changed. Try again.")
        if manual or pending_release:
            manual_upgrade_allowed(root)

    applied = record.operation is not None and current == record.pending
    previous = record.previous
    if applied:
        previous = None if record.operation == "rollback" else record.installed
    resume = record.operation if applied else None
    if resume == "install" and current != EXPECTED:
        resume = None
    if action != "remove" and not action.startswith("disable-"):
        preflight(root)
    if action in ("install", "status", "setup"):
        payload = verified_package()
    if action in ("status", "setup"):
        if record.operation:
            phase = "file change complete" if applied else "file change pending"
            print(f"Interrupted {record.operation} ({phase}). Repeat that command with the same package.")
        if previous:
            verified_backup(vault, previous)
        if manual:
            print(f"Unmanaged {manual} plugin matches the original release.")
            print("Use upgrade-manual only if you copied it yourself. If a mod manager installed it, "
                  "cancel and update through that manager.")
        else:
            print("Plugin:", "absent" if current is None else
                  "matches this package" if current == EXPECTED else "different managed build")
            if current in MANUAL_RELEASES:
                print("Installed release:", MANUAL_RELEASES[current])
        if plain(vault, directory=True) and plain(member(vault, "palmshift-original.bin")):
            wired = digest(read(palmshift_script(root)).replace(b"\r\n", b"\n"))
            print("Palmshift touch enabled." if wired == WIRED_PALMSHIFT else
                  "Older Palmshift controls. Run enable-palmshift to update." if wired == PREVIOUS_PALMSHIFT
                  else "Check Palmshift backup.")
        if plain(vault, directory=True) and plain(member(vault, "apps-original.bin")):
            wired = digest(read(folder_library(root)).replace(b"\r\n", b"\n"))
            print("Apps touch enabled." if wired == WIRED_APPS else
                  "Older Apps controls. Run enable-apps to update." if wired == PREVIOUS_APPS
                  else "Check Apps backup.")
        if plain(vault, directory=True) and plain(member(vault, "trap-original.bin")):
            wired = digest(read(trap_script(root)).replace(b"\r\n", b"\n"))
            print("TRAP touch enabled." if wired == WIRED_TRAP else "Check TRAP backup.")
        if plain(vault, directory=True) and plain(member(vault, "wallpaper-original.bin")):
            wired = digest(read(wallpaper_script(root)).replace(b"\r\n", b"\n"))
            print({WIRED_WALLPAPER: "Wallpaper touch enabled.",
                   PREVIOUS_WALLPAPER: "Found older wallpaper controls. Run enable-wallpaper to update."}
                  .get(wired, "Check Phone Wallpaper backup."))
        if plain(vault, directory=True) and plain(member(vault, "phone-comms-original.bin")):
            library = read(call_library(root)).replace(b"\r\n", b"\n")
            known = {pin: "original library" for pin in CALL_ADAPTERS}
            known.update({pin: "call controls enabled" for pin in CALL_ADAPTERS.values()})
            known[PREVIOUS_CONTROLLED] = "older controls, run enable-calls to update"
            print("PhoneComms:", known.get(digest(library), "changed externally"))
        if previous in MANUAL_RELEASES:
            print("Rollback would restore:", MANUAL_RELEASES[previous])
        diagnose(root, target)
        if action == "status":
            print("Unmanaged SHA-256:" if manual else "Managed SHA-256:", current or "absent")
            print("Package SHA-256:", EXPECTED)
            print("Verified backup SHA-256:", previous or "none")
            return
        action = guide(target, current, previous, resume, manual)
        if action == "upgrade-manual":
            action = "install"
        if not action:
            print("No files changed.")
            return
        # The runner or another installer may have changed while waiting
        # for input. Never apply a stale choice to a different installation.
        recheck()
        if action != "remove":
            preflight(root)

    finish = action == resume
    if action in ADAPTERS:
        check(not record.operation and current == EXPECTED,
              "Install this package first or finish the interrupted operation.")
        if action.startswith("enable-"):
            verified_package()
        if action == "enable-palmshift":
            check(plain(member(root, "vodka.exe")) and plain(member(target.parent, "PalmshiftInventory.asi")),
                  "Install Palmshift RT on stock Vodka first.")
        if action == "enable-apps":
            check(plain(member(root, "vodka.exe")) and plain(member(target.parent, "vise-phone-folder.asi")),
                  "Install VISE Apps on stock Vodka first.")
        if action == "enable-trap":
            check(plain(member(root, "vodka.exe")) and plain(member(target.parent, "drug-inv.asi")),
                  "Install VICEHUSTLING on stock Vodka first.")
        if action == "enable-wallpaper":
            check(plain(member(root, "vodka.exe")) and plain(member(target.parent, "phone_background.asi")),
                  "Install Phone Wallpaper on stock Vodka first.")
    elif action == "install":
        if current == EXPECTED and not finish:
            print("Already installed.")
            return
    elif action == "rollback":
        if not finish:
            payload = verified_backup(vault, previous)
    else:
        if current is None and not finish:
            print("Already removed.")
            return
        payload = None

    vault.mkdir(exist_ok=True)
    lock = member(vault, "setup.lock")
    plain(lock)
    with lock.open("a+b") as guard:
        if os.name == "nt":
            import msvcrt
            guard.seek(0)
            msvcrt.locking(guard.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        recheck()
        if action in ADAPTERS:
            apply = plan_adapter(root, vault, action)
            apply()
            return
        # Check every managed script and plugin backup before restoring any
        # controls. A later conflict must not disable earlier integrations.
        restores = []
        if action in ("remove", "rollback"):
            for name in CONTROLS:
                restore = plan_adapter(root, vault, "disable-" + name, optional=True)
                if restore is not None:
                    restores.append(restore)
        if finish and previous:
            verified_backup(vault, previous)
        if not finish and old is not None:
            backup = member(vault, current + ".bak")
            if not plain(backup):
                write(backup, old)
            check(read(backup) == old, "Backup verification failed. No files replaced.")
        for restore in restores:
            restore()
        if finish:
            write(receipt, json.dumps(dict(installed=current, previous=previous)).encode())
            print(f"Completed interrupted {action}. Plugin already matched the requested state.")
            return
        replace(target, receipt, current, previous, payload, action)
    print(f"Verified {action} at {target}. Backups and receipt in {vault}.")


def replace(target, receipt, current, previous, payload, action):
    new = digest(payload) if payload is not None else None

    def save(**fields):
        write(receipt, json.dumps(fields).encode())

    save(installed=current, previous=previous, pending=new, operation=action)
    if payload is None:
        target.unlink()
    else:
        write(target, payload)
        check(read(target) == payload, "Installed plugin verification failed.")
    # An undo consumes the previous version. Keep its backup on disk, but
    # never turn a second rollback into an upgrade.
    save(installed=new, previous=None if action == "rollback" else current)


if __name__ == "__main__":
    # Redirected Windows logs can use a code page that cannot represent the
    # runner's name. Keep the real path intact and escape only log output.
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="backslashreplace")
    parser = argparse.ArgumentParser(description=__doc__, epilog="Run with no arguments for guided setup.")
    parser.add_argument("action", choices=("status", "diagnose", "install", "upgrade-manual", "rollback", "remove", *ADAPTERS),
                        help="diagnose reads the last VISE log, including for manual installs")
    parser.add_argument("--standalone", action="store_true",
                        help="install or manage version.dll standalone mode without VISE")
    parser.add_argument("--check-setup", action="store_true",
                        help="with diagnose, also verify the APK served on local port 18767")
    parser.add_argument("folder", type=Path, help="Folder containing the runner EXE (and VISE for VISE mode)")
    try:
        if len(sys.argv) == 1:
            print("iFruit Companion for VISE and standalone Windows runners")
            print("Close the game. Choose the folder containing vodka.exe, victory-amd.exe or suspect-native.exe.")
            folder = input("Runner folder (Enter to quit): ").strip()
            if len(folder) >= 2 and folder[0] == folder[-1] and folder[0] in ("'", '"'):
                folder = folder[1:-1]
            if folder:
                manage("setup", Path(folder).expanduser().absolute())
        else:
            args = parser.parse_args()
            if args.check_setup and args.action != "diagnose":
                parser.error("--check-setup requires diagnose")
            manage(args.action, args.folder.absolute(), force_standalone=args.standalone)
            if args.check_setup:
                check_setup()
    except EOFError:
        print("Setup cancelled. No files changed.")
    except KeyboardInterrupt:
        sys.exit("Setup cancelled. If a file change was underway, run status before retrying.")
    except (OSError, ValueError) as error:
        sys.exit(f"iFruit setup stopped: {error}")
