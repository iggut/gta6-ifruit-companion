"""Exercise release gates in an isolated copy of the versioned inputs."""

import contextlib
import hashlib
import os
import shutil
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import handset_preview
import release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for path in [
            "android/README.md",
            release.MANIFEST,
            "catalog.json",
            "portwatch.json",
            "relay/ifruit-relay.py",
            "vodka/asi/INSTALL.md",
            release.MOD / "mod.toml",
            release.MOD / "src/server.rs",
            release.MOD / "README.md",
            release.NATIVE / "main.go",
            release.NATIVE / "assets/setup.html",
            *(
                base / f
                for base in [release.MOD, Path("vodka/asi")]
                for f in ["Cargo.lock", "Cargo.toml"]
            ),
        ]:
            dest = self.root / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(release.ROOT / path, dest)
        self.enterContext(contextlib.chdir(self.root))
        self.enterContext(patch.object(release, "OUT", self.root))

    def test_adapter_installs_as_a_complete_optional_tool_in_both_archives(self):
        files = {f"phonekit/{name}": (release.ROOT / "phonekit" / name).read_bytes()
                 for name in ("adapter.py", "controls.luau", "touch.js")}
        files["phonekit/README.md"] = (release.ROOT / "docs/phone-kit.md").read_bytes()
        release.verify_phonekit(list(files), files.__getitem__)
        with self.assertRaisesRegex(SystemExit, "phonekit/controls.luau"):
            release.verify_phonekit([*files,"phonekit/controls.luau"], files.__getitem__)
        files["phonekit/touch.js"] = b"outdated"
        with self.assertRaisesRegex(SystemExit, "phonekit/touch.js"):
            release.verify_phonekit(list(files), files.__getitem__)
        del files["phonekit/adapter.py"]
        with self.assertRaisesRegex(SystemExit, "phonekit/adapter.py"):
            release.verify_phonekit(list(files), files.__getitem__)

    def test_pengvin_gallery_matches_archive_and_readme(self):
        with contextlib.chdir(release.ROOT):
            payload = {p.relative_to(release.MOD).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
                       for p in (release.MOD / "images").rglob("*.jpg")}
            release.verify_pengvin_gallery(payload)
            payload.pop(next(iter(payload)))
            with self.assertRaisesRegex(SystemExit, "screenshot payload"):
                release.verify_pengvin_gallery(payload)

    def test_version_bump_is_idempotent(self):
        code = release.versions()
        with patch.object(release, "VERSION", "1000.20.30"):
            self.assertEqual(release.versions(write=True), code + 1)
            self.assertEqual(release.versions(write=True), code + 1)
            self.assertEqual(release.versions(), code + 1)

    def test_version_drift(self):
        p = Path("portwatch.json")
        p.write_text(p.read_text().replace(release.VERSION, "0.0.0"))
        with self.assertRaisesRegex(SystemExit, "Version drift"):
            release.versions()

    def test_aviary_installs_only_the_plugin_from_one_stable_version(self):
        archive = self.root / release.VISE
        archive.write_bytes(b"plugin")
        path = "plugins/ifruit-companion.asi"
        version = {
            "version": release.VERSION,
            "asset": {
                "url": f"https://github.com/{release.REPO}/releases/download/{release.TAG}/{release.VISE}",
                "size": archive.stat().st_size,
                "sha256": release.digest(archive),
            },
            "install": [{"from": path, "to": "{exe}/plugins/"}],
        }
        mod = {
            "id": "ifruit-companion",
            "claims": {"files": ["{exe}/" + path]},
            "versions": [version],
        }
        release.verify_aviary(mod)
        for change in (
            {"id": "other-mod"}, {"claims": {"files": []}},
            {"versions": []}, {"versions": [version, version]},
            {"versions": [dict(version, version=release.VERSION + "-rc.1")]},
            {"versions": [dict(version, install=version["install"] + [
                {"from": "folder_controls.txt", "to": "{exe}/scripts/"}
            ])]},
            {"versions": [dict(version, asset=dict(version["asset"], size=1))]},
        ):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, "aVIary"):
                release.verify_aviary(mod | change)

    def test_stable_listing_preserves_catalog_date_and_pins_source(self):
        (self.root / release.VISE).write_bytes(b"plugin")
        info = dict(tag_name=release.TAG, draft=False, prerelease=False,
                    published_at="2026-12-30T12:00:00Z")
        with patch.object(release, "output", return_value="a" * 40):
            release.listings(info)
        mod = release.load("pengvin-linked.json")
        self.assertEqual(mod["added"], "2026-12-23T01:14:53Z")
        self.assertEqual(mod["updated"], info["published_at"])
        self.assertTrue(mod["source"].endswith("/" + "a" * 40 + "/" + str(release.MOD)))
        self.assertEqual(mod["prebuilt"]["tag"], info["tag_name"])
        self.assertNotIn("path", mod)
        self.assertNotIn("workspace", mod)

    def test_never_list_candidate_as_stable(self):
        info = dict(tag_name=release.TAG, draft=False, prerelease=False,
                    published_at="2026-12-30T12:00:00Z")
        for change in (dict(prerelease=True), dict(draft=True),
                       dict(tag_name=release.TAG + "-rc.1")):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, "stable"):
                release.listings({**info, **change})
        self.assertFalse(Path("pengvin-linked.json").exists())

    def test_plugin_build_paths(self):
        for path in (b"/home/test user/project", b"/tmp/.cargo/registry/src",
                     os.fsencode(release.ROOT), os.fsencode(Path.home())):
            with self.subTest(path=path), self.assertRaisesRegex(SystemExit, "Local build paths"):
                release.verify_build_paths(b"event " + path + b"/source.rs", "VISE plugin")
        release.verify_build_paths(b"/target/out/runtime.rs /cargo/registry/src", "VISE plugin")

    def test_only_the_vise_plugin_embeds_the_apple_silicon_workaround(self):
        name = "VISE plugin"
        setting = b"asyncpreemptoff=1"
        for defaults, tail in ((b"", b""), (b"randseednop=0,updatemaxprocs=0,", b""),
                               (b"", b",updatemaxprocs=0")):
            plugin = b"\0" + defaults + setting + tail + b"\0"
            release.verify_relay_preemption(plugin, name, embedded=True)
            with self.assertRaisesRegex(SystemExit, "standalone"):
                release.verify_relay_preemption(plugin, "standalone", embedded=False)
        for other in (b"", b"asyncpreemptoff=0", b"asyncpreemptoff=10", b"xasyncpreemptoff=1"):
            data = b"\0" + other + b"\0"
            release.verify_relay_preemption(data, "standalone", embedded=False)
            with self.assertRaisesRegex(SystemExit, name):
                release.verify_relay_preemption(data, name, embedded=True)

    def test_same_version_relay_with_stale_setup(self):
        assets = release.NATIVE / "assets"
        names = ["desktop.html", "setup.html", "web.html", "icon.svg", "apk.sha256"]
        for name in names:
            (assets / name).write_bytes(f"current {name}".encode())
        payload = b"same APK\0" + b"\0".join((assets / name).read_bytes() for name in names)
        release.verify_embedded_assets(payload, "relay")
        for name in names:
            with self.subTest(name=name):
                stale = payload.replace((assets / name).read_bytes(), b"old")
                with self.assertRaisesRegex(SystemExit, f"{name} in relay"):
                    release.verify_embedded_assets(stale, "relay")
        (assets / "desktop.html").write_bytes(b"")
        with self.assertRaisesRegex(SystemExit, "desktop.html"):
            release.verify_embedded_assets(payload, "VISE")

    def test_missing_and_stale_packages(self):
        with self.assertRaisesRegex(SystemExit, "Missing"):
            release.verify()
        for name in release.ASSETS:
            Path(name).write_bytes(b"changed")
        Path("SHA256SUMS.txt").write_text("")
        with self.assertRaisesRegex(SystemExit, "checksum"):
            release.verify()


