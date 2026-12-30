"""Exercise the offline Sunshine SDK with a local Git catalog and stub Cargo."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sdk"))
import build_sunshine as builder


class SunshineBuilder(unittest.TestCase):
    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
             "-c", "commit.gpgsign=false", *args], env=builder.git_env(), cwd=self.repo
        ).decode().strip()

    def pin(self):
        self.git("add", ".")
        self.git("commit", "-qm", "fixture")
        release = builder.RELEASES["0.17.2"]
        builder.RELEASES["0.17.2"] = release._replace(
            commit=self.git("rev-parse", "HEAD"),
            pinned={k: self.git("rev-parse", f"HEAD:{k}") for k in release.pinned})

    def pin_archive(self, version="0.17.2"):
        data = self.archive.read_bytes()
        builder.RELEASES[version] = builder.RELEASES[version]._replace(
            size=len(data), sha256=hashlib.sha256(data).hexdigest())

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.repo = self.root / "community"
        self.repo.mkdir()
        self.git("init", "-q")
        self.mod = self.repo / builder.MOD
        self.out = self.root / "new sunshine"
        self.sdk = self.root / "sdk"
        self.sdk.mkdir()
        (self.root / "LICENSE").write_text("GPL")
        (self.sdk / "ifruit_phone.rs").write_text("// receipt adapter")
        (self.sdk / "real-garages-vi-0.17.2.patch").write_text(
            "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-stock\n+touch\n")
        for key in ("SDK", "RELEASES"):
            mock = patch.object(builder, key, getattr(builder, key))
            mock.start()
            self.addCleanup(mock.stop)
        builder.SDK = self.sdk
        builder.RELEASES = builder.RELEASES.copy()
        for path in ("sdk/pengvin-mod/LICENSE", "vise-bridge/Cargo.toml", "Cargo.toml",
                     "rust-toolchain.toml", "unrelated"):
            file = self.repo / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(path)
        for path in (*builder.FILES, "Cargo.lock", "src/lib.rs", "src/fonts/selawk.ttf",
                     "tests/luau/run.sh", "scripts/real_garages_phone.luau",
                     "scripts/real_garages_phone/apps/sunshine/icon.png"):
            file = self.mod / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text("stock\n")
        (self.mod / "tests/luau/run.sh").chmod(0o755)
        self.pin()
        self.archive = self.root / "release.zip"
        with zipfile.ZipFile(self.archive, "w") as z:
            for name in ["core", *range(31)]:
                z.writestr(f"scripts/lib/real_garages_{name}.luau", str(name))
            z.writestr("scripts/real_garages_phone.luau", "wrong port")
            z.writestr("plugins/win.asi", "wrong platform")
            z.writestr("third_party/phone-kit/NOTICE.md", "notice")
        self.pin_archive()
        self.log = self.root / "commands"
        env = patch.dict(os.environ, PATH=str(self.root) + os.pathsep + os.environ["PATH"],
                         RGVI_PREVIEW=str(self.repo), STUB_LOG=str(self.log), STUB_FAIL="",
                         CARGO_TARGET_DIR=str(self.repo), CARGO_BUILD_BUILD_DIR=str(self.repo))
        env.start()
        self.addCleanup(env.stop)
        cargo = self.root / "cargo"
        cargo.write_text(f"#!{sys.executable}\n" + r"""
import os, sys
from pathlib import Path
args = sys.argv[1:]
with open(os.environ["STUB_LOG"], "a") as log:
    print(args[0], file=log)
assert args[1:] == ["--offline", "--locked", "--profile", "quick"]
assert os.environ["CARGO_NET_OFFLINE"] == "true" and os.environ["RUSTUP_AUTO_INSTALL"] == "0"
assert "RGVI_PREVIEW" not in os.environ and "CARGO_BUILD_BUILD_DIR" not in os.environ
assert Path(os.environ["CARGO_TARGET_DIR"]) == Path.cwd().parent / "target"
if Path("scripts/lib/real_garages_85.luau").exists():
    assert Path("src/ifruit_phone.rs").read_text() == "// receipt adapter"
else:
    assert not Path("src/ifruit_phone.rs").exists()
assert Path("src/lib.rs").read_text() == "touch\n" and Path("src/fonts/selawk.ttf").is_file()
assert Path("scripts/lib/real_garages_core.luau").read_text() == "core"
assert Path("../vise-bridge/Cargo.toml").is_file() and not Path("../unrelated").exists()
assert not os.access("tests/luau/run.sh", os.X_OK)
if args[0] == "test":
    sys.exit(1 if os.environ["STUB_FAIL"] == "test" else 0)
assert args[0] == "build"
target = Path(os.environ["CARGO_TARGET_DIR"]) / "quick"
target.mkdir(parents=True)
binary = target / "libreal_garages_vi.so"
binary.write_bytes(b"bad" if os.environ["STUB_FAIL"] == "elf" else b"\x7fELFfixture")
if os.environ["STUB_FAIL"] == "asset":
    Path("scripts/real_garages_phone/apps/sunshine/icon.png").unlink()
