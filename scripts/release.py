#!/usr/bin/env python3
"""Prepare, verify and publish one complete iFruit Companion release."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = (ROOT / "VERSION").read_text().strip()
TAG = "v" + VERSION
OUT = ROOT / "dist" / TAG
MOD = Path("pengvin/ifruit-companion")
NATIVE = MOD / "native"
APK = "iFruitCompanion.apk"
LINUX = "ifruit-companion-pengvin-linux-x86_64.tar.gz"
VISE = "ifruit-companion-vodka-vise.zip"
KIT = "ifruit-companion-vodka-standalone.zip"
ASSETS = (
    APK,
    LINUX,
    VISE,
    KIT,
    "ifruit-relay-linux-x86_64",
    "ifruit-relay-windows-x86_64.exe",
    "LICENSE.go-qrcode",
    "ifruit-relay.py",
    "ifruit-companion-relay.zip",
)
REPO = "iggut/gta6-ifruit-companion"
MANIFEST = Path("android/AndroidManifest.xml")
CERT = "69a1472f376500cfb5fb07f348113f6ad399c661c0b0286f3130bc28bd28c9d9"
SEMVER = r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)"


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def run(*cmd, **kwargs):
    subprocess.run(cmd, check=True, **kwargs)


def output(*cmd):
    return subprocess.check_output(cmd, text=True).strip()


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def load(file):
    return json.loads(Path(file).read_text())


def dump(file, value):
    Path(file).write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def versions(write=False):
    require(re.fullmatch(SEMVER, VERSION), "VERSION must be major.minor.patch")
    changed = {}

    def replace(file, pattern, value=VERSION):
        path = Path(file)
        source = changed.get(path, path.read_text())
        text, count = re.subn(
            pattern, lambda m: m[1] + value, source, flags=re.MULTILINE
        )
        require(count == 1, f"Expected one version field in {file}: {pattern}")
        if text != source:
            changed[path] = text

    xml = MANIFEST.read_text()
    previous = re.search(r'android:versionName="([^"]+)"', xml)[1]
    code = int(re.search(r'android:versionCode="(\d+)"', xml)[1])
    if previous != VERSION:
        require(
            tuple(map(int, VERSION.split("."))) > tuple(map(int, previous.split("."))),
            "Refusing Android version downgrade",
        )
        code += 1
    replace(MANIFEST, r'(android:versionName=")[^"]+', VERSION)
    replace(MANIFEST, r'(android:versionCode=")\d+', str(code))
    for base, name in [
        (MOD, "pengvin-ifruit-companion"),
        (Path("vodka/asi"), "ifruit-asi"),
    ]:
        for file in ["Cargo.lock", "Cargo.toml"]:
            replace(base / file, rf'(^name = "{name}"\nversion = ")[^"]+')
    replace(MOD / "mod.toml", r'(^version = ")[^"]+')
    replace(MOD / "src/server.rs", r'(None => ")\d+\.\d+\.\d+(?=",)')
    replace(NATIVE / "main.go", r'(^const companionVersion = ")[^"]+')
    replace(NATIVE / "assets/setup.html", r"(Download Android APK · )[^<]+")
    replace("relay/ifruit-relay.py", r'(action="version", version=")[^"]+')
    for file in ["catalog.json", "portwatch.json"]:
        replace(file, r'("version": ")[^"]+')
    replace("catalog.json", r'("tag": "v)[^"]+')
    # Only current install instructions are generated. Keep historical notes intact.
    for file, prefixes in [
        ("android/README.md", ["Android App (v"]),
        (
            MOD / "README.md",
            ["iFruitCompanion.apk" + chr(96) + " v", "Pair with Android v"],
        ),
        ("vodka/asi/INSTALL.md", ["# iFruit Companion ", "included signed Android "]),
    ]:
        for prefix in prefixes:
            replace(file, "(" + re.escape(prefix) + ")" + SEMVER)
    replace("vodka/asi/INSTALL.md", r"(iFruit )" + SEMVER + r"(?= ready)")
    if changed and not write:
        raise SystemExit("Version drift: " + ", ".join(map(str, changed)))
    for path, text in changed.items():
        path.write_text(text)
    return code


def validate_apk(apk):
    tools = (
        Path(os.environ.get("ANDROID_HOME", Path.home() / "Android/sdk"))
        / "build-tools"
        / os.getenv("ANDROID_BUILD_TOOLS", "35.0.0")
    )
    require(
        "certificate SHA-256 digest: " + CERT
        in output(tools / "apksigner", "verify", "--print-certs", apk),
        "Wrong APK signer",
    )
    expected = f"package: name='com.gta6.ifruit' versionCode='{versions()}' versionName='{VERSION}'"
    require(
        output(tools / "aapt2", "dump", "badging", apk).startswith(expected),
        "Wrong Android identity or version",
    )
    run(tools / "zipalign", "-c", "4", apk)


def sync():
    key = Path(os.environ.get("KEYSTORE", "android/debug.keystore")).resolve()
    require(key.is_file(), "Set KEYSTORE to the existing release keystore")
    versions(write=True)
    run("./scripts/sync-relay.sh")
    run("./android/build.sh", env=dict(os.environ, KEYSTORE=str(key)))
    apk = Path("android") / APK
    validate_apk(apk)
    shutil.copyfile(apk, NATIVE / "assets" / APK)
    (NATIVE / "assets/apk.sha256").write_text(f"{digest(apk)}  {APK}\n")


def metadata():
    return {
        "repo": REPO,
        "tag": TAG,
        "asset": LINUX,
        "sha256": digest(OUT / LINUX),
        "size": (OUT / LINUX).stat().st_size,
    }


def verify_build_paths(payload, name):
    prefixes = [b"/.cargo/registry/", b"/home/", os.fsencode(Path.home()) + b"/",
                os.fsencode(ROOT) + b"/"]
    require(not any(path in payload for path in prefixes), f"Local build paths in {name}")


def verify_phonekit(names, read):
    for entry in ("adapter.py", "controls.luau", "touch.js", "README.md"):
        name = "phonekit/" + entry
        path = ROOT / ("docs/phone-kit.md" if entry == "README.md" else name)
        require(names.count(name) == 1 and read(name) == path.read_bytes(),
                f"Missing, duplicate or stale {name}")


def verify_pengvin_gallery(payload):
    """The launcher shows six sorted gallery images and up to 16 in the README."""
    folder = MOD / "images"
    gallery = sorted(folder.glob("*.jpg"))
    tour = sorted((folder / "tour").glob("*.jpg"))
    require(len(gallery) == 6, "Expected six PengVIn gallery thumbnails")
    links = re.findall(r'<img src="(images/tour/[^"]+)"', (MOD / "README.md").read_text())
    require(0 < len(links) <= 16 and sorted(links) == [p.relative_to(MOD).as_posix() for p in tour],
            "Incorrect PengVIn README screenshot links")
    expected = {p.relative_to(MOD).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                for p in gallery + tour}
    require({n: h for n, h in payload.items() if n.startswith("images/")} == expected,
            "Incorrect PengVIn screenshot payload")


def verify_pengvin():
    with tarfile.open(OUT / LINUX) as tar:
        payload = {}
        for member in tar:
            relative = Path(member.name)
            require(relative.parts and relative.parts[0] == MOD.name and ".." not in relative.parts,
                    "Unexpected PengVIn archive path")
            if member.isdir():
                continue
            name = relative.relative_to(MOD.name).as_posix()
            require(member.isfile() and name not in payload, f"Unexpected archive member {name}")
            payload[name] = hashlib.sha256(tar.extractfile(member).read()).hexdigest()
        verify_phonekit(list(payload), lambda name: tar.extractfile("ifruit-companion/" + name).read())
        verify_pengvin_gallery(payload)
        payload.pop("files.sha256", None)
        inventory = "".join(f"{payload[n]}  {n}\n" for n in sorted(payload))
        require(tar.extractfile("ifruit-companion/files.sha256").read() == inventory.encode(),
                "Incorrect PengVIn installer file list")
        for name in [
            "install.py",
            "mod.toml",
            "README.md",
            "LICENSE",
            "LICENSE.OpenH264",
            "renderer.py",
            "pengvin-0.3.1-phone.patch",
            "pengvin-post-paint.patch",
            "pengvin-phone-view.patch",
            "pengvin-camera-readback.patch",
            "sdk/README.md",
            "sdk/ifruit_phone.rs",
            "sdk/REGISTERED.md",
            "sdk/ifruit_app.rs",
            "sdk/build_pandamart.py",
            "sdk/pandamart-common.patch",
            "sdk/pandamart-7.0.1.patch",
            "sdk/pandamart-8.0.0.patch",
            "sdk/LICENSE-PandaMart-MIT.txt",
            "sdk/build_phone_maps.py",
            "sdk/phone_maps.rs",
            "sdk/phone-maps-0.3.2.patch",
            "sdk/build_garage_lens.py",
            "sdk/garage-lens-0.6.0.patch",
            "sdk/LICENSE-Garage-Lens-MIT.txt",
            "sdk/build_sunshine.py",
            "sdk/real-garages-vi-0.17.2.patch",
            "sdk/real-garages-vi-0.20.0.patch",
            "sdk/real-garages-vi-0.23.1.patch",
            "sdk/LICENSE-Real-Garages-VI-MIT.txt",
            "sdk/build_vicenet.py",
            "sdk/vicenet-2.2.3.patch",
            "sdk/vicenet-2.2.40.patch",
            "sdk/LICENSE-ViceNet-MIT.txt",
            "relay/ifruit-relay.py",
        ]:
            require(
                tar.extractfile("ifruit-companion/" + name).read()
                == (MOD / name).read_bytes(),
                name,
            )
        library = tar.extractfile(
            "ifruit-companion/libpengvin_ifruit_companion.so"
        ).read()
    verify_build_paths(library, "PengVIn library")
    require(
        (OUT / "ifruit-relay-linux-x86_64").read_bytes() in library,
        "Wrong PengVIn helper",
    )
    with tempfile.TemporaryDirectory() as tmp:
        so = Path(tmp) / "mod.so"
        so.write_bytes(library)
        so.chmod(0o700)
        symbols = output("nm", "-D", "--defined-only", so).splitlines()
        require(
            sorted(line.split()[-1] for line in symbols)
            == ["ifruit_phone_v1", "pengvin_mod_entry"],
            "Unexpected ABI",
        )
        require("not found" not in output("ldd", so), "Unresolved dependency")
        glibc = re.findall(
            r"GLIBC_(\d+)\.(\d+)", output("readelf", "--version-info", so)
        )
        require(max((int(a), int(b)) for a, b in glibc) <= (2, 38), "Unsupported GLIBC")


def verify_standalone_inputs(kit):
    files = [Path("vodka/asi/src/gallery.rs"), Path("vodka/build.sh"), Path("vodka/README.md")]
    files.extend(Path(f"vodka/vodka-phone-{name}.patch") for name in ("companion", "input", "gallery"))
    for file in files:
        require(
            kit.namelist().count(str(file)) == 1 and kit.read(str(file)) == file.read_bytes(),
            f"Missing, duplicate or stale standalone input: {file}",
        )


def verify_standalone_relay(kit):
    """The source installer builds the relay directly from these archive entries."""
    paths = [NATIVE / name for name in ("go.mod", "go.sum", "LICENSE.go-qrcode")]
    paths.extend(NATIVE.glob("*.go"))
    paths.extend((NATIVE / "assets").glob("*"))
    expected = {path.as_posix(): path for path in paths if not path.name.startswith(".")}
    prefix = NATIVE.as_posix() + "/"
    actual = [entry.filename for entry in kit.infolist()
              if not entry.is_dir() and entry.filename.startswith(prefix)]
    require(sorted(actual) == sorted(expected), "Missing, extra or duplicate standalone relay files")
    for name, path in expected.items():
        require(path.is_file() and kit.read(name) == path.read_bytes(),
                f"Missing or stale standalone relay file: {name}")


def verify_relay_preemption(payload, name, *, embedded):
    """Reject a stale ASI or a workaround accidentally applied to standalone Go builds."""
    # The ASI build appends one option to the linker's NUL-terminated
    # runtime.godebugDefault string. The toolchain can supply zero defaults.
    found = re.search(rb"[\0,]asyncpreemptoff=1[\0,]", payload) is not None
    require(found == embedded, f"Unexpected Go asyncpreemptoff setting in {name}")


def verify_embedded_assets(payload, name):
    """Catch outdated relay UI even when version and signed APK are unchanged."""
    for filename in ("desktop.html", "setup.html", "web.html", "icon.svg", "apk.sha256"):
        data = (NATIVE / "assets" / filename).read_bytes()
        require(data and data in payload, f"Missing or stale {filename} in {name}")


def verify_aviary(mod):
    # Local submission metadata contains just the new version. Registry history
    # stays in the upstream entry. Optional script changes require user opt-in.
    plugin = "plugins/ifruit-companion.asi"
    entries = mod.get("versions")
    require(
        mod.get("id") == "ifruit-companion"
        and mod.get("claims", {}).get("files") == ["{exe}/" + plugin]
        and isinstance(entries, list) and len(entries) == 1,
        "Wrong aVIary mod, claims or version count",
    )
    entry = entries[0]
    require(
        entry.get("version") == VERSION
        and entry.get("install") == [{"from": plugin, "to": "{exe}/plugins/"}]
        and entry.get("asset") == {
            "url": f"https://github.com/{REPO}/releases/download/{TAG}/{VISE}",
            "sha256": digest(OUT / VISE),
            "size": (OUT / VISE).stat().st_size,
        },
        "Stale aVIary metadata or unexpected install path",
    )


def verify():
    versions()
    for name in ASSETS:
        require(
            (OUT / name).is_file() and (OUT / name).stat().st_size, f"Missing {name}"
        )
    sums = (OUT / "SHA256SUMS.txt").read_text().splitlines()
    expected = [f"{digest(OUT / name)}  {name}" for name in ASSETS]
    require(sorted(sums) == sorted(expected), "Incomplete or stale checksum manifest")
    validate_apk(OUT / APK)
    signed = (OUT / APK).read_bytes()
    require(
        (NATIVE / "assets" / APK).read_bytes() == signed, "APK differs from pinned copy"
    )
    require(
        load("catalog.json")["mods"][0]["prebuilt"] == metadata(),
        "Stale PengVIn catalog",
    )
    require(load("portwatch.json")["releaseAsset"] == VISE, "Wrong PortWatch asset")
    for name in ("ifruit-relay-linux-x86_64", "ifruit-relay.py"):
        require(output(OUT / name, "--version") == VERSION, f"Wrong version in {name}")
    for name in ("ifruit-relay-linux-x86_64", "ifruit-relay-windows-x86_64.exe"):
        payload = (OUT / name).read_bytes()
        require(signed in payload, f"Wrong APK in {name}")
        verify_embedded_assets(payload, name)
        verify_relay_preemption(payload, name, embedded=False)
    verify_pengvin()
    with zipfile.ZipFile(OUT / VISE) as z:
        verify_phonekit(z.namelist(), z.read)
        plugin = z.read("plugins/ifruit-companion.asi")
        verify_build_paths(plugin, "VISE plugin")
        verify_embedded_assets(plugin, "VISE plugin")
        verify_relay_preemption(plugin, "VISE plugin", embedded=True)
        require(
            signed in plugin and f"iFruit {VERSION} ready".encode() in plugin,
            "Stale ASI",
        )
        require(
            z.read("install.py") == Path("vodka/asi/install.py").read_bytes().replace(
                b"@ASI_SHA256@", hashlib.sha256(plugin).hexdigest().encode()
            ).replace(b"@APK_SHA256@", hashlib.sha256(signed).hexdigest().encode()),
            "Stale VISE installer",
        )
        require(
            z.read("phone_controls.txt") == (MOD / "src/vise/phone_controls.luau").read_bytes(),
            "Stale PhoneComms adapter",
        )
        require(
            z.namelist().count("folder_controls.txt") == 1
            and z.read("folder_controls.txt") == Path("vodka/asi/folder_controls.luau").read_bytes(),
            "Stale VISE Apps adapter",
        )
        require(
            z.namelist().count("palmshift_controls.txt") == 1
            and z.read("palmshift_controls.txt") == Path("vodka/asi/palmshift_controls.luau").read_bytes(),
            "Stale Palmshift adapter",
        )
        require(
            z.namelist().count("trap_controls.txt") == 1
            and z.read("trap_controls.txt") == Path("vodka/asi/trap_controls.luau").read_bytes(),
            "Stale TRAP adapter",
        )
        require(
            z.namelist().count("wallpaper_controls.txt") == 1
            and z.read("wallpaper_controls.txt") == Path("vodka/asi/wallpaper_controls.luau").read_bytes(),
            "Stale Phone Wallpaper adapter",
        )
        require(
            z.namelist().count("gallery_exporter.py") == 1
            and z.read("gallery_exporter.py") == Path("vodka/asi/gallery_exporter.py").read_bytes(),
            "Missing, duplicate or stale Gallery Exporter helper",
        )
        require(
            z.read("INSTALL.md") == Path("vodka/asi/INSTALL.md").read_bytes(),
            "Stale VISE docs",
        )
    with zipfile.ZipFile(OUT / KIT) as z:
        verify_standalone_relay(z)
        require(z.read(str(NATIVE / "assets" / APK)) == signed, "Stale legacy APK")
        for path in sorted(Path("vodka/standalone").glob("*.rs")):
            require(
                str(path) in z.namelist() and z.read(str(path)) == path.read_bytes(),
                f"Missing or stale Vodka source: {path.name}",
            )
        for name in ("server.rs", "notice.rs", "vise/standby.rs", "camera_motion.rs", "handset.rs", "handset_observer.rs", "gps.rs"):
            path = MOD / "src" / name
            require(
                str(path) in z.namelist() and z.read(str(path)) == path.read_bytes(),
                f"Missing or stale standalone source: {name}",
            )
        verify_standalone_inputs(z)
    with zipfile.ZipFile(OUT / "ifruit-companion-relay.zip") as z:
        require(
            z.read("relay/ifruit-relay.py") == (OUT / "ifruit-relay.py").read_bytes(),
            "Stale relay",
        )
    verify_aviary(load(OUT / "aVIary/mods/ifruit-companion.json"))
    print(f"Verified {TAG} and {len(ASSETS)} artifacts")


def build():
    os.environ["RUSTUP_TOOLCHAIN"] = "1.100.1"
    sync()
    run("python3", "scripts/test_release.py")
    run(
        "./scripts/check.sh",
        "--emulator",
        env=dict(os.environ, IFRUIT_TEST_BUNDLED_APK="1"),
    )
    run("cargo", "test", "--release", "--locked", cwd=MOD)
    run(
        "cargo",
        "+1.98.1",
        "clippy",
        "--manifest-path",
        "vodka/asi/Cargo.toml",
        "--target",
        "x86_64-pc-windows-gnu",
        "--release",
        "--locked",
        "--",
        "-D",
        "warnings",
    )
    run("./scripts/package.sh")
    catalog = load("catalog.json")
    catalog["mods"][0]["prebuilt"] = metadata()
    dump("catalog.json", catalog)
    verify()
    dump(OUT / "build.json", fingerprint())


def fingerprint():
    paths = sorted(
        output("git", "ls-files", "-co", "--exclude-standard", "-z")
        .strip("\0")
        .split("\0")
    )
    return {
        "source": {p: digest(Path(p)) for p in paths if Path(p).is_file()},
        "checksums": digest(OUT / "SHA256SUMS.txt"),
    }


def listings(release):
    require(
        release.get("tag_name") == TAG
        and release.get("draft") is False
        and release.get("prerelease") is False,
        f"Expected a published stable release for {TAG}",
    )
    versions()
    mod = load("catalog.json")["mods"][0]
    del mod["path"], mod["workspace"]
    commit = output("git", "rev-parse", f"{TAG}^{{commit}}")
    mod.update(
        source=f"https://github.com/{REPO}/tree/{commit}/{MOD}",
        # Preserve the original PengVIn listing date across updates.
        added="2026-12-23T01:14:53Z",
        updated=release["published_at"],
    )
    dump(OUT / "pengvin-linked.json", mod)
    viper = OUT / "VIper"
    viper.mkdir(exist_ok=True)
    shutil.copyfile(OUT / VISE, viper / "ifruit-companion.zip")
    shutil.copyfile("portwatch.json", viper / "portwatch.json")


def remote_check():
    release = json.loads(output("gh", "api", f"repos/{REPO}/releases/latest"))
    require(release["tag_name"] == TAG, "GitHub latest is not the unified release")
    files = {a["name"]: a for a in release["assets"]}
    for name in (*ASSETS, "SHA256SUMS.txt"):
        require(
            name in files and files[name]["size"] == (OUT / name).stat().st_size, name
        )
        with urllib.request.urlopen(
            f"https://github.com/{REPO}/releases/latest/download/{name}", timeout=60
        ) as response:
            require(
                response.read() == (OUT / name).read_bytes(),
                f"Public download differs: {name}",
            )
    listings(release)
    print(f"Verified public latest downloads for {TAG}")


def publish(notes):
    verify()
    require(
        not output("git", "status", "--porcelain"),
        "Commit the reviewed release files first",
    )
    require(
        load(OUT / "build.json") == fingerprint(),
        "Files changed after testing. Rebuild first.",
    )
    require(
        output("git", "remote", "get-url", "--push", "origin").removesuffix(".git")
        in {f"https://github.com/{REPO}", f"git@github.com:{REPO}"},
        "Unexpected push remote",
    )
    require(output("git", "branch", "--show-current") == "main", "Publish from main")
    require(
        output(
            "gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"
        )
        == REPO,
        "Unexpected repository",
    )
    latest = output("gh", "api", f"repos/{REPO}/releases/latest", "--jq", ".tag_name")
    require(
        tuple(map(int, latest.removeprefix("v").split(".")))
        < tuple(map(int, VERSION.split("."))),
        "Expected a new release newer than GitHub latest",
    )
    previous_xml = output("git", "show", f"{latest}:{MANIFEST}")
    require(
        versions() > int(re.search(r'android:versionCode="(\d+)"', previous_xml)[1]),
        "Android versionCode must increase",
    )
    require(notes.is_file() and notes.read_text().strip(), "Supply release notes")
    run("git", "tag", "-a", TAG, "-m", f"iFruit Companion {TAG}")
    run("git", "push", "--atomic", "origin", "HEAD:refs/heads/main", "refs/tags/" + TAG)
    run(
        "gh",
        "release",
        "create",
        TAG,
        "--verify-tag",
        "--draft",
        "--title",
        f"iFruit Companion {TAG} for PengVIn, Vodka and Android",
        "--notes-file",
        notes,
        *(OUT / n for n in (*ASSETS, "SHA256SUMS.txt")),
    )
    uploaded = json.loads(output("gh", "release", "view", TAG, "--json", "assets"))[
        "assets"
    ]
    require(
        {a["name"]: a["digest"] for a in uploaded}
        == {n: "sha256:" + digest(OUT / n) for n in (*ASSETS, "SHA256SUMS.txt")},
        "Draft upload mismatch",
    )
    run("gh", "release", "edit", TAG, "--draft=false", "--latest")
    remote_check()


if __name__ == "__main__":
    os.chdir(ROOT)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "command", choices=["sync", "build", "verify", "publish", "remote-check"]
    )
    parser.add_argument("--notes", type=Path)
    args = parser.parse_args()
    if args.command == "publish":
        require(args.notes, "Pass --notes FILE")
        publish(args.notes)
    else:
        {"sync": sync, "build": build, "verify": verify, "remote-check": remote_check}[
            args.command
        ]()
