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
OPTIONAL_PATCHES = {
    POST_PAINT: "Keeping the original phone capture path.",
    PHONE_VIEW: "Keeping PengVIn's normal first-person camera behavior.",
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


def needed_patches(source, files):
    def applies(data, *flags):
        return subprocess.run(["git", "apply", "--check", *flags], input=data,
                              cwd=source, stderr=subprocess.DEVNULL).returncode == 0

    if PATCH not in files:
        raise FileNotFoundError(f"Missing renderer patch {PATCH}")
    patches = []
    for name, data in files.items():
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
    parser.add_argument("action", choices=["install", "uninstall", "sync"])
    action = parser.parse_args().action
    data = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    root = (data / "PengVIn").resolve()
    if action == "sync":
        sync(root)
    else:
        configure(root, action == "install")