class HandsetPreviewTests(unittest.TestCase):
    def test_payload_requires_matching_bytecode_and_resources(self):
        def sample(**entries):
            path = Path(self.enterContext(tempfile.TemporaryDirectory())) / "sample.apk"
            with zipfile.ZipFile(path, "w") as z:
                for name, value in entries.items():
                    z.writestr(name, value)
            return handset_preview.payload(path)

        files = {"classes.dex": b"code", "resources.arsc": b"table",
                 "AndroidManifest.xml": b"source", "res/raw/tone.wav": b"asset"}
        expected = sample(**files)
        signed = {"AndroidManifest.xml": b"renamed", "META-INF/MANIFEST.MF": b"entries",
                  "META-INF/ANDROID.SF": b"signature", "META-INF/ANDROID.RSA": b"cert"}
        self.assertEqual(expected, sample(**(files | signed)))
        for name in ("classes.dex", "classes2.dex", "resources.arsc", "res/raw/tone.wav",
                     "META-INF/services/service"):
            self.assertNotEqual(expected, sample(**(files | {name: b"changed"})))
        with self.assertRaisesRegex(SystemExit, "Missing Android payload"):
            sample(**{"AndroidManifest.xml": b"only"})

    def test_only_package_and_relative_names_change(self):
        original = ('A: package="com.gta6.ifruit" (Raw: "com.gta6.ifruit")\n'
                    'A: android:name(0x01010003)=".Main" (Raw: ".Main")\n'
                    'A: android:taskAffinity(0x01)="com.gta6.ifruit.incoming"')
        expected = ('A: package="com.gta6.ifruit.preview" (Raw: "com.gta6.ifruit.preview")\n'
                    'A: android:name(0x01010003)="com.gta6.ifruit.Main" (Raw: "com.gta6.ifruit.Main")\n'
                    'A: android:taskAffinity(0x01)="com.gta6.ifruit.incoming"')
        self.assertEqual(handset_preview.expected_manifest(original), expected)
        with self.assertRaisesRegex(SystemExit, "manifest package"):
            handset_preview.expected_manifest(expected)


