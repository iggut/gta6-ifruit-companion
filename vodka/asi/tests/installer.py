#!/usr/bin/env python3
"""Exercise extracted installers without touching a runner or requiring a build."""

import contextlib
import hashlib
import io
import os
import runpy
from unittest.mock import patch
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

VEHICLE_READY = "VISE::_CREATE_VEHICLE ready (found by the profile's code patterns)"
SOURCE = Path(__file__).resolve().parents[1] / "install.py"
PE = b"MZ" + bytes(58) + (64).to_bytes(4, "little") + b"PE\x00\x00\x64\x86"


def digest(data):
    return hashlib.sha256(data).hexdigest()


class Installer(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.base = Path(work.name)
        self.root = self.base / "Example game"
        self.plugins = self.root / "plugins"
        self.plugins.mkdir(parents=True)
        self.target = self.plugins / "ifruit-companion.asi"
        self.vault = self.root / ".ifruit-companion"
        self.receipt = self.vault / "receipt.json"
        self.bundle = self.root / "vise-bundle.json"
        self.bundle.write_text(json.dumps(dict(version="0.9.8", target_build="1.0.2.1",
            platform="windows-x64", entry_proxy="xinput1_4.dll", core_library="vise_core.dll")))
        profiles = self.root / "profiles"
        profiles.mkdir()
        (profiles / "1.0.2.1.json").write_text(json.dumps(dict(
            schema="vise.profile.v1", build="1.0.2.1", pe_image_size=184995840,
            coff_timestamp="0x6AF783D4")))
        (profiles / "natives.1.0.2.1.json").write_text(json.dumps(dict(
            schema="vise.native_map.v1", build="1.0.2.1")))
        for name in ("vodka.exe", "SDL3.dll", "xinput1_4.dll", "vise_core.dll"):
            (self.root / name).write_bytes(PE)
        for name in ("data/saves/game", "ifruit_companion.json", "plugins/other.asi"):
            file = self.root / name
            file.parent.mkdir(exist_ok=True, parents=True)
            file.write_bytes(b"untouched")
        (self.base / "plugins").mkdir()
        self.payload = self.base / "plugins" / self.target.name
        self.script = self.base / "install.py"
        self.package(b"one")

    def tearDown(self):
        for path in (self.root / "data/saves/game", self.root / "ifruit_companion.json", self.plugins / "other.asi"):
            self.assertEqual(path.read_bytes(), b"untouched")

    def package(self, data):
        self.payload.write_bytes(data)
        self.script.write_text(SOURCE.read_text().replace("@ASI_SHA256@", digest(data))
                               .replace("@APK_SHA256@", digest(b"test")))

    def invoke(self, action, success=True):
        result = subprocess.run([sys.executable, self.script, action, self.root],
                                text=True, capture_output=True)
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        return result.stdout if success else result.stderr

    def log(self, *lines):
        path = self.root / "ViSe.LoG"
        lines = ("vise_core bootstrap started; version=0.9.8; root=PRIVATE",) + lines
        path.write_bytes(b"".join(b"[INFO] " + line.encode() + b"\r\n" for line in lines))
        return path

    def call_fixture(self, data):
        folder = self.root / "Scripts" / "Lib"
        folder.mkdir(parents=True)
        library = folder / "Phone_Comms.luau"
        library.write_bytes(data)
        helper = SOURCE.parents[2] / "pengvin/ifruit-companion/src/vise/phone_controls.luau"
        (self.base / "phone_controls.txt").write_bytes(helper.read_bytes())
        return library

    def test_vise_12_only_for_matching_stock_vodka_bundles(self):
        manifest = json.loads(self.bundle.read_text())
        manifest.update(schema="vise.bundle_manifest.v1")
        stock = self.root / "vodka.exe"
        for version in ("1.2.1", "1.2.2"):
            with self.subTest(version=version):
                manifest["version"] = version
                for key, value in (("version", "1.2.0"), ("version", "1.2.3"), ("version", "2.0.0"),
                                   ("version", "1.2.2-rc.1"), ("schema", "other"),
                                   ("target_build", "1.0.2.2"), ("platform", "linux-x64"),
                                   ("entry_proxy", "version.dll")):
                    self.bundle.write_text(json.dumps({**manifest, key: value}))
                    self.invoke("install", False)
                    self.assertFalse(self.target.exists())
                self.bundle.write_text(json.dumps(manifest))
                other = stock.rename(self.root / "victory-amd.exe")
                self.invoke("install", False)
                other.rename(stock)
                self.assertIn(f"VISE {version}", self.invoke("install"))
                self.assertIn("matches this package", self.invoke("status"))
                self.invoke("remove")

    def test_suspect_requires_its_vise_bundle_and_sdl3(self):
        stock = self.root / "vodka.exe"
        suspect = stock.rename(self.root / "suspect-native.exe")
        manifest = json.loads(self.bundle.read_text())
        for version in ("0.9.8", "1.2.2", "1.2.5", "1.2.7"):
            with self.subTest(version=version):
                self.bundle.write_text(json.dumps({
                    **manifest, "version": version, "schema": "vise.bundle_manifest.v1",
                }))
                self.invoke("install", False)
                self.assertFalse(self.target.exists())
        manifest.update(version="1.2.6", schema="vise.bundle_manifest.v1")
        self.bundle.write_text(json.dumps(manifest))
        sdl = self.root / "SDL3.dll"
        sdl.unlink()
        self.assertIn("SDL3.dll", self.invoke("install", False))
        sdl.write_bytes(PE)
        self.assertIn("suspect-native.exe and VISE 1.2.6", self.invoke("install"))
        self.invoke("remove")
        suspect.rename(stock)
        self.invoke("install", False)

    def test_vise_121_call_controls_keep_utf8_preview_and_restore(self):
        self.check_vise_12_calls("1.2.1", "IFRUIT_PHONE_COMMS_121")

    def test_vise_122_call_controls_keep_utf8_preview_and_restore(self):
        self.check_vise_12_calls("1.2.2", "IFRUIT_PHONE_COMMS_122")

    def check_vise_12_calls(self, version, variable):
        fixture = os.environ.get(variable)
        if not fixture:
            self.skipTest(f"set {variable} to the VISE {version} bundle library")
        source = Path(fixture).read_bytes().replace(b"\r\n", b"\n")
        replacement = "while cut > 0 do"
        self.assertEqual(digest(source), '26d9898e08c9e30b056e9644c61b832889c0a9945ea0b4e3420c76b937f1cd5a')
        self.bundle.write_text(json.dumps({**json.loads(self.bundle.read_text()),
            "schema": "vise.bundle_manifest.v1", "version": version}))
        library = self.call_fixture(source)
        self.invoke("install")
        for data in (source, source.replace(b"\n", b"\r\n")):
            library.write_bytes(data)
            self.invoke("enable-calls")
            controlled = library.read_bytes()
            self.assertIn(replacement.encode(), controlled.replace(b"\r\n", b"\n"))
            self.assertIn("call controls enabled", self.invoke("status"))
            self.invoke("enable-calls")
            self.assertEqual(library.read_bytes(), controlled)
            library.write_bytes(controlled + b" ")
            self.invoke("disable-calls", False)
            self.assertEqual(library.read_bytes(), controlled + b" ")
            library.write_bytes(controlled)
            self.invoke("disable-calls")
            self.assertEqual(library.read_bytes(), data)
        self.invoke("enable-calls")
        self.invoke("remove")
        self.assertEqual(library.read_bytes(), data)

    def folder_fixture(self, data):
        path = self.root / "Scripts" / "Lib" / "Vise_Phone_Folder_App.luau"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        (self.plugins / "vise-phone-folder.asi").write_bytes(PE)
        (self.base / "folder_controls.txt").write_bytes(
            SOURCE.with_name("folder_controls.luau").read_bytes())
        self.invoke("install")
        return path

    def test_folder_rejects_unknown_and_linked_scripts(self):
        script = self.folder_fixture(b"custom")
        self.assertIn("Unknown or modified", self.invoke("enable-apps", False))
        script.with_suffix(".copy").hardlink_to(script)
        self.assertIn("regular", self.invoke("enable-apps", False))
        self.assertFalse((self.vault / "apps-original.bin").exists())
        self.assertEqual(script.read_bytes(), b"custom")

    @unittest.skipUnless(os.environ.get("IFRUIT_APPS_FOLDER"), "provide VISE Apps 0.2.0")
    def test_folder_direct_touch(self):
        data = Path(os.environ["IFRUIT_APPS_FOLDER"]).read_bytes().replace(b"\r\n", b"\n")
        script = self.folder_fixture(data)
        backup = self.vault / "apps-original.bin"
        for original in (data, data.replace(b"\n", b"\r\n")):
            script.write_bytes(original)
            self.invoke("enable-apps")
            wired = script.read_bytes()
            self.assertIn(b"ifruit:folder_v1", wired)
            self.assertEqual(b"\r" in original, b"\r" in wired)
            self.assertEqual(backup.read_bytes(), original)
            self.invoke("enable-apps")
            self.assertEqual(script.read_bytes(), wired)
            self.assertIn("Apps touch enabled", self.invoke("status"))
            if os.environ.get("IFRUIT_LUAU"):
                replay = self.base / "folder.luau"
                harness = Path(__file__).with_name("folder.luau").read_bytes()
                replay.write_bytes(harness.replace(b"-- INSERT_LOCAL_SCRIPT", wired))
                subprocess.run([os.environ["IFRUIT_LUAU"], replay], check=True, timeout=10)
            script.write_bytes(wired + b" ")
            self.invoke("remove", False)
            self.assertTrue(self.target.exists())
            self.assertEqual(script.read_bytes(), wired + b" ")
            script.write_bytes(wired)
            self.invoke("disable-apps")
            self.assertEqual(script.read_bytes(), original)
            self.assertFalse(backup.exists())
        self.invoke("enable-apps")
        self.invoke("remove")
        self.assertEqual(script.read_bytes(), original)

    def palmshift_fixture(self, source):
        script = self.root / "Scripts" / "PalmShift_RT.luau"
        script.parent.mkdir(exist_ok=True)
        script.write_bytes(source)
        (self.plugins / "PalmshiftInventory.asi").write_bytes(PE)
        (self.base / "palmshift_controls.txt").write_bytes(
            SOURCE.with_name("palmshift_controls.luau").read_bytes())
        self.invoke("install")
        return script

    def test_palmshift_rejects_unknown_and_linked_scripts(self):
        script = self.palmshift_fixture(b"custom")
        self.assertIn("Unknown or modified", self.invoke("enable-palmshift", False))
        script.with_suffix(".original").hardlink_to(script)
        self.assertIn("regular", self.invoke("enable-palmshift", False))
        self.assertFalse((self.vault / "palmshift-original.bin").exists())
        self.assertEqual(script.read_bytes(), b"custom")

    @unittest.skipUnless(os.environ.get("IFRUIT_PALMSHIFT"), "provide Palmshift RT 2.0.0")
    def test_palmshift_round_trip(self):
        data = Path(os.environ["IFRUIT_PALMSHIFT"]).read_bytes().replace(b"\r\n", b"\n")
        script = self.palmshift_fixture(data)
        backup = self.vault / "palmshift-original.bin"
        for original in (data, data.replace(b"\n", b"\r\n")):
            script.write_bytes(original)
            self.invoke("enable-palmshift")
            wired = script.read_bytes()
            self.assertIn(b"ifruit:palmshift_v1", wired)
            self.assertEqual(b"\r" in original, b"\r" in wired)
            self.assertEqual(backup.read_bytes(), original)
            self.invoke("enable-palmshift")
            self.assertEqual(script.read_bytes(), wired)
            self.assertIn("Palmshift touch enabled", self.invoke("status"))
            if os.environ.get("IFRUIT_LUAU"):
                replay = self.base / "palmshift.luau"
                harness = Path(__file__).with_name("palmshift.luau").read_bytes()
                replay.write_bytes(harness.replace(b"-- INSERT_LOCAL_SCRIPT", wired))
                subprocess.run([os.environ["IFRUIT_LUAU"], replay], check=True, timeout=10)
            script.write_bytes(wired + b" ")
            self.invoke("remove", False)
            self.assertTrue(self.target.exists())
            self.assertEqual(script.read_bytes(), wired + b" ")
            script.write_bytes(wired)
            self.invoke("disable-palmshift")
            self.assertEqual(script.read_bytes(), original)
            self.assertFalse(backup.exists())
        self.invoke("enable-palmshift")
        self.invoke("remove")
        self.assertEqual(script.read_bytes(), original)

    @unittest.skipUnless(os.environ.get("IFRUIT_PALMSHIFT"), "provide Palmshift RT 2.0.0")
    def test_disable_palmshift_after_runner_update(self):
        data = Path(os.environ["IFRUIT_PALMSHIFT"]).read_bytes()
        script = self.palmshift_fixture(data)
        self.invoke("enable-palmshift")
        self.bundle.unlink()
        self.invoke("enable-palmshift", False)
        self.invoke("disable-palmshift")
        self.assertEqual(script.read_bytes(), data)
        self.assertFalse((self.vault / "palmshift-original.bin").exists())

    @unittest.skipUnless(all(os.environ.get(key) for key in
                            ("IFRUIT_PALMSHIFT", "IFRUIT_APPS_FOLDER", "IFRUIT_TRAP")),
                         "provide Palmshift, VISE Apps and VICEHUSTLING")
    def test_adapter_conflict_preserves_other_controls_on_remove_and_rollback(self):
        palm = self.palmshift_fixture(Path(os.environ["IFRUIT_PALMSHIFT"]).read_bytes())
        apps = self.folder_fixture(Path(os.environ["IFRUIT_APPS_FOLDER"]).read_bytes())
        trap = self.trap_fixture(Path(os.environ["IFRUIT_TRAP"]).read_bytes())
        originals = {p: p.read_bytes() for p in (palm, apps, trap)}
        self.package(b"two")
        self.invoke("install")
        for name in ("palmshift", "apps", "trap"):
            self.invoke("enable-" + name)
        wired = trap.read_bytes()
        trap.write_bytes(wired + b"-- local edit\n")

        def snapshot():
            return {p: digest(p.read_bytes()) for p in self.root.rglob("*") if p.is_file()}

        before = snapshot()
        for action in ("remove", "rollback"):
            with self.subTest(action=action):
                self.assertIn("TRAP changed", self.invoke(action, False))
                self.assertEqual(snapshot(), before)
        trap.write_bytes(wired)
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")
        for path, data in originals.items():
            self.assertEqual(path.read_bytes(), data)

    @unittest.skipUnless(os.environ.get("IFRUIT_PALMSHIFT"), "provide Palmshift RT 2.0.0")
    def test_plugin_backup_conflict_preserves_palmshift(self):
        script = self.palmshift_fixture(Path(os.environ["IFRUIT_PALMSHIFT"]).read_bytes())
        self.invoke("enable-palmshift")
        wired = script.read_bytes()
        backup = self.vault / (digest(self.target.read_bytes()) + ".bak")
        backup.write_bytes(b"damaged")
        self.assertIn("Backup verification failed", self.invoke("remove", False))
        self.assertEqual(script.read_bytes(), wired)
        self.assertTrue((self.vault / "palmshift-original.bin").exists())

    def trap_fixture(self, source):
        script = self.root / "Scripts" / "Drug_Menu.luau"
        script.parent.mkdir(exist_ok=True)
        script.write_bytes(source)
        (self.plugins / "drug-inv.asi").write_bytes(PE)
        (self.base / "trap_controls.txt").write_bytes(
            SOURCE.with_name("trap_controls.luau").read_bytes())
        self.invoke("install")
        return script

    def test_trap_rejects_unknown_and_linked_scripts(self):
        script = self.trap_fixture(b"custom")
        self.assertIn("Unknown or modified", self.invoke("enable-trap", False))
        script.with_suffix(".original").hardlink_to(script)
        self.assertIn("regular", self.invoke("enable-trap", False))
        self.assertFalse((self.vault / "trap-original.bin").exists())
        self.assertEqual(script.read_bytes(), b"custom")

    @unittest.skipUnless(os.environ.get("IFRUIT_TRAP"), "provide VICEHUSTLING 1.7.1")
    def test_trap_round_trip(self):
        data = Path(os.environ["IFRUIT_TRAP"]).read_bytes().replace(b"\r\n", b"\n")
        script = self.trap_fixture(data)
        backup = self.vault / "trap-original.bin"
        for original in (data, data.replace(b"\n", b"\r\n")):
            script.write_bytes(original)
            self.invoke("enable-trap")
            wired = script.read_bytes()
            self.assertIn(b"ifruit:trap_v1", wired)
            self.assertEqual(b"\r" in original, b"\r" in wired)
            self.assertEqual(backup.read_bytes(), original)
            self.invoke("enable-trap")
            self.assertEqual(script.read_bytes(), wired)
            self.assertIn("TRAP touch enabled", self.invoke("status"))
            if os.environ.get("IFRUIT_LUAU"):
                replay = self.base / "trap.luau"
                harness = Path(__file__).with_name("trap.luau").read_bytes()
                replay.write_bytes(harness.replace(b"-- INSERT_LOCAL_SCRIPT", wired))
                subprocess.run([os.environ["IFRUIT_LUAU"], replay], check=True, timeout=10)
            script.write_bytes(wired + b" ")
            self.invoke("remove", False)
            self.assertTrue(self.target.exists())
            self.assertEqual(script.read_bytes(), wired + b" ")
            script.write_bytes(wired)
            self.invoke("disable-trap")
            self.assertEqual(script.read_bytes(), original)
            self.assertFalse(backup.exists())
        self.invoke("enable-trap")
        self.invoke("remove")
        self.assertEqual(script.read_bytes(), original)

    def wallpaper_fixture(self, data):
        path = self.root / "Scripts" / "Phone_Background.luau"
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(data)
        (self.plugins / "phone_background.asi").write_bytes(PE)
        (self.base / "wallpaper_controls.txt").write_bytes(
            SOURCE.with_name("wallpaper_controls.luau").read_bytes())
        return path

    def test_wallpaper_refuses_custom_script_and_links(self):
        path = self.wallpaper_fixture(b"custom")
        self.invoke("install")
        self.assertIn("Unknown or modified", self.invoke("enable-wallpaper", False))
        self.assertEqual(path.read_bytes(), b"custom")
        path.with_suffix(".original").hardlink_to(path)
        self.assertIn("regular", self.invoke("enable-wallpaper", False))
        self.assertFalse((self.vault / "wallpaper-original.bin").exists())

    def test_migrate_wallpaper_from_original_touch_adapter(self):
        if not all(k in os.environ for k in ("IFRUIT_WALLPAPER", "IFRUIT_WALLPAPER_PREVIOUS")):
            self.skipTest("provide both original and previous adapted wallpaper fixtures")
        original, old = [Path(os.environ[k]).read_bytes().replace(b"\r\n", b"\n")
                         for k in ("IFRUIT_WALLPAPER", "IFRUIT_WALLPAPER_PREVIOUS")]
        path = self.wallpaper_fixture(old)
        self.invoke("install")
        backup = self.vault / "wallpaper-original.bin"
        self.invoke("enable-wallpaper", False)
        self.assertFalse(backup.exists())
        for eol in (b"\n", b"\r\n"):
            source = original.replace(b"\n", eol)
            previous = old.replace(b"\n", eol)
            backup.write_bytes(source)
            for bad in (previous + b" ", old if eol != b"\n" else old.replace(b"\n", b"\r\n")):
                path.write_bytes(bad)
                self.invoke("enable-wallpaper", False)
                self.assertEqual(path.read_bytes(), bad)
            path.write_bytes(previous)
            self.assertIn("older wallpaper controls", self.invoke("status"))
            self.invoke("enable-wallpaper")
            self.assertNotEqual(path.read_bytes(), previous)
            self.assertEqual(backup.read_bytes(), source)
            self.invoke("disable-wallpaper")
            self.assertEqual(path.read_bytes(), source)
        backup.write_bytes(original)
        path.write_bytes(old)
        self.invoke("remove")
        self.assertEqual(path.read_bytes(), original)

    def test_wallpaper_roundtrip(self):
        if "IFRUIT_WALLPAPER" not in os.environ:
            self.skipTest("provide IFRUIT_WALLPAPER from Phone Wallpaper 1.0.0")
        source = Path(os.environ["IFRUIT_WALLPAPER"]).read_bytes().replace(b"\r\n", b"\n")
        path = self.wallpaper_fixture(source)
        self.invoke("enable-wallpaper", False)
        self.invoke("install")
        self.assertEqual(path.read_bytes(), source)
        for original in (source, source.replace(b"\n", b"\r\n")):
            path.write_bytes(original)
            self.invoke("enable-wallpaper")
            wired = path.read_bytes()
            self.assertIn(b"ifruit:wallpaper_v1", wired)
            if os.environ.get("IFRUIT_LUAU"):
                replay = self.base / "replay.luau"
                harness = Path(__file__).with_name("wallpaper.luau").read_bytes()
                replay.write_bytes(harness.replace(b"-- INSERT_LOCAL_SCRIPT", wired))
                subprocess.run([os.environ["IFRUIT_LUAU"], replay], check=True, timeout=10)
            self.assertEqual(b"\r" in original, b"\r" in wired)
            self.invoke("enable-wallpaper")
            self.assertEqual(path.read_bytes(), wired)
            self.assertIn("Wallpaper touch enabled", self.invoke("status"))
            path.write_bytes(wired + b" ")
            self.invoke("remove", False)
            self.assertEqual(path.read_bytes(), wired + b" ")
            self.assertTrue(self.target.exists())
            path.write_bytes(wired)
            self.invoke("disable-wallpaper")
            self.assertEqual(path.read_bytes(), original)
        self.invoke("enable-wallpaper")
        self.invoke("remove")
        self.assertEqual(path.read_bytes(), original)

    def test_calls_refuse_unknown_libraries_and_unmanaged_plugins(self):
        library = self.call_fixture(b"custom script")
        self.target.write_bytes(b"one")
        self.invoke("enable-calls", False)
        self.target.unlink()
        self.invoke("install")
        self.assertIn("Unknown or modified", self.invoke("enable-calls", False))
        self.assertEqual(library.read_bytes(), b"custom script")
        self.assertFalse((self.vault / "phone-comms-original.bin").exists())
        self.invoke("remove")
        self.assertEqual(library.read_bytes(), b"custom script")

    def call_source(self):
        if "IFRUIT_PHONE_COMMS" in os.environ:
            source = Path(os.environ["IFRUIT_PHONE_COMMS"]).read_bytes()
        else:
            libraries = list(SOURCE.parent.glob("target/VISE-*/scripts/lib/phone_comms.luau"))
            if len(libraries) != 1:
                self.skipTest("build the pinned VISE SDK or provide IFRUIT_PHONE_COMMS")
            source = libraries[0].read_bytes()
        return source

    def test_call_upgrade_requires_pinned_bytes_matching_endings_and_backup(self):
        source = self.call_source().replace(b"\r\n", b"\n")
        library = self.call_fixture(source)
        backup = self.vault / "phone-comms-original.bin"
        self.invoke("install")
        self.invoke("enable-calls")
        adapted = library.read_bytes()
        # Simulate an earlier pinned adapter without vendoring the SDK.
        previous = adapted + b"-- earlier controls\n"
        pin = runpy.run_path(str(self.script))["PREVIOUS_CONTROLLED"]
        self.script.write_text(self.script.read_text().replace(pin, digest(previous)))
        for changed in (previous + b" ", previous.replace(b"\n", b"\r\n", 1)):
            library.write_bytes(changed)
            self.invoke("enable-calls", False)
            self.assertEqual(library.read_bytes(), changed)
        library.write_bytes(previous)
        self.assertIn("older controls", self.invoke("status"))
        self.invoke("enable-calls")
        self.assertEqual(library.read_bytes(), adapted)
        self.assertEqual(backup.read_bytes(), source)
        library.write_bytes(previous)
        self.invoke("disable-calls")
        self.assertEqual(library.read_bytes(), source)
        library.write_bytes(previous)
        self.invoke("enable-calls", False)
        self.assertFalse(backup.exists())

    def test_scoped_calls_reversible_and_tamper_safe(self):
        source = self.call_source()
        library = self.call_fixture(source)
        backup = self.vault / "phone-comms-original.bin"
        self.invoke("install")
        self.assertEqual(library.read_bytes(), source)
        self.invoke("enable-calls")
        adapted = library.read_bytes()
        self.assertIn(b"ifruit:call_input_v1", adapted)
        self.assertEqual(b"\r\n" in source, b"\r\n" in adapted)
        self.assertEqual(backup.read_bytes(), source)
        self.invoke("enable-calls")
        self.assertEqual(library.read_bytes(), adapted)
        self.assertIn("call controls enabled", self.invoke("status"))
        library.write_bytes(b"newer version")
        self.invoke("disable-calls", False)
        self.invoke("remove", False)
        self.assertEqual(library.read_bytes(), b"newer version")
        self.assertEqual(self.target.read_bytes(), b"one")
        library.write_bytes(adapted)
        backup.write_bytes(b"modified")
        self.invoke("disable-calls", False)
        self.assertEqual(library.read_bytes(), adapted)
        backup.write_bytes(source)
        self.invoke("disable-calls")
        self.assertFalse(backup.exists())
        self.assertEqual(library.read_bytes(), source)
        # Both the LF SDK source and Windows CRLF distribution must round-trip.
        source = source.replace(b"\r\n", b"\n")
        if b"\r\n" not in adapted:
            source = source.replace(b"\n", b"\r\n")
        library.write_bytes(source)
        self.invoke("enable-calls")
        self.assertEqual(b"\r\n" in source, b"\r\n" in library.read_bytes())
        self.invoke("remove")
        self.assertEqual(library.read_bytes(), source)

    def test_setup_checks_only_local_apk_without_pairing_or_redirects(self):
        check = runpy.run_path(str(self.script))["setup_response"]
        for status, headers, body, expected in [
            (200, b"Content-Length: 4", b"test", "APK from this package"),
            (200, b"Content-Length: 4", b"nope", "different APK"),
            (200, b"Content-Length: 4", b"no", "complete desktop setup response"),
            (200, b"Content-Length: 20000000", b"", "Unexpected response"),
            (200, b"Connection: close", b"test", "Unexpected response"),
            (302, b"Location: http://PRIVATE/", b"", "Unexpected response"),
            (500, b"Content-Length: 7", b"PRIVATE", "Unexpected response"),
        ]:
            with self.subTest(status=status, expected=expected), patch("socket.create_connection") as connect:
                response = (b"HTTP/1.1 %d test\r\nContent-Type: application/vnd.android.package-archive\r\n"
                            % status + headers + b"\r\n\r\n" + body)
                client = connect.return_value
                client.makefile.return_value = io.BytesIO(response)
                report = check()
                self.assertIn(expected, report)
                self.assertNotIn("PRIVATE", report)
                self.assertEqual(connect.call_count, 1)
                self.assertEqual(connect.call_args.args[:2], (("127.0.0.1", 18767), 3))
                client.sendall.assert_called_once()
                request = client.sendall.call_args.args[0]
                self.assertTrue(request.startswith(b"GET /iFruitCompanion.apk HTTP/1.1\r\n"))
                self.assertNotIn(b"Authorization", request)
                self.assertNotIn(b"Cookie", request)

    def test_setup_unavailable_and_deadline(self):
        installer = runpy.run_path(str(self.script))
        for error, message in [(ConnectionRefusedError(), "No listener"), (TimeoutError(), "timed out"),
                               (OSError("PRIVATE"), "Could not read")]:
            with patch("socket.create_connection", side_effect=error):
                report = installer["setup_response"]()
                self.assertIn(message, report)
                self.assertNotIn("PRIVATE", report)
        output = io.StringIO()
        with patch("threading.Thread") as thread, contextlib.redirect_stdout(output):
            installer["check_setup"]()
        thread.return_value.join.assert_called_once_with(3)
        self.assertIn("timed out", output.getvalue())

    def test_setup_check_is_opt_in_and_independent_of_the_log(self):
        self.log("loaded plugin 'ifruit-companion.asi'", "Android tile registered")
        for options in ([], ["--check-setup"]):
            output = io.StringIO()
            with patch.object(sys, "argv", [str(self.script), "diagnose", str(self.root), *options]), \
                    patch("socket.create_connection", side_effect=ConnectionRefusedError) as connect, \
                    contextlib.redirect_stdout(output):
                runpy.run_path(str(self.script), run_name="__main__")
            self.assertIn("Android tile registered", output.getvalue())
            self.assertEqual(connect.call_count, len(options))
            self.assertEqual("No listener" in output.getvalue(), bool(options))
        self.assertFalse(self.vault.exists())

    def test_setup_probe_requires_diagnose(self):
        result = subprocess.run([sys.executable, self.script, "install", self.root, "--check-setup"],
                                text=True, capture_output=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("requires diagnose", result.stderr)
        self.assertFalse(self.vault.exists())
        self.assertFalse(self.target.exists())

    def test_diagnose_manual_install_and_last_launch_only(self):
        self.target.write_bytes(b"manual")
        self.bundle.unlink()
        path = self.log("iFruit host: vodka.exe", "Positional touch ready",
                        "iFruit 1.0.0 ready", "loaded plugin 'ifruit-companion.asi'",
                        "iFruit virtual gamepad ready (SDL3 virtual)",
                        "vise_core bootstrap started; version=0.9.8; root=PRIVATE",
                        "game ui map sprites: ready")
        before = path.read_bytes()
        report = self.invoke("diagnose")
        self.assertIn("map sprite setup", report)
        self.assertNotIn("gamepad ready", report)
        self.assertNotIn("PRIVATE", report)
        self.assertEqual(path.read_bytes(), before)
        self.assertEqual(self.target.read_bytes(), b"manual")
        self.assertFalse(self.vault.exists())

    def test_phone_setup_before_load_and_after_retry(self):
        self.invoke("install")
        for marker, label in [
            ("game ui pause rows: ready", "pause menu row setup"),
            ("game ui: phone home and grid hooks installed", "phone home and grid setup"),
            ("game ui: phone flow hook installed", "phone flow setup"),
            ("game ui phone: ready", "phone UI readiness"),
            (VEHICLE_READY, "vehicle native setup"),
        ]:
            with self.subTest(stage=label):
                path = self.log("loaded plugin 'ifruit-companion.asi'", "Android tile registered",
                                "vise_core bootstrap started; version=0.9.8; root=PRIVATE", marker)
                before = path.read_bytes()
                for report in (self.invoke("diagnose"), self.invoke("status"),
                               self.guide(str(self.root) + "\n\n")):
                    self.assertIn(label, report)
                    self.assertIn("before any confirmed iFruit load", report)
                    self.assertIn("same settings", report)
                    self.assertIn("pairing and saves", report)
                    self.assertNotIn("Android tile registered", report)
                    self.assertNotIn("PRIVATE", report)
                self.assertEqual(path.read_bytes(), before)
                self.assertEqual(self.target.read_bytes(), b"one")
                self.log(marker, "iFruit host: vodka.exe", "iFruit 1.0.0 ready",
                         "loaded plugin 'ifruit-companion.asi'", "Android tile registered")
                report = self.invoke("diagnose")
                self.assertIn("Android tile registered", report)
                self.assertNotIn("retry", report)

    def test_phone_setup_advice_requires_exact_final_marker(self):
        marker = "game ui: phone flow hook installed"
        for messages, expected in [
            ((VEHICLE_READY + " PRIVATE",), "load unconfirmed"),
            ((VEHICLE_READY, "PRIVATE"), "load unconfirmed"),
            (("game ui pause rows: ready PRIVATE",), "load unconfirmed"),
            (("game ui pause rows: ready", "game ui settings rows: ready"), "load unconfirmed"),
            ((marker + " PRIVATE",), "load unconfirmed"),
            (("game ui phone: ready PRIVATE",), "load unconfirmed"),
            (("game ui phone: ready", "PRIVATE"), "load unconfirmed"),
            ((marker, "PRIVATE"), "load unconfirmed"),
            (("iFruit host: vodka.exe", marker), "initialization started"),
            (("plugin directory load complete: loaded=5, failed=0, plain=0", marker),
             "without confirming iFruit"),
            ((marker, "game ui map sprites: ready"), "map sprite setup"),
        ]:
            with self.subTest(messages=messages):
                self.log(*messages)
                report = self.invoke("diagnose")
                self.assertIn(expected, report)
                self.assertNotIn("phone flow setup", report)
                self.assertNotIn("PRIVATE", report)

    def test_diagnose_last_attachment_only(self):
        self.log("iFruit host: vodka.exe", "Positional touch ready", "iFruit 1.0.0 ready",
                 "loaded plugin 'ifruit-companion.asi'", "iFruit virtual gamepad ready (XInput hook)",
                 "iFruit host: vodka.exe", "iFruit startup failed")
        report = self.invoke("diagnose")
        self.assertIn("iFruit startup failed", report)
        self.assertNotIn("VISE loaded", report)
        self.assertNotIn("gamepad ready", report)

    def test_diagnose_window_starts_at_header(self):
        path = self.log("loaded plugin 'ifruit-companion.asi'")
        data = path.read_bytes()
        window = data + b"x" * (4 * 1024 * 1024 - len(data) - 1) + b"\n"
        path.write_bytes(b"old\n" + window)
        self.assertIn("VISE loaded", self.invoke("diagnose"))
        path.write_bytes(b"old " + window)
        self.assertIn("No VISE startup header", self.invoke("diagnose"))

    def test_diagnose_ready_control_failures_and_missing_gamepad(self):
        for gamepad, expected in [("iFruit virtual gamepad ready (SDL3 virtual)", "gamepad ready"),
                                  ("Gamepad injection unavailable. Enable SDL3 or XInput and restart.", "Enable SDL3"),
                                  ("other plugin ready", "Gamepad readiness unconfirmed")]:
            self.log("iFruit host: vodka.exe", "Positional touch ready", "iFruit 1.0.0 ready",
                     "loaded plugin 'ifruit-companion.asi'", gamepad, "PRIVATE")
            report = self.invoke("diagnose")
            self.assertIn("iFruit 1.0.0", report)
            self.assertIn("touch ready", report)
            self.assertIn(expected, report)
            self.assertNotIn("PRIVATE", report)
        self.log("iFruit host: victory-amd.exe", "Positional touch unavailable",
                 "iFruit 1.0.0 ready", "loaded plugin 'IFRUIT-COMPANION.ASI'")
        self.assertIn("touch unavailable", self.invoke("diagnose"))

    def test_diagnose_plugin_load_before_controls(self):
        self.log("iFruit host: vodka.exe", "Positional touch ready", "iFruit 1.0.0 ready",
                 "loaded plugin 'ifruit-companion.asi'",
                 "plugin directory load complete: loaded=6, failed=0, plain=0")
        report = self.invoke("diagnose")
        self.assertIn("Gamepad readiness unconfirmed", report)
        self.assertIn("shader", report)
        self.assertIn("Story Mode", report)
        self.assertNotIn("Enable SDL3", report)
        self.assertNotIn("Android tile registered", report)

    def test_diagnose_tile_belongs_to_current_load(self):
        for marker, expected in [
            ("Android tile registered", "Android tile registered"),
            ("Android tile unavailable: update VISE GameUI", "update VISE GameUI"),
            ("Android tile registered PRIVATE", "Android tile registration unconfirmed"),
        ]:
            self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'",
                     "Android tile registered", "iFruit host: victory-amd.exe",
                     "loaded plugin 'ifruit-companion.asi'",
                     "iFruit virtual gamepad ready (SDL3 virtual)", marker)
            report = self.invoke("diagnose")
            self.assertIn(expected, report)
            self.assertEqual("Android tile registered" in report, marker == "Android tile registered")
            self.assertNotIn("PRIVATE", report)
            self.assertNotIn("shader", report)

    def test_diagnose_startup_and_missing_plugin(self):
        self.assertIn("No vise.log", self.invoke("diagnose"))
        for message in ("iFruit startup failed", "iFruit D3D12 initialization failed"):
            self.log("iFruit host: vodka.exe", message,
                     "plugin directory load complete: loaded=5, failed=1, plain=0")
            self.assertIn(message, self.invoke("diagnose"))
        self.log("plugin directory load complete: loaded=5, failed=0, plain=0")
        self.assertIn("without confirming iFruit", self.invoke("diagnose"))
        self.log("iFruit host: vodka.exe", "iFruit 1.0.0 ready")
        self.assertIn("load unconfirmed", self.invoke("diagnose"))

    def test_diagnose_log_independent_of_status(self):
        self.invoke("install")
        self.log("game ui map sprites: ready")
        report = self.invoke("status")
        self.assertIn("matches this package", report)
        self.assertIn("map sprite setup", report)
        self.assertIn("map sprite setup", self.guide(str(self.root) + "\n\n"))
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_diagnose_shortcut_and_recovered_pad(self):
        path = self.log("iFruit host: vodka.exe",
                        "iFruit Companion: Pause Menu entry unavailable",
                        "iFruit Companion: Shift+P pairing shortcut ready",
                        "iFruit 1.0.0 ready", "loaded plugin 'ifruit-companion.asi'",
                        "Gamepad injection unavailable. Enable SDL3 or XInput and restart.",
                        "iFruit virtual gamepad ready (XInput hook)")
        report = self.invoke("diagnose")
        self.assertIn("Shift+P", report)
        self.assertIn("gamepad ready", report)
        self.assertNotIn("Enable SDL3", report)
        self.assertIn("No installed plugin", self.invoke("status"))
        self.invoke("install")
        os.utime(path, (1500000000, 1500000000))
        self.assertIn("predates", self.invoke("status"))

    def test_diagnose_after_removal_and_reinstall(self):
        self.invoke("install")
        path = self.log("iFruit host: victory-amd.exe", "iFruit 1.0.0 ready",
                        "loaded plugin 'ifruit-companion.asi'", "Android tile registered")
        before = path.read_bytes()
        self.invoke("remove")
        report = self.invoke("diagnose")
        self.assertIn("No installed plugin", report)
        self.assertLess(report.index("No installed plugin"), report.index("VISE loaded"))
        self.assertIn("Android tile registered", report)
        self.assertFalse(self.target.exists())
        self.invoke("rollback")
        os.utime(path, (1500000000, 1500000000))
        plugin = self.target.rename(self.plugins / "IFruit-Companion.ASI")
        folder = self.plugins.rename(self.root / "Plugins")
        report = self.invoke("diagnose")
        self.assertIn("predates", report)
        self.assertNotIn("No installed plugin", report)
        self.assertEqual((folder / plugin.name).read_bytes(), b"one")
        self.assertEqual(path.read_bytes(), before)
        folder.rename(self.plugins)

    def test_diagnose_log_copy_and_invalid_plugin(self):
        self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'")
        self.target.mkdir()
        report = self.invoke("diagnose")
        self.assertIn("Plugin file could not be checked", report)
        self.assertNotIn(str(self.root), report)
        self.assertIn("VISE loaded", report)
        self.plugins.rename(self.root / "offline")
        try:
            report = self.invoke("diagnose")
            self.assertIn("VISE loaded", report)
            self.assertNotIn("No installed plugin", report)
            self.assertNotIn("predates", report)
            self.assertFalse(self.plugins.exists())
        finally:
            (self.root / "offline").rename(self.plugins)

    @unittest.skipIf(os.name == "nt", "POSIX aliases and symbolic links")
    def test_diagnose_does_not_follow_plugin_folder_link(self):
        self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'")
        offline = self.plugins.rename(self.root / "offline")
        self.plugins.symlink_to(offline, target_is_directory=True)
        try:
            report = self.invoke("diagnose")
            self.assertIn("Plugin file could not be checked", report)
            self.assertNotIn("No installed plugin", report)
            self.assertIn("VISE loaded", report)
        finally:
            self.plugins.unlink()
            offline.rename(self.plugins)

    def test_diagnose_truncated_unrelated_and_overlong(self):
        path = self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'")
        previous = path.read_bytes()
        path.write_bytes(previous + b"[INFO] vise_core bootstrap started; version=PRIVATE")
        self.assertIn("Incomplete", self.invoke("diagnose"))
        path.write_bytes(previous + b"x" * (4 * 1024 * 1024) + b"\n")
        self.assertIn("No VISE startup header", self.invoke("diagnose"))
        path.write_bytes(path.read_bytes() + previous)
        self.assertIn("VISE loaded", self.invoke("diagnose"))
        path.write_bytes(b"PRIVATE\xff[INFO] loaded plugin 'ifruit-companion.asi'\n")
        report = self.invoke("diagnose")
        self.assertNotIn("PRIVATE", report)
        self.assertNotIn("VISE loaded", report)
        path.unlink()
        path.mkdir()
        self.assertIn("Cannot read", self.invoke("diagnose"))
        self.invoke("install")

    @unittest.skipIf(os.name == "nt", "POSIX aliases and symbolic links")
    def test_diagnose_skips_aliases_and_links(self):
        path = self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'")
        alias = self.root / "vise.log"
        if alias.exists():
            self.skipTest("case-insensitive filesystem")
        alias.write_bytes(b"")
        self.assertIn("Cannot read", self.invoke("status"))
        alias.unlink()
        outside = self.base / "private"
        path.rename(outside)
        alias.symlink_to(outside)
        self.assertIn("Cannot read", self.invoke("diagnose"))
        self.assertNotIn("VISE loaded", self.invoke("status"))

    def test_lifecycle(self):
        self.invoke("status")
        self.assertFalse(self.vault.exists())
        self.invoke("install")
        self.invoke("rollback", False)
        self.package(b"two")
        self.invoke("install")
        self.assertIn("Already", self.invoke("install"))
        self.assertEqual(self.target.read_bytes(), b"two")
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.bundle.unlink()
        self.invoke("remove")
        self.assertFalse(self.target.exists())
        self.invoke("remove")

    def test_foreign_and_modified(self):
        self.target.write_bytes(b"foreign")
        for action in ("install", "remove", "rollback"):
            self.invoke(action, False)
            self.assertEqual(self.target.read_bytes(), b"foreign")
        self.target.unlink()
        self.invoke("install")
        self.target.write_bytes(b"changed")
        self.invoke("remove", False)
        self.invoke("install", False)
        self.assertEqual(self.target.read_bytes(), b"changed")

    def manual_copy(self):
        # Substitute a small fixture for the exact historical plugin.
        self.script.write_text(self.script.read_text().replace(
            runpy.run_path(str(self.script))["MANUAL_080"], digest(b"manual 080")))
        self.target.write_bytes(b"manual 080")

    def test_explicit_manual_upgrade_and_restore(self):
        self.manual_copy()
        self.assertIn("Unmanaged 0.8.0", self.invoke("status"))
        for action in ("install", "rollback", "remove"):
            self.assertIn("upgrade-manual", self.invoke(action, False))
        self.assertFalse(self.vault.exists())
        self.invoke("upgrade-manual")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.assertEqual((self.vault / (digest(b"manual 080") + ".bak")).read_bytes(), b"manual 080")
        self.invoke("upgrade-manual", False)
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"manual 080")
        self.invoke("upgrade-manual", False)
        self.invoke("install")
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_manual_upgrade_requires_exact_bytes_and_clean_profile(self):
        self.invoke("upgrade-manual", False)
        self.manual_copy()
        self.target.write_bytes(b"manual 080!")
        self.invoke("upgrade-manual", False)
        self.assertEqual(self.target.read_bytes(), b"manual 080!")
        self.target.write_bytes(b"manual 080")
        for marker in (self.root / ".VIPER-VISE-store.TOML", self.plugins / "Phone2D.asi"):
            marker.write_bytes(b"fixture")
            self.invoke("upgrade-manual", False)
            marker.unlink()
        self.payload.write_bytes(b"wrong package")
        self.invoke("upgrade-manual", False)
        self.assertEqual(self.target.read_bytes(), b"manual 080")
        self.assertFalse(self.vault.exists())

    def test_guided_manual_upgrade_requires_opt_in(self):
        self.manual_copy()
        path = f"{self.root}\n"
        self.guide(path + "install\nyes\n", False)
        for choice in ("\n", "upgrade-manual\n", "upgrade-manual\nno\n"):
            self.assertIn("mod manager", self.guide(path + choice))
            self.assertFalse(self.vault.exists())
        self.assertEqual(self.target.read_bytes(), b"manual 080")
        self.guide(path + "upgrade-manual\nyes\n")
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_manual_upgrade_rechecks_target_and_ownership(self):
        self.manual_copy()
        manage = runpy.run_path(str(self.script))["manage"]
        def confirm(prompt):
            if "yes" in prompt:
                self.target.write_bytes(b"replacement")
                return "yes"
            return "upgrade-manual"
        with patch("builtins.input", side_effect=confirm), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(ValueError):
                manage("setup", self.root)
        self.assertEqual(self.target.read_bytes(), b"replacement")
        self.assertFalse(self.vault.exists())

    def test_manual_ownership_change_during_prompt(self):
        self.manual_copy()
        manage = runpy.run_path(str(self.script))["manage"]
        marker = self.root / ".viper-vise-store.toml"
        for path in (marker, self.receipt):
            def confirm(prompt):
                if "yes" in prompt:
                    path.parent.mkdir(exist_ok=True)
                    path.write_text(json.dumps(dict(installed=digest(b"manual 080"), previous=None)))
                    return "yes"
                return "upgrade-manual"
            with patch("builtins.input", side_effect=confirm), contextlib.redirect_stdout(io.StringIO()):
                with self.assertRaises(ValueError):
                    manage("setup", self.root)
            self.assertEqual(self.target.read_bytes(), b"manual 080")
            self.assertTrue(path.is_file())
            self.assertFalse((self.vault / "setup.lock").exists())
            path.unlink()

    def test_manager_appearing_during_interrupted_upgrade(self):
        self.manual_copy()
        marker = self.root / ".VIPER-VISE-store.TOML"
        for after in (False, True):
            self.interrupt("upgrade-manual", after=after)
            before = (self.target.read_bytes(), self.receipt.read_bytes())
            marker.touch()
            for action in ("upgrade-manual", "install", "remove", "rollback"):
                self.assertIn("VIper store", self.invoke(action, False))
                self.assertEqual(before, (self.target.read_bytes(), self.receipt.read_bytes()))
            marker.unlink()
        self.invoke("upgrade-manual")
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"manual 080")

    def test_rc1_label_and_rollback(self):
        release = b"RC1 fixture"
        self.script.write_text(self.script.read_text().replace(
            runpy.run_path(str(self.script))["MANUAL_RC1"], digest(release)))
        self.target.write_bytes(release)
        self.assertIn("1.0.0-rc.1 (prerelease)", self.invoke("status"))
        self.invoke("install", False)
        self.assertIn("prerelease", self.guide(f'{self.root}\nupgrade-manual\nyes\n'))
        self.assertEqual(self.target.read_bytes(), b"one")
        self.assertIn("1.0.0-rc.1 (prerelease)", self.invoke("status"))
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), release)
        self.assertIn("1.0.0-rc.1 (prerelease)", self.invoke("status"))

    def test_resume_needs_intact_original(self):
        self.manual_copy()
        self.interrupt("upgrade-manual")
        before = self.receipt.read_bytes()
        (self.vault / (digest(b"manual 080") + ".bak")).write_bytes(b"changed")
        for action in ("status", "install", "upgrade-manual", "rollback"):
            self.assertIn("Backup checksum mismatch", self.invoke(action, False))
            self.assertEqual(self.receipt.read_bytes(), before)
            self.assertEqual(self.target.read_bytes(), b"one")

    def test_interrupted_manual_upgrade_preserves_first_backup(self):
        self.manual_copy()
        for after in (False, True):
            self.interrupt("upgrade-manual", after=after)
            self.assertIn("Interrupted install", self.invoke("status"))
        self.invoke("upgrade-manual")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"manual 080")

    def test_corruption(self):
        self.payload.write_bytes(b"bad")
        self.invoke("install", False)
        self.assertFalse(self.target.exists())
        self.package(b"one")
        self.invoke("install")
        self.package(b"two")
        self.invoke("install")
        (self.vault / (digest(b"one") + ".bak")).write_bytes(b"bad")
        self.invoke("rollback", False)
        self.receipt.write_text('{"installed":null,"previous":"../other"}')
        self.invoke("remove", False)
        self.assertEqual(self.target.read_bytes(), b"two")

    def test_interruption_before_and_after_swap(self):
        self.invoke("install")
        self.package(b"two")
        pending = dict(installed=digest(b"one"), previous=None, pending=digest(b"two"))
        self.receipt.write_text(json.dumps(pending))
        self.invoke("install")
        self.receipt.write_text(json.dumps(pending))
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")

    def interrupt(self, action, after=True):
        # Kill the actual installer process at an atomic file operation. The
        # receipt is renamed twice, on either side of the plugin change.
        hook = """
import os, runpy, sys
from pathlib import Path
script, action, root, stage = sys.argv[1:]
target = Path(root) / 'plugins/ifruit-companion.asi'
receipt = Path(root) / '.ifruit-companion/receipt.json'
count = 0
def interrupt(event, args):
    global count
    if event == 'os.rename' and Path(args[1]) == receipt:
        count += 1
        if count == 2 and stage == 'after':
            os._exit(81)
    if stage == 'before' and count == 1:
        if ((event == 'os.rename' and Path(args[1]) == target)
                or (event == 'os.remove' and Path(args[0]) == target)):
            os._exit(81)
sys.addaudithook(interrupt)
sys.argv = [script, action, root]
runpy.run_path(script, run_name='__main__')
"""
        result = subprocess.run([sys.executable, "-c", hook, self.script, action, self.root,
                                 "after" if after else "before"], text=True, capture_output=True)
        self.assertEqual(result.returncode, 81, result.stderr)
        self.assertIn("pending", json.loads(self.receipt.read_text()))

    def test_retry_after_restoration_does_not_reinstall_upgrade(self):
        self.invoke("install")
        self.package(b"two")
        self.invoke("install")
        self.interrupt("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.assertNotIn("pending", json.loads(self.receipt.read_text()))
        self.invoke("rollback", False)
        self.assertEqual(self.target.read_bytes(), b"one")
        self.invoke("install")
        self.assertEqual(self.target.read_bytes(), b"two")

    def test_legacy_interrupted_rollback(self):
        self.invoke("install")
        self.package(b"two")
        self.invoke("install")
        self.invoke("rollback")
        self.receipt.write_text(json.dumps(dict(installed=digest(b"two"),
                                                previous=digest(b"one"), pending=digest(b"one"))))
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_retries_complete_receipt_before_and_after_file_change(self):
        for after in [False, True]:
            for action, expected in [("install", b"one"), ("remove", None),
                                     ("rollback", b"one"), ("remove", None)]:
                self.interrupt(action, after)
                raw = self.receipt.read_bytes()
                self.assertIn("Interrupted " + action, self.invoke("status"))
                self.assertEqual(self.receipt.read_bytes(), raw)
                self.invoke(action)
                self.assertNotIn("pending", json.loads(self.receipt.read_text()))
                self.assertEqual(self.target.read_bytes() if self.target.exists() else None, expected)

    def test_status_verifies_available_rollback(self):
        self.invoke("install")
        self.package(b"two")
        self.invoke("install")
        backup = self.vault / (digest(b"one") + ".bak")
        backup.write_bytes(b"bad")
        raw = self.receipt.read_bytes()
        self.assertIn("Backup checksum mismatch", self.invoke("status", False))
        self.assertEqual(self.receipt.read_bytes(), raw)
        self.assertEqual(self.target.read_bytes(), b"two")

    def guide(self, answers, success=True):
        result = subprocess.run([sys.executable, self.script], input=answers, text=True,
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        return result.stdout + result.stderr

    def test_guided_setup_and_cancel(self):
        path = f'"{self.root}"\n'
        for choice in ["", "\n", "install\n", "install\nno\n"]:
            self.guide(path + choice)
            self.assertFalse(self.vault.exists())
        self.guide(path + "install\nyes\n")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.package(b"two")
        self.guide(path + "install\nyes\n")
        self.assertEqual(self.target.read_bytes(), b"two")
        self.guide(path + "rollback\nyes\n")
        self.assertEqual(self.target.read_bytes(), b"one")
        self.guide(path + "remove\nyes\n")
        self.assertFalse(self.target.exists())
        self.guide(path + "rollback\nyes\n")
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_matching_external_plugin_is_read_only(self):
        self.target.write_bytes(self.payload.read_bytes())
        self.log("iFruit host: vodka.exe", "loaded plugin 'ifruit-companion.asi'",
                 "Android tile registered")
        for manager in (False, True):
            if manager:
                (self.root / ".viper-vise-store.toml").write_text("unchanged")
            with self.subTest(manager=manager):
                for report in (self.invoke("status"), self.guide(f"{self.root}\nremove\nyes\n")):
                    self.assertIn("matches this package", report)
                    self.assertIn("mod manager", report)
                    self.assertIn("Android tile registered", report)
                    self.assertNotIn("Managed SHA-256:", report)
                    self.assertNotIn("Remove the managed plugin", report)
                for action in ("install", "upgrade-manual", "rollback", "remove"):
                    self.assertIn("mod manager", self.invoke(action, False))
                self.assertFalse(self.vault.exists())
                self.assertEqual(self.target.read_bytes(), b"one")
        self.assertEqual((self.root / ".viper-vise-store.toml").read_text(), "unchanged")

    def test_matching_external_plugin_still_checks_package_and_receipt(self):
        self.target.write_bytes(self.payload.read_bytes())
        self.payload.write_bytes(b"other")
        self.assertIn("Package mismatch", self.invoke("status", False))
        self.payload.write_bytes(b"one")
        self.vault.mkdir()
        self.receipt.write_text(json.dumps(dict(installed=digest(b"old"), previous=None)))
        self.assertIn("changed outside", self.invoke("status", False))
        self.assertEqual(self.target.read_bytes(), b"one")

    def test_guided_unmanaged(self):
        self.target.write_bytes(b"other phone plugin")
        self.assertIn("Unmanaged", self.guide(f"{self.root}\ninstall\nyes\n", False))
        self.assertEqual(self.target.read_bytes(), b"other phone plugin")
        self.assertFalse(self.vault.exists())

    def test_guide_rechecks_conflicts_after_confirmation(self):
        manage = runpy.run_path(str(self.script))["manage"]
        answers = iter(["install", "yes"])

        def prompt(_):
            value = next(answers)
            if value == "yes":
                (self.plugins / "phone2d.asi").write_bytes(b"other")
            return value

        with patch("builtins.input", prompt), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, "conflicting"):
                manage("setup", self.root)
        self.assertFalse(self.target.exists())
        self.assertFalse(self.vault.exists())

    def test_guide_handles_completed_undo(self):
        self.invoke("install")
        self.package(b"two")
        self.invoke("install")
        self.interrupt("rollback")
        output = self.guide(f"{self.root}\nrollback\nyes\n")
        self.assertIn("Only the receipt", output)
        self.assertEqual(self.target.read_bytes(), b"one")
        self.assertNotIn("pending", json.loads(self.receipt.read_text()))

    def test_mismatched_pending_action(self):
        self.invoke("install")
        for action, dest in [("remove", digest(b"two")), ("rollback", digest(b"two")),
                             ("install", None), ("other", None)]:
            self.receipt.write_text(json.dumps(dict(installed=digest(b"one"), previous=None,
                                                    pending=dest, operation=action)))
            self.assertIn("Invalid pending", self.invoke("remove", False))
            self.assertEqual(self.target.read_bytes(), b"one")

    def test_redirected_output_cannot_report_failure_after_a_successful_install(self):
        self.root = self.root.rename(self.base / "Тест игры")
        self.plugins = self.root / "plugins"
        env = dict(os.environ, PYTHONIOENCODING="ascii:strict")
        for action in ("install", "remove", "rollback"):
            result = subprocess.run([sys.executable, self.script, action, self.root],
                                    capture_output=True, env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(f"Verified {action}".encode(), result.stdout)
        self.assertEqual((self.root / "plugins" / self.target.name).read_bytes(), b"one")

    def test_mixed_case_runner_and_existing_installation(self):
        self.invoke("install")
        target = self.target.rename(self.plugins / "IFRUIT-Companion.ASI")
        self.plugins = self.plugins.rename(self.root / "Plugins")
        target = self.plugins / target.name
        self.receipt.rename(self.vault / "Receipt.json")
        self.vault.rename(self.root / ".IFruit-Companion")
        (self.root / "profiles").rename(self.root / "Profiles")
        self.bundle.rename(self.root / "VISE-Bundle.JSON")
        (self.root / "SDL3.dll").rename(self.root / "sdl3.DLL")
        (self.root / "vodka.exe").rename(self.root / "Vodka.EXE")
        self.assertIn("matches this package", self.invoke("status"))
        self.package(b"two")
        self.guide(f'"{self.root}"\ninstall\nyes\n')
        self.assertEqual(target.read_bytes(), b"two")
        self.invoke("rollback")
        self.assertEqual(target.read_bytes(), b"one")
        self.invoke("remove")
        self.assertFalse(target.exists())
        self.invoke("rollback")
        self.assertEqual((target.parent / self.target.name).read_bytes(), b"one")

    def test_mixed_case_conflicts_and_unsupported_runner(self):
        for name in ("Scripts", "MODS"):
            folder = self.root / name
            folder.mkdir()
            file = folder / "iFruit_companion_helper.luau"
            file.write_bytes(b"untouched")
            self.assertIn("conflicting", self.invoke("status", False))
            self.assertIn("conflicting", self.invoke("install", False))
            self.assertEqual(file.read_bytes(), b"untouched")
            file.unlink()
        (self.root / "VIctory.EXE").write_bytes(PE)
        self.assertIn("Unsupported", self.invoke("install", False))
        self.assertFalse(self.target.exists())
        self.assertFalse(self.vault.exists())

    def test_ambiguous_windows_names_block_changes(self):
        if (self.root / "PLUGINS").exists():
            self.skipTest("This filesystem cannot hold case aliases")
        self.invoke("install")
        self.package(b"two")
        for original in (self.plugins, self.target, self.receipt, self.vault,
                         self.root / "vodka.exe", self.root / "profiles"):
            twin = original.with_name(original.name.upper())
            if original.is_dir():
                twin.mkdir()
            else:
                twin.write_bytes(original.read_bytes())
            self.assertIn("Ambiguous", self.invoke("install", False))
            self.assertEqual(self.target.read_bytes(), b"one")
            if twin.is_dir():
                twin.rmdir()
            else:
                twin.unlink()

    def test_guided_case_change_does_not_install_a_second_plugin(self):
        if (self.root / "PLUGINS").exists():
            self.skipTest("This filesystem cannot hold case aliases")
        manage = runpy.run_path(str(self.script))["manage"]
        answers = iter(["install", "yes"])
        foreign = self.plugins / "IFRUIT-COMPANION.ASI"

        def prompt(_):
            value = next(answers)
            if value == "yes":
                foreign.write_bytes(b"manual")
            return value

        with patch("builtins.input", prompt), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(ValueError):
                manage("setup", self.root)
        self.assertEqual(foreign.read_bytes(), b"manual")
        self.assertFalse(self.target.exists())
        self.assertFalse(self.vault.exists())

    def test_runner_scope(self):
        (self.root / "vodka.exe").rename(self.root / "victory.exe")
        self.assertIn("Unsupported", self.invoke("install", False))
        self.assertFalse(self.vault.exists())
        (self.root / "victory.exe").rename(self.root / "victory-amd.exe")
        self.assertIn("Experimental", self.invoke("install"))
        (self.root / "vodka.exe").write_bytes(PE)
        self.invoke("install", False)
        self.invoke("remove")

    def test_preflight(self):
        for name in ("Phone2D.asi", "ifruit-thirdperson.asi", "IFRUIT-COMPANION.ASI",
                     "ifruit_companion_helper.luau"):
            conflict = self.plugins / name
            conflict.touch()
            self.invoke("install", False)
            conflict.unlink()
        self.bundle.write_text(self.bundle.read_text().replace("0.9.8", "0.7.1"))
        self.invoke("install", False)
        self.bundle.write_text(self.bundle.read_text().replace("0.7.1", "0.9.8"))
        (self.root / "SDL3.dll").write_bytes(b"MZ")
        self.invoke("install", False)
        self.assertFalse(self.target.exists())

    def test_wrong_retail_image(self):
        profile = self.root / "profiles/1.0.2.1.json"
        profile.write_text(profile.read_text().replace("0x6AF783D4", "0x12345678"))
        self.assertIn("retail image", self.invoke("install", False))
        self.assertFalse(self.vault.exists())

    def test_link_refusal(self):
        self.target.symlink_to(self.payload)
        self.invoke("install", False)
        self.target.unlink()
        self.vault.symlink_to(self.base, target_is_directory=True)
        self.invoke("install", False)
        self.assertFalse(self.target.exists())

    def _standalone_root(self, exe="vodka.exe"):
        root = self.base / ("standalone-" + exe)
        root.mkdir(exist_ok=True)
        (root / exe).write_bytes(PE)
        return root

    def _invoke_path(self, action, target_root, success=True, extra=()):
        result = subprocess.run([sys.executable, self.script, *extra, action, target_root],
                                text=True, capture_output=True)
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr + result.stdout)
        self.assertNotIn("Traceback", result.stderr)
        return result.stdout if success else result.stderr

    def test_standalone_lifecycle_all_runners(self):
        for exe in ("vodka.exe", "victory-amd.exe", "suspect-native.exe"):
            root = self._standalone_root(exe)
            dll = root / "version.dll"
            self.package(b"standalone-v1")
            out = self._invoke_path("install", root)
            self.assertIn("WINEDLLOVERRIDES", out)
            self.assertEqual(dll.read_bytes(), b"standalone-v1")
            receipt = json.loads((root / ".ifruit-companion" / "receipt.json").read_text())
            self.assertEqual(receipt["mode"], "standalone")
            status = self._invoke_path("status", root)
            self.assertIn("matches this package", status)
            self.assertIn("Standalone mode (version.dll)", status)
            # Upgrade
            self.package(b"standalone-v2")
            self._invoke_path("install", root)
            self.assertEqual(dll.read_bytes(), b"standalone-v2")
            # Rollback
            self._invoke_path("rollback", root)
            self.assertEqual(dll.read_bytes(), b"standalone-v1")
            # Remove
            self._invoke_path("remove", root)
            self.assertFalse(dll.exists())

    def test_standalone_refusals_and_vise_coexistence(self):
        # Refuse foreign version.dll without receipt.
        root = self._standalone_root("vodka.exe")
        (root / "version.dll").write_bytes(b"foreign")
        self.assertIn("Unmanaged version.dll", self._invoke_path("install", root, False))
        self.assertEqual((root / "version.dll").read_bytes(), b"foreign")
        (root / "version.dll").unlink()
        # Refuse VISE-only script adapters in standalone mode.
        self.assertIn("require VISE", self._invoke_path("enable-apps", root, False))
        # Refuse victory.exe (VIvidia).
        vividia = self._standalone_root("victory.exe")
        self.assertIn("Unsupported victory.exe", self._invoke_path("install", vividia, False, ("--standalone",)))
        # Refuse --standalone when VISE is present.
        self.assertIn("VISE detected", self._invoke_path("install", self.root, False, ("--standalone",)))
        self.assertFalse((self.root / "version.dll").exists())

    def test_standalone_suspect_native_subdir(self):
        root = self._standalone_root("suspect-native.exe")
        native = root / "native"
        native.mkdir()
        (native / "suspect-native.exe").write_bytes(PE)
        self.package(b"suspect-v1")
        out = self._invoke_path("install", root)
        self.assertIn("WINEDLLOVERRIDES", out)
        self.assertFalse((root / "version.dll").exists())
        dll = native / "version.dll"
        self.assertEqual(dll.read_bytes(), b"suspect-v1")
        receipt = json.loads((root / ".ifruit-companion" / "receipt.json").read_text())
        self.assertEqual(receipt["mode"], "standalone")
        log = native / "ifruit-companion-standalone.log"
        log.write_text("iFruit host: suspect-native.exe\n"
                       "verified 16/16 retail 1.0.2.1 natives\n"
                       "iFruit 1.1.1 ready (standalone)\n")
        diag = self._invoke_path("diagnose", root)
        self.assertIn(str(log), diag)
        self.assertIn("Standalone runtime ready.", diag)
        self.package(b"suspect-v2")
        self._invoke_path("install", root)
        self.assertEqual(dll.read_bytes(), b"suspect-v2")
        self._invoke_path("rollback", root)
        self.assertEqual(dll.read_bytes(), b"suspect-v1")
        self._invoke_path("remove", root)
        self.assertFalse(dll.exists())


if __name__ == "__main__":
    unittest.main()
