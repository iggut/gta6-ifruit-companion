"""Exercise Phone Maps output safety without requiring a game or a network."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sdk"))
import build_phone_maps as builder


class PhoneMapsBuild(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.repo = self.root / "checkout"
        self.out = self.root / "phone-maps"
        self.repo.mkdir()
        self.git("init", "-q")
        (self.repo / "mod.toml").write_text('version = "other"')
        self.git("add", "mod.toml")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo).decode().strip()

    def test_never_replace_an_install_or_write_into_sources(self):
        self.out.mkdir()
        sentinel = self.out / "settings"
        sentinel.write_text("preserved")
        linked = self.root / "alias"
        linked.symlink_to(self.out, target_is_directory=True)
        for path in (self.out, linked / "mod", self.repo / "mod"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                builder.build(self.repo, path)
        self.assertEqual(sentinel.read_text(), "preserved")
        self.assertEqual(list(self.out.iterdir()), [sentinel])
        self.assertFalse((self.repo / "mod").exists())

    def test_unknown_repo_and_different_manifest_do_not_build(self):
        with self.assertRaisesRegex(ValueError, "lacks commit"):
            builder.build(self.repo, self.out)
        # Even with a commit supplied by the fixture, the blob pins must match.
        with patch.object(builder, "COMMIT", self.git("rev-parse", "HEAD")):
            with self.assertRaisesRegex(ValueError, "Unexpected catalog object"):
                builder.build(self.repo, self.out)
        self.assertFalse(self.out.exists())
        self.assertEqual(self.git("status", "--porcelain"), "")
