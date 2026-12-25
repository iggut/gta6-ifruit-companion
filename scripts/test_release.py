"""Exercise release gates in an isolated copy of the versioned inputs."""

import contextlib
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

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

    def test_missing_and_stale_packages(self):
        with self.assertRaisesRegex(SystemExit, "Missing"):
            release.verify()
        for name in release.ASSETS:
            Path(name).write_bytes(b"changed")
        Path("SHA256SUMS.txt").write_text("")
        with self.assertRaisesRegex(SystemExit, "checksum"):
            release.verify()


if __name__ == "__main__":
    unittest.main()
