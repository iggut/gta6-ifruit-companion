#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Opt-in PengVIn renderer integration. Run as the launcher user, never as root."""

import argparse
import errno
import fcntl
import hashlib
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile
import tomllib

UNIT = "ifruit-pengvin-renderer"
PATCH = "pengvin-0.3.1-phone.patch"
POST_PAINT = "pengvin-post-paint.patch"
PHONE_VIEW = "pengvin-phone-view.patch"
CAMERA_READBACK = "pengvin-camera-readback.patch"
OPTIONAL_PATCHES = {
    POST_PAINT: "Keeping the original phone capture path.",
    PHONE_VIEW: "Keeping PengVIn's normal first-person camera behavior.",
    CAMERA_READBACK: "Keeping PengVIn's original camera readback allocation.",
}
MARKER = ".ifruit-stock"
MOD = "ifruit-companion"


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def enabled(root):
    mod = root / "mods" / MOD
    state = root / "mods/.pengvin/state.toml"
    if not (mod / "mod.toml").is_file() or not state.is_file():
        return False
    with state.open("rb") as f:
        return tomllib.load(f).get("enabled", {}).get(MOD) is True


def camera_markers(binary):
    # Look for the control and trace strings without executing the launcher
    # or loading the entire executable into memory.
    markers = {b"IFRUIT_CAMERA_READBACK", b"camera readback idle"}
    overlap = max(map(len, markers)) - 1
    tail = b""
    with binary.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            data = tail + chunk
            markers = {marker for marker in markers if marker not in data}
            if not markers:
                return True
            tail = data[-overlap:]
    return False


def status(root):
    current = root / "current"
    if not current.is_symlink():
        raise RuntimeError("No launcher-managed PengVIn version selected.")
    active = current.resolve(strict=True)
    binary = active / "pengvin"
    if (active.parent != root / "versions" or not re.fullmatch(r"[0-9a-f]{12}-[\w-]+", active.name)
            or binary.is_symlink() or not binary.is_file()):
        raise RuntimeError("Expected a launcher-managed PengVIn executable.")
    mod = root / "mods" / MOD
    installed = (mod / "mod.toml").is_file()
    active_mod = enabled(root)
    state = "enabled" if active_mod else "disabled or missing launcher state"
    patch = (mod / CAMERA_READBACK).is_file()
    detected = camera_markers(binary)
    if not current.is_symlink() or current.resolve() != active:
        raise RuntimeError("Launcher changed versions. Run status again.")
    print(f"Selected for next launch: {active.name}")
    print("Companion:", state if installed else "not installed")
    print("Camera reuse patch in installed mod:", "present" if patch else "missing")
    print("Camera reuse markers in executable:", "found" if detected else "not found")
    if not installed or not patch:
        print("Install or upgrade the desktop mod to get the optional renderer helper and patch.")
    elif not active_mod:
        print("Enable iFruit Companion in the launcher before using the helper.")
    elif not detected:
        print("For camera reuse, close PengVIn and run the helper's install command.")
        print("Check the build log for compatibility if the markers remain absent.")
    if detected:
        print("Restart PengVIn after an update. Only a runtime trace confirms reuse.")


def switch(current, old, new, work):
    if not current.is_symlink() or current.resolve() != old:
        raise RuntimeError("Launcher changed versions. Skipping activation.")
    if not os.access(new / "pengvin", os.X_OK):
        raise RuntimeError(f"Missing executable in {new}")
    link = work / "current"
    link.symlink_to(new.relative_to(current.parent))
    link.replace(current)
    print(f"Activated {new.name}. Restart PengVIn to use this version.")


def patch_files(mod):
    # Older installations only ship PATCH. Snapshot the bytes so an upgrade
    # cannot replace a patch between probing it and running the build.
    files = {}
    for name in (PATCH, *OPTIONAL_PATCHES):
        try:
            files[name] = (mod / name).read_bytes()
        except FileNotFoundError:
            pass
    return files


