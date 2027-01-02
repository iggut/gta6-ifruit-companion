#!/usr/bin/env python3
"""Package the Windows plugin and prepare local submission metadata."""

import hashlib
import os
import json
import subprocess
import tomllib
import zipfile
from datetime import UTC, datetime
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parents[1]
build = here / "target"
manifest = json.loads((root / "portwatch.json").read_text())
version = tomllib.loads((here / "Cargo.toml").read_text())["package"]["version"]
if version != manifest["version"] or manifest["files"] != [
    "plugins/ifruit-companion.asi"
]:
    raise SystemExit("Mismatched plugin version or installation path in portwatch.json")
out = Path(os.environ.get("IFRUIT_OUTPUT", root / "dist" / ("v" + version)))
out.mkdir(parents=True, exist_ok=True)
archive = out / manifest["releaseAsset"]
asi = (build / "ifruit-companion.asi").read_bytes()
pe = subprocess.check_output(
    ["x86_64-w64-mingw32-objdump", "-p", build / "ifruit-companion.asi"], text=True
)
if not all(
    symbol in pe
    for symbol in (
        "pei-x86-64",
        "vise_plugin_init",
        "vise_plugin_shutdown",
        "GetFileVersionInfoW",
        "VerQueryValueW",
    )
):
    raise SystemExit("Missing x64 VISE plugin or version.dll proxy exports")
if any(dll in pe.lower() for dll in ("libstdc++", "libwinpthread", "libgcc_s")):
    raise SystemExit("ASI depends on the build machine's MinGW runtime")
if "dll name: version.dll" in pe.lower():
    raise SystemExit("ASI must not statically import version.dll")
apk = (root / "pengvin/ifruit-companion/native/assets/iFruitCompanion.apk").read_bytes()
if apk not in asi:
    raise SystemExit("Plugin does not contain the pinned Android app")
files = {
    manifest["files"][0]: asi,
    "install.py": (here / "install.py").read_bytes().replace(
        b"@ASI_SHA256@", hashlib.sha256(asi).hexdigest().encode()
    ).replace(b"@APK_SHA256@", hashlib.sha256(apk).hexdigest().encode()),
    "palmshift_controls.txt": (here / "palmshift_controls.luau").read_bytes(),
    "folder_controls.txt": (here / "folder_controls.luau").read_bytes(),
    "trap_controls.txt": (here / "trap_controls.luau").read_bytes(),
    "wallpaper_controls.txt": (here / "wallpaper_controls.luau").read_bytes(),
    "phone_controls.txt": (root / "pengvin/ifruit-companion/src/vise/phone_controls.luau").read_bytes(),
    "INSTALL.md": (here / "INSTALL.md").read_bytes(),
    **{f"phonekit/{name}": (root / "phonekit" / name).read_bytes()
       for name in ("adapter.py", "controls.luau", "touch.js")},
    "phonekit/README.md": (root / "docs/phone-kit.md").read_bytes(),
    "gallery_exporter.py": (here / "gallery_exporter.py").read_bytes(),
    "LICENSE": (root / "LICENSE").read_bytes(),
}
notices = [
    root / "pengvin/ifruit-companion/LICENSE.OpenH264",
    root / "pengvin/ifruit-companion/native/LICENSE.go-qrcode",
    Path(subprocess.check_output(["go", "env", "GOROOT"], text=True).strip())
    / "LICENSE",
]
for pattern in ["minhook-*/LICENSE.txt", "VISE-*/LICENSE", "SDL-*/LICENSE.txt"]:
    (license_file,) = build.glob(pattern)
    notices.append(license_file)
cargo = json.loads(
    subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--locked",
            "--offline",
            "--format-version=1",
            "--filter-platform",
            "x86_64-pc-windows-gnu",
        ],
        cwd=here,
    )
)
for pkg in cargo["packages"]:
    if pkg["source"]:
        base = Path(pkg["manifest_path"]).parent
        notices.extend(sorted(file for file in base.glob("LICENSE*") if file.is_file()))
files["NOTICES.txt"] = b"\n\n".join(
    (p.parent.name + "/" + p.name + "\n").encode() + p.read_bytes() for p in notices
)
with zipfile.ZipFile(archive, "w") as z:
    for name, data in files.items():
        z.writestr(
            zipfile.ZipInfo(name),
            data,
            compress_type=zipfile.ZIP_DEFLATED,
            compresslevel=9,
        )
if archive.stat().st_size >= 20_000_000:
    raise SystemExit("Distribution archive exceeds size limit")
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
if not os.environ.get("IFRUIT_OUTPUT"):
    (out / "SHA256SUMS-vodka.txt").write_text(f"{digest}  {archive.name}\n")
entry = {
    "schema": 1,
    "id": "ifruit-companion",
    "name": manifest["name"],
    "author": manifest["author"],
    "homepage": manifest["repository"],
    "license": "GPL-3.0-or-later",
    "kind": "mod",
    "category": ["tools", "camera"],
    "summary": {
        "en": "Use the live iFruit from Android or a browser while playing in third person."
    },
    "description": {"en": manifest["description"]},
    "how_to_use": {
        "en": "Use stock Vodka with SDL3 and VISE, or try experimental Suspect Native 3.3.1 on Proton with VISE 1.2.6 and SDL3. See the Suspect setup in the project's installation guide. Disable Phone2D, other phone companions and competing camera plugins. Compatible VISE apps can stay enabled. Start the game and open http://127.0.0.1:18767/ on the PC. Install or update the Android app, then choose Pair Android securely and scan the new code on a trusted LAN. Return focus to the game. Restart after changing plugins."
    },
    "images": [],
    "claims": {"files": ["{exe}/plugins/ifruit-companion.asi"], "hotkeys": []},
    "requires": [{"id": "vise", "min": "0.9.8"}],
    "conflicts": ["phone2d"],
    "versions": [
        {
            "version": version,
            "released": datetime.now(UTC).date().isoformat(),
            "asset": {
                "url": f"{manifest['repository']}/releases/download/v{version}/{archive.name}",
                "sha256": digest,
                "size": archive.stat().st_size,
            },
            "builds": {"vodka": "untested", "suspect-native": "works"},
            "install": [{"from": manifest["files"][0], "to": "{exe}/plugins/"}],
            "keep_on_update": [],
            "changelog": {
                "en": "Driving directions, Camera Pro and VISE Apps support. Suspect Native has experimental support for the companion phone on Proton. Install the bundled Android update. The manager installs only the plugin. The optional Apps, Palmshift and TRAP touch helpers require the separate checked installer."
            },
        }
    ],
}
metadata = out / "aVIary/mods"
metadata.mkdir(parents=True, exist_ok=True)
(metadata / "ifruit-companion.json").write_text(json.dumps(entry, indent=2) + "\n")
print(archive, archive.stat().st_size, digest)
