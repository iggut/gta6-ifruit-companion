#!/usr/bin/env python3
"""Test a packaged VISE installer against the original VISE release archives."""
import argparse
from pathlib import Path
import unittest
from zipfile import ZipFile

import installer

# Full VISE ZIP digests from the aVIary 0.8.0 listing and GitHub release assets.
RELEASES = {
    "e033e49bae05a108eb596ca178d742a21831700a20cb88ef01c364c5eaa0975b": "1.0.0-rc.1",
    "3b5d1f3f2361c4d83a54ad8a390011514618888068ecaf825d7b61ec8e214053": "0.8.0",
    "cf0739d97970b4ba6006a7f8260bcda6dba14c97773ba5cfdece5bd5e364fd4b": "0.9.0",
}
PLUGIN = "plugins/ifruit-companion.asi"


class ArchiveUpgrade(installer.Installer):
    def __init__(self, previous, package):
        super().__init__("runTest")
        self.previous = previous
        self.archive = package

    def runTest(self):
        checksum = installer.digest(self.previous.read_bytes())
        self.assertIn(checksum, RELEASES, "Unknown VISE ZIP. Supply the unmodified release archive.")
        version = RELEASES[checksum]
        with ZipFile(self.previous) as old, ZipFile(self.archive) as new:
            self.assertEqual(new.namelist().count(PLUGIN), 1)
            self.assertEqual(new.namelist().count("install.py"), 1)
            previous = old.read(PLUGIN)
            payload = new.read(PLUGIN)
            self.assertNotEqual(payload, previous)
            # Run only the local source with both package checksums filled in.
            apk = (installer.SOURCE.parents[2] /
                   "pengvin/ifruit-companion/native/assets/iFruitCompanion.apk").read_bytes()
            self.assertTrue(apk in payload, "Plugin does not contain the pinned APK")
            source = installer.SOURCE.read_bytes().replace(
                b"@ASI_SHA256@", installer.digest(payload).encode("ascii")
            ).replace(b"@APK_SHA256@", installer.digest(apk).encode("ascii"))
            self.assertEqual(new.read("install.py"), source)
            self.script.write_bytes(source)
            self.payload.write_bytes(payload)
        # A mod manager may have already installed just the ASI.
        self.target.write_bytes(payload)
        self.assertIn("matches this package", self.invoke("status"))
        self.assertIn("mod manager", self.guide(f'"{self.root}"\nremove\nyes\n'))
        self.invoke("remove", False)
        self.assertEqual(self.target.read_bytes(), payload)
        self.assertFalse(self.vault.exists())

        self.target.write_bytes(previous)
        status = self.invoke("status")
        self.assertIn(f"Unmanaged {version}", status)
        if version == "1.0.0-rc.1":
            self.assertIn("prerelease", status)
        self.assertIn("No files changed", self.guide(f'"{self.root}"\nupgrade-manual\nno\n'))
        self.assertEqual(self.target.read_bytes(), previous)
        self.assertFalse(self.vault.exists())
        marker = self.root / ".viper-vise-store.toml"
        marker.touch()
        self.invoke("upgrade-manual", False)
        marker.unlink()
        self.assertEqual(self.target.read_bytes(), previous)
        self.target.write_bytes(previous + b"modified")
        self.invoke("upgrade-manual", False)
        self.assertEqual(self.target.read_bytes(), previous + b"modified")
        self.target.write_bytes(previous)
        self.invoke("install", False)
        self.assertFalse(self.vault.exists())
        self.guide(f'"{self.root}"\nupgrade-manual\nyes\n')
        self.assertEqual(self.target.read_bytes(), payload)
        self.assertEqual((self.vault / (installer.digest(previous) + ".bak")).read_bytes(), previous)
        self.invoke("rollback")
        self.assertEqual(self.target.read_bytes(), previous)
        self.invoke("rollback", False)
        self.assertEqual(self.target.read_bytes(), previous)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path, help="Original v0.8.0, v0.9.0 or v1.0.0-rc.1 VISE ZIP")
    parser.add_argument("package", type=Path, help="VISE ZIP built from this checkout")
    args = parser.parse_args()
    result = unittest.TextTestRunner().run(ArchiveUpgrade(args.previous, args.package))
    raise SystemExit(0 if result.wasSuccessful() else 1)