def post_paint_patch(source, data):
    # PengVIn d99fc845 moved both modules across the GPU/Vulkan crate
    # boundary. Keep one patch and probe the resulting bytes as usual.
    gpu = source / "crates/pengvin-gpu/src"
    vk = source / "crates/pengvin-vk/src"
    if ((gpu / "screens.rs").exists() or (gpu / "d3d12x/texture_layers.rs").exists()
            or not (vk / "screens.rs").is_file() or not (vk / "texture_layers.rs").is_file()):
        return data
    for old, new in (
        (b"crates/pengvin-gpu/src/screens.rs", b"crates/pengvin-vk/src/screens.rs"),
        (b"crates/pengvin-gpu/src/d3d12x/texture_layers.rs", b"crates/pengvin-vk/src/texture_layers.rs"),
        (b"pengvin_gpu::screens::", b"pengvin_vk::screens::"),
        (b"pengvin_gpu::d3d12x::texture_layers::", b"pengvin_vk::texture_layers::"),
        (b"pub(crate) fn count(", b"pub fn count("),
        (b"pub(crate) fn deliver_frame(", b"pub fn deliver_frame("),
    ):
        data = data.replace(old, new)
    # ea4357c8 made home-screen rotation and edits optional. Keep the
    # host's conditions as context, including when checking reverse apply.
    phone = source / "crates/pengvin-runtime/src/phone/mod.rs"
    if phone.is_file() and not phone.is_symlink():
        host = phone.read_bytes()
        if host.count(b"mod penguins;\npub(crate) mod picture;\nmod places;") == 1:
            data = data.replace(b" mod penguins;\n mod picture;\n mod places;",
                                b" mod penguins;\n pub(crate) mod picture;\n mod places;", 1)
        rotation = (b"// It stays so once the app is closed, if the home can be turned too.\n"
                    b"                    open_apps(|o| o.hold(landscape && extras()));")
        edits = (b"let edits = if extras() { SECOND } else { 0 };\n"
                 b"    HOME_TAKES.store(edits | past, Ordering::Release);")
        if host.count(rotation) == host.count(edits) == 1:
            data = data.replace(
                b"// It stays so once the app is closed.\n                     open_apps(|o| o.hold(landscape));",
                rotation.replace(b"\n", b"\n "), 1)
            data = data.replace(
                b"     HOME_TAKES.store(SECOND | past, Ordering::Release);",
                b"     " + edits.replace(b"\n", b"\n "), 1)
            data = data.replace(b"@@ -1630,11 +1843,16 @@ fn upright(",
                                b"@@ -1630,12 +1843,17 @@ fn upright(", 1)
    return data


def readback_patch(source, data):
    # d0ee89f1 starts the completion thread before submitting GPU work.
    # Match its existing context without moving or changing that thread.
    capture = source / "crates/pengvin-gpu/src/d3d12x/capture.rs"
    if not capture.is_file() or capture.is_symlink():
        return data
    worker = (b"    let (hand, taken) = std::sync::mpsc::sync_channel::<Box<dyn FnOnce() + Send>>(1);\n"
              b'    pengvin_linux::thread::spawn(pengvin_linux::thread::Class::Background, '
              b'"pengvin capture", 0, move || {\n'
              b"        if let Ok(finish) = taken.recv() {")
    if capture.read_bytes().count(worker) != 1:
        return data
    return data.replace(
        b"     let job = ctx.send_once(ctx.graphics_queue(), waits, &[], |cmd| {\n"
        b"         let layout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;\n"
        b"         let (image, view) = canvas.target();",
        b" " + worker.replace(b"\n", b"\n "), 1)


def needed_patches(source, files):
    def applies(data, *flags):
        return subprocess.run(["git", "apply", "--check", *flags], input=data,
                              cwd=source, stderr=subprocess.DEVNULL).returncode == 0

    if PATCH not in files:
        raise FileNotFoundError(f"Missing renderer patch {PATCH}")
    patches = []
    for name, data in files.items():
        if name == POST_PAINT:
            data = post_paint_patch(source, data)
        elif name == CAMERA_READBACK:
            data = readback_patch(source, data)
        if applies(data, "--reverse"):
            print(f"This renderer already includes {name}.")
        # Each optional patch must work on stock and alongside the patches
        # already selected. A conflict must not disable unrelated features.
        elif name in OPTIONAL_PATCHES and (
            not applies(data) or (patches and not applies(b"\n".join([*patches, data])))
        ):
            print(f"This revision does not support {name}. {OPTIONAL_PATCHES[name]}")
        else:
            patches.append(data)
    return patches


