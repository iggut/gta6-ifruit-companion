"""Exercise PengVIn installs entirely under a disposable mods directory."""

import contextlib
import fcntl
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import install


class Installer(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.dict(os.environ, XDG_CONFIG_HOME=str(self.root / "config")))
        self.mods = self.root / "A Profile" / "mods"
        self.private = self.mods / ".pengvin"
        self.private.mkdir(parents=True)
        self.target = self.mods / install.MOD
        self.vault = self.private / "ifruit-installer"
        self.settings = self.private / "state.toml"
        self.settings.write_text('[enabled]\nother = true\n')
        self.sentinels = [self.private / "data/ifruit-companion/companion.json",
                          self.mods / "other/mod.toml", self.root / "saves/slot.sav",
                          self.private / "settings/ifruit-companion.toml"]
        for p in self.sentinels:
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(b"unchanged")
        self.one = self.package("one")
        self.two = self.package("two")
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def tearDown(self):
        for p in self.sentinels:
            self.assertEqual(p.read_bytes(), b"unchanged")

    def package(self, tag):
        pkg = self.root / tag / install.MOD
        (pkg / "sdk").mkdir(parents=True)
        (pkg / "sdk" / tag).write_text(tag)
        shutil.copy(install.__file__, pkg)
        shutil.copy(Path(install.__file__).with_name("mod.toml"), pkg)
        (pkg / install.LIBRARY).write_bytes(b"\x7fELF\x02\x01" + bytes(10) + b"\x03\x00\x3e\x00" + tag.encode())
        (pkg / install.MANIFEST).write_bytes(install.listing(pkg))
        return pkg

    def do(self, action, pkg=None):
        install.manage(action, self.mods, pkg or self.one)

    def cli(self, *args, answers="", code=0):
        result = subprocess.run([sys.executable, self.one / "install.py", *args, "--mods", self.mods],
                                input=answers, text=True, capture_output=True)
        self.assertEqual(result.returncode, code, result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        return result.stdout + result.stderr

    def test_guide_and_read_only_status(self):
        self.assertIn("absent", self.cli("status"))
        self.cli(answers="1\nno\n")
        self.assertFalse(self.vault.exists())
        self.assertFalse(self.target.exists())
        self.cli(answers="1\nyes\n")
        self.assertIn("Already installed", self.cli("install"))
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))
        self.assertEqual(list(self.vault.iterdir()), [self.vault / install.RECEIPT])
        self.assertIn("Already installed", self.cli("status"))
        self.assertIn("unavailable", self.cli("rollback", code=1))
        self.assertEqual(self.settings.read_text(), '[enabled]\nother = true\n')

    def test_duplicate_invocation(self):
        fd = os.open(self.mods, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            self.assertIn("in progress", self.cli("install", code=1))
        finally:
            os.close(fd)

    def test_rollback_removal_and_restore(self):
        self.do("install")
        self.do("install", self.two)
        self.assertFalse((self.target / "sdk/one").exists())
        self.assertTrue((self.target / "sdk/two").exists())
        self.assertIn("Verified rollback", self.cli("status"))
        self.do("rollback")
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))
        with self.assertRaises(ValueError):
            self.do("rollback")
        self.settings.write_text("[enabled]\nifruit-companion = true\n")
        with self.assertRaisesRegex(ValueError, "Disable"):
            self.do("remove")
        self.settings.write_text("[enabled]\nifruit-companion = false\n")
        self.do("remove")
        self.assertFalse(self.target.exists())
        self.do("rollback")
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))

    def test_interrupted_switches(self):
        for action, pkg, expected in [
                ("install", self.one, self.one), ("install", self.two, self.two),
                ("rollback", self.two, self.one), ("remove", self.one, None),
                ("rollback", self.two, self.one)]:
            with self.subTest(action=action, build=pkg.parent.name):
                before = install.inspect(self.target)
                with patch.object(install, "move", side_effect=OSError("pending")):
                    with self.assertRaisesRegex(OSError, "pending"):
                        self.do(action, pkg)
                self.assertEqual(install.inspect(self.target), before)
                self.assertIn("(prepared)", self.cli("status"))
                with self.assertRaisesRegex(ValueError, "unavailable"):
                    self.do("install")
                with patch.object(install, "save", side_effect=OSError("switched")):
                    with self.assertRaisesRegex(OSError, "switched"):
                        self.do("resume")
                self.assertIn("(switched)", self.cli("status"))
                self.cli(answers="1\nyes\n")
                self.assertEqual(install.inspect(self.target), install.inspect(expected) if expected else None)
                self.assertIsNone(install.read(self.vault)["pending"])

    def test_manual_and_catalog_installs(self):
        self.target.mkdir()
        for marker in ("mod.toml", ".pengvin-browser.json"):
            (self.target / marker).write_text("existing")
            for action in ("install", "rollback", "remove"):
                with self.assertRaises(ValueError):
                    self.do(action)
            self.assertEqual((self.target / marker).read_text(), "existing")
        self.assertFalse(self.vault.exists())

    def test_links_and_extra_content(self):
        self.target.symlink_to(self.one)
        with self.assertRaises(ValueError):
            self.do("install")
        self.target.unlink()
        self.do("install")
        extra = self.target / "local"
        for make in (lambda: extra.symlink_to(self.settings),
                     lambda: os.link(self.settings, extra),
                     lambda: extra.write_text("mine")):
            make()
            with self.assertRaises(ValueError):
                self.do("install", self.two)
            with self.assertRaises(ValueError):
                self.do("remove")
            self.assertTrue(extra.exists())
            extra.unlink()
        (self.target / "sdk/one").write_text("edit")
        with self.assertRaises(ValueError):
            self.do("install", self.two)
        self.assertEqual((self.target / "sdk/one").read_text(), "edit")

    def test_preserve_build_on_failed_upgrade(self):
        self.do("install")
        with patch.object(install.shutil, "copytree", side_effect=OSError("disk full")):
            with self.assertRaises(OSError):
                self.do("install", self.two)
        (self.two / install.LIBRARY).write_bytes(b"truncated")
        with self.assertRaises(ValueError):
            self.do("install", self.two)
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))

    def test_upgrade_previous_archive_and_restore(self):
        (self.two / install.MANIFEST).unlink()
        (self.two / "install.py").unlink()
        previous = self.root / "previous.tar.gz"
        with tarfile.open(previous, "w:gz") as archive:
            archive.add(self.two, arcname=install.MOD)
        shutil.copytree(self.two, self.target)
        self.assertIn("--previous", self.cli("install", code=1))
        marker = self.target / ".pengvin-browser.json"
        marker.touch()
        self.assertIn("launcher", self.cli("install", "--previous", previous, code=1))
        marker.unlink()
        (self.target / "sdk/two").write_text("extra edits")
        self.cli("install", "--previous", previous, code=1)
        self.assertFalse(self.vault.exists())
        (self.target / "sdk/two").write_text("two")
        self.cli("status", "--previous", previous)
        self.assertFalse(self.vault.exists())
        self.cli("install", "--previous", previous)
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))
        self.cli("rollback")
        self.assertEqual(install.listing(self.target), install.listing(self.two))
        self.assertFalse((self.target / install.MANIFEST).exists())
        self.cli("install")

    def test_manual_archive_with_manifest(self):
        previous = self.root / "manual.tar.gz"
        with tarfile.open(previous, "w:gz") as archive:
            archive.add(self.two, arcname=install.MOD)
        shutil.copytree(self.two, self.target)
        self.cli("install", code=1)
        marker = self.target / ".pengvin-browser.json"
        marker.touch()
        self.assertIn("launcher", self.cli("install", "--previous", previous, code=1))
        marker.unlink()
        # A locally regenerated inventory must still match the original archive.
        (self.target / "sdk/two").write_text("modified")
        (self.target / install.MANIFEST).write_bytes(install.listing(self.target))
        self.cli("install", "--previous", previous, code=1)
        self.assertFalse(self.vault.exists())
        (self.target / "sdk/two").write_text("two")
        (self.target / install.MANIFEST).write_bytes(install.listing(self.target))
        self.cli("status", "--previous", previous)
        self.assertFalse(self.vault.exists())
        self.cli("install", "--previous", previous)
        self.cli("install", "--previous", previous, code=1)
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))
        self.cli("rollback")
        self.assertEqual(install.inspect(self.target), install.inspect(self.two))

    def test_previous_manifest_must_match_archived_files(self):
        previous = self.root / "manual.tar.gz"
        (self.two / "sdk/two").write_text("changed after packaging")
        with tarfile.open(previous, "w:gz") as archive:
            archive.add(self.two, arcname=install.MOD)
        with self.assertRaisesRegex(ValueError, "manifest"):
            install.previous_build(previous)
        (self.two / install.MANIFEST).write_bytes(install.listing(self.two))
        with tarfile.open(previous, "w:gz") as archive:
            archive.add(self.two, arcname=install.MOD)
            archive.add(self.two / install.MANIFEST, arcname=install.MOD + "/" + install.MANIFEST)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            install.previous_build(previous)

    def test_pengvin_mapped_copy_after_unlink(self):
        self.do("install")
        proc = self.root / "proc"
        game = proc / "345"
        game.mkdir(parents=True)
        (game / "comm").write_bytes(b"pengvin\n")
        mapped = self.target / ".pengvin-mod-libpengvin_ifruit_companion-AB2qzU"
        (game / "maps").write_text(f"1000-2000 r--p 00000000 00:21 123  {mapped} (deleted)\n")
        with patch.object(install.shutil, "which", return_value=None):
            install.check_idle(self.root / "other" / install.MOD, proc)
            with self.assertRaisesRegex(ValueError, "in use"):
                install.check_idle(self.target, proc)
            (game / "maps").unlink()
            install.check_idle(self.target, proc)

    def test_helper_and_busy_library(self):
        self.do("install")
        service = self.root / "config/systemd/user/ifruit-pengvin-renderer.service"
        service.parent.mkdir(parents=True)
        service.write_text(str(self.target / "renderer.py"))
        self.assertIn("renderer", self.cli("remove", code=1))
        if shutil.which("fuser"):
            with (self.target / install.LIBRARY).open("rb"):
                self.assertIn("in use", self.cli("remove", code=1))
        self.assertEqual(install.inspect(self.target), install.inspect(self.one))

    def test_damaged_backup_and_receipt(self):
        self.do("install")
        self.do("install", self.two)
        record = install.read(self.vault)
        slot = self.vault / record["backup"]["slot"]
        (slot / install.LIBRARY).unlink()
        with self.assertRaises(ValueError):
            self.do("rollback")
        record["backup"]["slot"] = "../unrelated"
        (self.vault / install.RECEIPT).write_text(json.dumps(record))
        with self.assertRaises(ValueError):
            self.do("rollback")
        self.assertEqual(install.inspect(self.target), install.inspect(self.two))


if __name__ == "__main__":
    unittest.main()