class SourceArchiveTests(unittest.TestCase):
    def test_standalone_relay_matches_checkout(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(tmp):
            root = release.NATIVE
            (root / "assets").mkdir(parents=True)
            inputs = {"go.mod": b"module test", "go.sum": b"", "LICENSE.go-qrcode": b"license",
                      "delivery.go": b"package main", "assets/web.html": b"web"}
            for name, data in inputs.items():
                (root / name).write_bytes(data)

            def check(files):
                with zipfile.ZipFile("kit.zip", "w") as kit:
                    for name, data in files.items():
                        kit.writestr(str(root / name), data)
                with zipfile.ZipFile("kit.zip") as kit:
                    release.verify_standalone_relay(kit)

            check(inputs)
            for invalid in (inputs | {"delivery.go": b"old"}, inputs | {"extra.go": b"extra"},
                            inputs | {"assets/web.html": b"old"}, inputs | {"go.mod": b"old"},
                            {k: v for k, v in inputs.items() if k != "delivery.go"}):
                with self.assertRaisesRegex(SystemExit, "standalone relay"):
                    check(invalid)

    def test_standalone_requires_gallery_patch_and_reader(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(release.ROOT):
            for missing in ("vodka/vodka-phone-gallery.patch", "vodka/asi/src/gallery.rs"):
                with self.subTest(missing=missing), zipfile.ZipFile(Path(tmp) / "kit.zip", "w") as kit:
                    for file in ["vodka/README.md", "vodka/build.sh", "vodka/asi/src/gallery.rs",
                                 "vodka/vodka-phone-companion.patch", "vodka/vodka-phone-input.patch",
                                 "vodka/vodka-phone-gallery.patch"]:
                        if file != missing:
                            kit.write(file)
                    with self.assertRaisesRegex(SystemExit, missing):
                        release.verify_standalone_inputs(kit)

    def test_standalone_metadata_is_stable(self):
        # Run the real staging script twice with different local times and modes.
        with tempfile.TemporaryDirectory() as temp:
            builds = []
            for zone, mask in [("UTC", 0o022), ("Pacific/Honolulu", 0o077)]:
                output = Path(temp) / str(mask)
                subprocess.run(["bash", release.ROOT / "vodka/package.sh", output],
                               check=True, env=dict(os.environ, TZ=zone), umask=mask,
                               stdout=subprocess.DEVNULL)
                archive = output / release.KIT
                builds.append(archive.read_bytes())
                with zipfile.ZipFile(archive) as kit, contextlib.chdir(release.ROOT):
                    release.verify_standalone_relay(kit)
                    release.verify_standalone_inputs(kit)
                    self.assertEqual(kit.getinfo("vodka/build.sh").external_attr >> 16 & 0o777, 0o755)
                    for src in (Path("vodka/standalone/camera.rs"), release.MOD / "src/camera_motion.rs"):
                        self.assertEqual(kit.read(str(src)), (release.ROOT / src).read_bytes())
                        self.assertIn(src.name.encode(), kit.read("vodka/build.sh"))
                    self.assertEqual(kit.getinfo("README.md").external_attr >> 16 & 0o777, 0o644)
            self.assertEqual(hashlib.sha256(builds[0]).digest(), hashlib.sha256(builds[1]).digest())


if __name__ == "__main__":
    unittest.main()