def build(root, stock, work, patches):
    version = work / "version"
    source = version / "source"
    for data in patches:
        run("git", "apply", input=data, cwd=source)
    target = work / "target"
    # Reuse compiler output only on copy-on-write filesystems. Cargo must
    # never write through hard links into the launcher's build cache.
    cache = root / "staging/target"
    if cache.is_dir() and not cache.is_symlink():
        copy = subprocess.run(["cp", "-a", "--reflink=always", cache, target],
                              stderr=subprocess.DEVNULL)
        if copy.returncode and target.exists():
            shutil.rmtree(target)
    flags = []
    if re.search(r"^interpreted\s*=", (source / "apps/pengvin/Cargo.toml").read_text(), re.M):
        flags = ["--no-default-features", "--features", "launcher"]
    # Cargo can leave rustc workers writing into the directory after it
    # exits. Isolate just this build so cancelling it cannot stop the launcher.
    command = ["cargo", "build", "--target-dir", target, "--release", "--locked",
               "-j", "4", "-p", "pengvin", *flags]
    with subprocess.Popen(command, cwd=source, start_new_session=True) as child:
        try:
            status = child.wait()
        except BaseException:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            raise
        if status:
            raise subprocess.CalledProcessError(status, command)
    exe = target / "release/pengvin"
    run(exe, "--version")
    exe.replace(version / "pengvin")
    (version / MARKER).write_text(stock.name)
    return version


def prune(builds):
    # Recognize the old TemporaryDirectory layout as well as incomplete
    # copies. Never follow a link or empty an unrelated directory.
    for work in builds.iterdir():
        if (re.fullmatch(r"tmp[a-z0-9_]{8}", work.name)
                and not work.is_symlink() and work.is_dir()
                and all(p.name in {"version", "target", "current"} for p in work.iterdir())):
            shutil.rmtree(work)


def sync(root, restore=False):
    builds = root / ".ifruit-builds"
    if not (root / "current").is_symlink() and not builds.exists():
        return
    # Serialize helpers separately from update.lock. The launcher can still
    # update during Cargo, but another helper never prunes a live workspace.
    builds.mkdir(mode=0o700, exist_ok=True)
    fd = os.open(builds, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        if not os.path.samestat(os.fstat(fd), builds.lstat()):
            raise RuntimeError("Renderer workspace changed")
        prune(builds)
        sync_locked(root, restore, builds)
        if restore:
            try:
                builds.rmdir()
            except OSError as exc:
                if exc.errno != errno.ENOTEMPTY:
                    raise
    finally:
        os.close(fd)


def sync_locked(root, restore, builds):
    current = root / "current"
    versions = root / "versions"
    if not current.is_symlink():
        return
    # The installer holds this lock through activation and rollback.
    with (root / "update.lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        active = current.resolve(strict=True)
        if active.parent != versions or not re.fullmatch(r"[0-9a-f]{12}-[\w-]+", active.name):
            raise RuntimeError("Expected a launcher-managed version")
        marker = active / MARKER
        wanted = not restore and enabled(root)
        if not wanted and not marker.is_file():
            return
        stock = active
        if marker.is_file():
            name = marker.read_text()
            stock = versions / name
            if (not re.fullmatch(r"[0-9a-f]{12}-[\w-]+", name)
                    or name[:13] != active.name[:13] or stock == active or stock.is_symlink()):
                raise RuntimeError("Invalid stock version reference")
            if not (stock / "pengvin").is_file():
                print("PengVIn removed the stock build. Keeping the current renderer "
                      "until the next launcher update.")
                return
        # Outside the launcher's prunable versions and staging trees. A
        # stable parent also keeps the root path watcher from retriggering.
        with tempfile.TemporaryDirectory(dir=builds) as tmp:
            work = Path(tmp)
            if not wanted:
                return switch(current, active, stock, work)
            source = stock / "source"
            head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source).decode().strip()
            if not stock.name.startswith(head[:12] + "-") or not (source / ".git").is_dir():
                raise RuntimeError("Source does not match the installed revision")
            mod = root / "mods" / MOD
            files = patch_files(mod)
            patches = needed_patches(source, files)
            # Only applied patches affect the cache key. Return to stock if
            # the base is upstream and the last optional patch went away.
            dest = stock
            if patches:
                digest = hashlib.sha256(b"\0".join(patches)).hexdigest()[:12]
                dest = versions / f"{stock.name}-ifruit-{digest}"
            if active == dest:
                return
            if subprocess.check_output(["git", "--no-optional-locks", "status", "--porcelain"], cwd=source):
                raise RuntimeError("Refusing to build a modified source tree")
            if not dest.exists():
                # Snapshot while protected from launcher pruning. Build privately
                # and let the launcher update or roll back during compilation.
                identity = source.stat()
                run("cp", "-a", "--reflink=auto", stock, work / "version")
                fcntl.flock(lock, fcntl.LOCK_UN)
                version = build(root, stock, work, patches)
                fcntl.flock(lock, fcntl.LOCK_EX)
                if (current.resolve() != active or not source.is_dir()
                        or not os.path.samestat(identity, source.stat())):
                    raise RuntimeError("Launcher changed versions. Skipping activation.")
                if (subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source).decode().strip() != head
                        or subprocess.check_output(["git", "--no-optional-locks", "status", "--porcelain"], cwd=source)):
                    raise RuntimeError("Stock source changed. Skipping activation.")
                if not enabled(root) or patch_files(mod) != files:
                    return
                if not dest.exists():
                    version.rename(dest)
            if dest.is_symlink() or (dest != stock and (dest / MARKER).read_text() != stock.name):
                raise RuntimeError("Unrecognized cached build")
            run(dest / "pengvin", "--version")
            if enabled(root) and patch_files(mod) == files:
                switch(current, active, dest, work)