if os.environ["STUB_FAIL"] == "script":
    Path("scripts/real_garages_phone.luau").write_text("different")
""")
        cargo.chmod(0o700)

    def build(self):
        builder.build(self.repo, self.archive, self.out)

    def test_scoped_extraction_and_runtime_payload(self):
        (self.mod / "src/lib.rs").write_text("local edits")
        (self.mod / "scripts/private.luau").write_text("untracked")
        before = self.git("status", "--porcelain")
        self.build()
        self.assertEqual(before, self.git("status", "--porcelain"))
        self.assertEqual(self.log.read_text().splitlines(), ["test", "build"])
        self.assertEqual({f.name for f in self.out.iterdir()}, set(builder.FILES) | {
            "libreal_garages_vi.so", "scripts", "NOTICE-phone-kit.md",
            "LICENSE-pengvin-mod-MIT.txt", "LICENSE-GPL-3.0.txt"})
        self.assertEqual((self.out / "NOTICE-phone-kit.md").read_text(), "notice")
        self.assertEqual((self.out / "scripts/real_garages_phone.luau").read_text(), "stock\n")
        self.assertTrue((self.out / "scripts/real_garages_phone/apps/sunshine/icon.png").is_file())
        self.assertFalse((self.out / "scripts/private.luau").exists())
        self.assertEqual(len(list((self.out / "scripts/lib").iterdir())), 32)

    def test_020_archive_selects_matching_sources_and_patch_series(self):
        self.check_series("0.20.0", 87)

    def test_023_archive_replaces_only_version_specific_files(self):
        self.check_series("0.23.1", 92)

    def check_series(self, version, count):
        with zipfile.ZipFile(self.archive, "a") as z:
            for i in range(31, count - 1):
                z.writestr(f"scripts/lib/real_garages_{i}.luau", str(i))
        self.pin_archive(version)
        # Without the matching catalog snapshot, this must fail before Cargo.
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.log.exists())
        old = builder.RELEASES["0.17.2"]
        builder.RELEASES[version] = builder.RELEASES[version]._replace(
            commit=old.commit, pinned=old.pinned)
        (self.sdk / "real-garages-vi-0.17.2.patch").write_text(
            "--- a/port/entry.cpp\n+++ b/port/entry.cpp\n@@ -1 +1 @@\n-legacy\n+unused\n"
            "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-stock\n+shared\n")
        final = "touch" if version == "0.20.0" else "intermediate"
        shared = f"--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-shared\n+{final}\n"
        if version == "0.23.1":
            for name in ("entry.cpp", "rgvi_loadout.cpp"):
                shared += f"--- a/port/{name}\n+++ b/port/{name}\n@@ -1 +1 @@\n-legacy\n+unused\n"
            (self.sdk / "real-garages-vi-0.23.1.patch").write_text(
                "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-intermediate\n+touch\n")
        (self.sdk / "real-garages-vi-0.20.0.patch").write_text(shared)
        self.build()
        self.assertEqual(len(list((self.out / "scripts/lib").iterdir())), count)

    def test_zip_bytes_and_catalog_pins_checked_before_cargo(self):
        with patch.dict(builder.RELEASES["0.17.2"].pinned, {"vise-bridge": "0" * 40}), self.assertRaises(ValueError):
            self.build()
        self.archive.write_bytes(b"X" + self.archive.read_bytes()[1:])
        with self.assertRaises(ValueError):
            self.build()
        self.archive.write_bytes(b"partial")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.out.exists() or self.log.exists())

    def test_no_zip_traversal_even_with_a_fixture_pin(self):
        with zipfile.ZipFile(self.archive, "a") as z:
            z.writestr("scripts/lib/../extra.luau", "outside")
        self.pin_archive()
        with self.assertRaisesRegex(ValueError, "Unexpected script entry"):
            self.build()
        self.assertFalse(self.out.exists() or self.log.exists())

    def test_only_the_pinned_test_script_may_have_executable_mode(self):
        (self.mod / "src/lib.rs").chmod(0o755)
        self.pin()
        with self.assertRaisesRegex(ValueError, "Git mode"):
            self.build()
        self.assertFalse(self.out.exists() or self.log.exists())

    def test_no_overwrite_or_partial_mod(self):
        for failure, error in [("test", subprocess.CalledProcessError), ("elf", ValueError),
                               ("asset", ValueError), ("script", ValueError)]:
            os.environ["STUB_FAIL"] = failure
            with self.assertRaises(error):
                self.build()
            self.assertFalse(self.out.exists())
        self.out.mkdir()
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(list(self.out.iterdir()), [])
        self.assertEqual(self.log.read_text().splitlines(), ["test"] + ["test", "build"] * 3)


if __name__ == "__main__":
    unittest.main()
