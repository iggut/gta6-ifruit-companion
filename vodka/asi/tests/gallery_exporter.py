#!/usr/bin/env python3
"""Exercise the optional Proton link only inside disposable prefixes."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "gallery_exporter.py"


@unittest.skipUnless(sys.platform.startswith("linux"), "Proton only")
class GalleryExporter(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.prefix = Path(tmp.name) / "Proton Test" / "pfx"
        data = self.prefix / "drive_c/users/steamuser/AppData"
        self.roaming = data / "Roaming"
        self.roaming.mkdir(parents=True)
        self.source = data / "Local/larp/data/7952987A/storage"
        self.source.mkdir(parents=True)
        self.photo = self.source / "GA811_1"
        self.photo.write_bytes(b"keep")
        self.link = self.roaming / "iFruitCompanionGallery/data/7952987A/storage"
        (self.prefix / "user.reg").touch()

    def command(self, action, success=True):
        result = subprocess.run([sys.executable, SCRIPT, action, self.prefix], capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertEqual(self.photo.read_bytes(), b"keep")
        return result.stdout

    def test_lifecycle(self):
        self.assertIn("disabled", self.command("status"))
        self.assertFalse(list(self.roaming.iterdir()))
        self.command("enable")
        self.assertFalse(os.path.isabs(os.readlink(self.link)))
        self.assertTrue(self.link.samefile(self.source))
        self.assertTrue((self.link / self.photo.name).samefile(self.photo))
        self.command("enable")
        self.assertIn("enabled", self.command("status"))
        self.command("disable")
        self.command("disable")
        self.assertFalse(list(self.roaming.iterdir()))

    def test_never_adopt_an_existing_folder(self):
        root = self.roaming / "iFruitCompanionGallery"
        root.mkdir()
        self.command("enable", False)
        self.command("disable", False)
        self.assertEqual(list(root.iterdir()), [])

    def test_reject_case_collision(self):
        (self.roaming / "ifruitcompaniongallery").mkdir()
        self.command("enable", False)
        self.assertEqual(len(list(self.roaming.iterdir())), 1)

    def test_refuse_redirected_parent(self):
        self.roaming.rmdir()
        self.roaming.symlink_to(self.source)
        self.command("enable", False)
        self.assertEqual(list(self.source.iterdir()), [self.photo])

    def test_preserve_replacement_and_foreign_files(self):
        self.command("enable")
        self.link.unlink()
        self.link.symlink_to(self.source.parent)
        self.command("disable", False)
        self.assertTrue(self.link.samefile(self.source.parent))
        self.link.unlink()
        self.link.symlink_to(os.path.relpath(self.source, self.link.parent))
        foreign = self.link.parent / "mine"
        foreign.write_bytes(b"mine")
        self.command("disable", False)
        self.assertEqual(foreign.read_bytes(), b"mine")
        self.assertTrue(self.link.is_symlink())

    def test_missing_storage_is_not_created(self):
        self.photo = self.photo.rename(self.source.parent / "moved")
        self.source.rmdir()
        self.command("enable", False)
        self.assertFalse(self.source.exists())
        self.assertFalse(list(self.roaming.iterdir()))

    def test_remove_when_storage_was_moved(self):
        self.command("enable")
        self.photo = self.photo.rename(self.source.parent / "moved")
        self.source.rmdir()
        self.command("disable")
        self.assertFalse(list(self.roaming.iterdir()))


if __name__ == "__main__":
    unittest.main()