def configure(root, install):
    units = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "systemd/user"
    service = units / (UNIT + ".service")
    watcher = units / (UNIT + ".path")
    script = root / "mods" / MOD / "renderer.py"
    ctl = ["systemctl", "--user"]
    if not install:
        installed = [unit.name for unit in (watcher, service) if unit.is_file()]
        if installed:
            run(*ctl, "disable", "--now", *installed)
        watcher.unlink(missing_ok=True)
        service.unlink(missing_ok=True)
        run(*ctl, "daemon-reload")
        sync(root, restore=True)
        return
    if not script.is_file() or not (root / "current").is_symlink():
        raise RuntimeError("Install the mod under PengVIn/mods/ifruit-companion first")
    if not re.fullmatch(r"[\w./+ @-]+", str(root)):
        raise RuntimeError("Unsupported systemd path characters")
    units.mkdir(parents=True, exist_ok=True)
    service.write_text(f"""[Unit]
Description=Apply the iFruit phone renderer to the installed PengVIn revision
ConditionPathExists={script}

[Service]
Type=oneshot
Environment="XDG_DATA_HOME={root.parent}"
Environment=PATH=%h/.cargo/bin:%h/.local/bin:/usr/local/bin:/usr/bin:/bin
ExecStart=/usr/bin/python3 "{script}" sync
TimeoutStartSec=infinity
Nice=10

[Install]
WantedBy=default.target
""")
    # Watch the parent to catch atomic replacement of the current symlink.
    watcher.write_text(f"""[Unit]
Description=Watch for PengVIn updates and iFruit mod changes

[Path]
PathChanged={root}
PathChanged={root}/mods/.pengvin/state.toml
PathChanged={script.parent}

[Install]
WantedBy=default.target
""")
    run(*ctl, "daemon-reload")
    run(*ctl, "enable", watcher.name, service.name)
    run(*ctl, "restart", watcher.name)
    run(*ctl, "start", service.name)


def terminate(signum, _frame):
    # Unwind Popen and TemporaryDirectory even on systemd stop. A repeated
    # TERM must not interrupt that cleanup.
    signal.signal(signum, signal.SIG_IGN)
    raise SystemExit(128 + signum)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminate)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["install", "uninstall", "sync", "apply", "status"])
    action = parser.parse_args().action
    data = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    root = (data / "PengVIn").resolve()
    if action == "status":
        try:
            status(root)
        except (OSError, RuntimeError, tomllib.TOMLDecodeError) as exc:
            parser.error(str(exc))
    elif action == "apply":
        source = Path.cwd()
        if not (source / "apps/pengvin/Cargo.toml").is_file():
            parser.error("Run apply from the root of a separate PengVIn source checkout")
        patches = needed_patches(source, patch_files(Path(__file__).resolve().parent))
        if patches:
            run("git", "apply", input=b"\n".join(patches), cwd=source)
    elif action == "sync":
        sync(root)
    else:
        configure(root, action == "install")
