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


def verify_pengvin():
    with tarfile.open(OUT / LINUX) as tar:
        for name in [
            "mod.toml",
            "README.md",
            "LICENSE",
            "renderer.py",
            "pengvin-0.3.1-phone.patch",
            "pengvin-post-paint.patch",
            "pengvin-phone-view.patch",
            "sdk/README.md",
            "sdk/ifruit_phone.rs",
            "sdk/REGISTERED.md",
            "sdk/ifruit_app.rs",
            "sdk/build_pandamart.py",
            "sdk/pandamart-7.0.1.patch",
            "sdk/LICENSE-PandaMart-MIT.txt",
            "sdk/build_sunshine.py",
            "sdk/real-garages-vi-0.17.2.patch",
            "sdk/LICENSE-Real-Garages-VI-MIT.txt",
            "sdk/build_vicenet.py",
            "sdk/vicenet-2.2.3.patch",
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
    require(
        b"/.cargo/registry/" not in library and os.fsencode(Path.home()) + b"/" not in library,
        "Local build paths in PengVIn library",
    )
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
        require(signed in (OUT / name).read_bytes(), f"Wrong APK in {name}")
    verify_pengvin()
    with zipfile.ZipFile(OUT / VISE) as z:
        plugin = z.read("plugins/ifruit-companion.asi")
        require(
            signed in plugin and f"iFruit {VERSION} ready".encode() in plugin,
            "Stale ASI",
        )
        require(
            z.read("INSTALL.md") == Path("vodka/asi/INSTALL.md").read_bytes(),
            "Stale VISE docs",
        )
    with zipfile.ZipFile(OUT / KIT) as z:
        require(z.read(str(NATIVE / "assets" / APK)) == signed, "Stale legacy APK")
        require(
            z.read(str(MOD / "src/server.rs")) == (MOD / "src/server.rs").read_bytes(),
            "Stale kit",
        )
    with zipfile.ZipFile(OUT / "ifruit-companion-relay.zip") as z:
        require(
            z.read("relay/ifruit-relay.py") == (OUT / "ifruit-relay.py").read_bytes(),
            "Stale relay",
        )
    entry = load(OUT / "aVIary/mods/ifruit-companion.json")["versions"][-1]
    require(
        entry["version"] == VERSION
        and entry["asset"]
        == {
            "url": f"https://github.com/{REPO}/releases/download/{TAG}/{VISE}",
            "sha256": digest(OUT / VISE),
            "size": (OUT / VISE).stat().st_size,
        },
        "Stale aVIary metadata",
    )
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
    mod = load("catalog.json")["mods"][0]
    del mod["path"], mod["workspace"]
    commit = output("git", "rev-parse", f"{TAG}^{{commit}}")
    mod.update(
        source=f"https://github.com/{REPO}/tree/{commit}/{MOD}",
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
