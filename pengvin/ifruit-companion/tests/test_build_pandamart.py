"""Use a local Git fixture and a stub Cargo. No compiler or network required."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sdk"))
import build_pandamart as builder


class PandaMartBuilder(unittest.TestCase):
    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
             "-c", "commit.gpgsign=false", *args], cwd=self.repo, env=builder.git_env()
        ).decode().strip()

    def pin(self, version="7.0.1"):
        self.git("add", ".")
        self.git("commit", "-qm", "fixture")
        commit = self.git("rev-parse", "HEAD")
        pins = {name: self.git("rev-parse", f"{commit}:{name}") for name in builder.RELEASES[version][1]}
        mock = patch.dict(builder.RELEASES, {version: (commit, pins)})
        mock.start()
        self.addCleanup(mock.stop)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.repo = self.root / "community"
        self.out = self.root / "new pandamart"
        self.sdk = self.root / "sdk"
        self.sdk.mkdir()
        self.adapter = self.sdk / "ifruit_phone.rs"
        self.adapter.write_text("adapter")
        self.diff = self.sdk / "pandamart-common.patch"
        self.diff.write_text("--- a/port/crates/phonemod-hle/src/lib.rs\n"
                             "+++ b/port/crates/phonemod-hle/src/lib.rs\n"
                             "@@ -1 +1 @@\n-stock\n+common\n")
        for version in builder.RELEASES:
            (self.sdk / f"pandamart-{version}.patch").write_text(
                "--- a/port/crates/phonemod-hle/src/lib.rs\n"
                "+++ b/port/crates/phonemod-hle/src/lib.rs\n"
                "@@ -1 +1 @@\n-common\n+patched\n")
        sdk = patch.object(builder, "SDK", self.sdk)
        sdk.start()
        self.addCleanup(sdk.stop)

        self.repo.mkdir()
        self.git("init", "-q")
        self.source = self.repo / "pandamart"
        self.lib = self.source / "port/crates/phonemod-hle/src/lib.rs"
        self.lib.parent.mkdir(parents=True)
        self.lib.write_text("stock\n")
        photo = self.source / "port/photos/vehicles/car.webp"
        photo.parent.mkdir(parents=True)
        photo.write_text("photo")
        (self.repo / "sdk").mkdir()
        (self.repo / "sdk/api").write_text("upstream")
        for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "other-mod"):
            (self.repo / name).write_text(name)
        for name in builder.FILES:
            (self.source / name).write_text(name)
        (self.source / "mod.toml").write_text('version = "7.0.1"\n')
        self.pin()

        self.log = self.root / "log"
        env = patch.dict(os.environ, PATH=str(self.root) + os.pathsep + os.environ["PATH"],
                         CARGO_TARGET_DIR="", TEST_LOG=str(self.log), STUB_FAIL="")
        env.start()
        self.addCleanup(env.stop)
        cargo = self.root / "cargo"
        cargo.write_text(f"#!{sys.executable}\n" + r"""
import os, sys
from pathlib import Path
args = sys.argv[1:]
with open(os.environ["TEST_LOG"], "a") as log:
    print(Path.cwd(), *args, file=log)
assert os.environ["CARGO_NET_OFFLINE"] == "true"
assert Path(os.environ["CARGO_TARGET_DIR"]) == Path.cwd().parent / "target"
assert "PANDAKEA_PHOTOS" not in os.environ
assert "CARGO_BUILD_BUILD_DIR" not in os.environ
assert "--offline" in args and "--locked" in args
assert Path("../sdk/api").read_text() == "upstream"
assert not Path("../other-mod").exists()
assert Path("port/crates/phonemod-hle/src/lib.rs").read_text() == "patched\n"
assert Path("port/crates/phonemod-hle/src/ifruit_phone.rs").read_text() == "adapter"
if args[0] == "test":
    if "pandamart" in args:
        assert "--lib" in args and "shopphonepage::visephone" in args
        sys.exit(1 if os.environ["STUB_FAIL"] == "handoff" else 0)
    assert {"phonemod-hle", "phonemod-gpu", "--lib"} <= set(args)
    sys.exit(1 if os.environ["STUB_FAIL"] == "test" else 0)
assert args[0] == "build" and args[args.index("--profile") + 1] == "quick"
target = Path(os.environ["CARGO_TARGET_DIR"]) / "quick"
target.mkdir(parents=True, exist_ok=True)
(target / "libpandamart.so").write_bytes(b"\x7fELFfixture")
catalog = Path("catalog/vehicles")
catalog.mkdir(parents=True)
if os.environ["STUB_FAIL"] != "catalog":
    (catalog / "car.png").write_bytes(b"\x89PNG\r\n\x1a\nfixture")
""")
        cargo.chmod(0o700)

    def test_build_uses_pinned_objects_even_with_replacements_and_dirty_checkout(self):
        self.lib.write_text("switched\n")
        self.git("commit", "-qam", "later version")
        self.git("replace", builder.RELEASES["7.0.1"][0], "HEAD")
        self.lib.write_text("local change\n")
        before = self.git("status", "--porcelain")
        os.environ["CARGO_TARGET_DIR"] = str(self.root / "cache")
        os.environ["CARGO_BUILD_BUILD_DIR"] = str(self.root / "cache")
        os.environ["PANDAKEA_PHOTOS"] = str(self.root / "private")
        builder.build(self.repo, self.out)
        self.assertEqual(self.lib.read_text(), "local change\n")
        self.assertEqual(self.git("status", "--porcelain"), before)
        self.assertEqual({p.name for p in self.out.iterdir()},
                         set(builder.FILES) | {"libpandamart.so", "catalog"})
        self.assertEqual((self.out / "pandamart.ini").read_text(), "pandamart.ini")
        self.assertTrue((self.out / "catalog/vehicles/car.png").is_file())
        self.assertFalse((self.root / "cache").exists())
        calls = self.log.read_text().splitlines()
        self.assertEqual([line.split()[1] for line in calls], ["test", "test", "build"])
        self.assertIn("-p pandamart shopphonepage::visephone", calls[1])
        self.assertFalse(Path(calls[0].split()[0]).exists())

    def test_v8_uses_separate_pins_patch_and_vise_notice(self):
        manifest = self.source / "mod.toml"
        manifest.write_text('version = "8.0.0"\n')
        notice = self.source / "LICENSE-VISE.txt"
        notice.write_text("original notice")
        self.pin("8.0.0")
        notice.write_text("modified")
        (self.sdk / "pandamart-7.0.1.patch").unlink()
        builder.build(self.repo, self.out, version="8.0.0")
        self.assertEqual((self.out / notice.name).read_text(), "original notice")
        self.assertEqual((self.out / "mod.toml").read_text(), 'version = "8.0.0"\n')

    def test_unknown_or_mismatched_release_never_reaches_cargo(self):
        with self.assertRaises(ValueError):
            builder.build(self.repo, self.out, version="9.0.0")
        with patch.dict(builder.RELEASES, {"8.0.0": builder.RELEASES["7.0.1"]}), self.assertRaises(ValueError):
            builder.build(self.repo, self.out, version="8.0.0")
        self.assertFalse(self.log.exists() or self.out.exists())

    def test_wrong_pin_and_missing_commit_fail_before_cargo(self):
        _, pins = builder.RELEASES["7.0.1"]
        with patch.dict(pins, sdk="0" * 40), self.assertRaises(ValueError):
            builder.build(self.repo, self.out)
        with patch.dict(builder.RELEASES, {"7.0.1": ("1" * 40, pins)}), self.assertRaises(ValueError):
            builder.build(self.repo, self.out)
        self.assertFalse(self.log.exists() or self.out.exists())

    def test_substituted_git_blob_never_reaches_the_compiler(self):
        def loose(name):
            oid = self.git("rev-parse", f"HEAD:{name}")
            return self.repo / ".git/objects" / oid[:2] / oid[2:]

        blob = loose("pandamart/port/crates/phonemod-hle/src/lib.rs")
        blob.unlink()
        blob.write_bytes(loose("other-mod").read_bytes())
        with self.assertRaisesRegex(ValueError, "Invalid Git object"):
            builder.build(self.repo, self.out)
        self.assertFalse(self.log.exists() or self.out.exists())

    def test_unsafe_tree_and_sdk_links_are_rejected(self):
        (self.source / "link").symlink_to("../Cargo.lock")
        self.pin()
        with self.assertRaisesRegex(ValueError, "Git mode"):
            builder.build(self.repo, self.out)
        self.adapter.unlink()
        self.adapter.symlink_to(self.lib)
        with self.assertRaisesRegex(ValueError, "regular file"):
            builder.build(self.repo, self.out)
        self.assertFalse(self.log.exists() or self.out.exists())

    def test_no_overwrite_or_source_or_linked_destinations(self):
        self.out.mkdir()
        target = self.root / "linked"
        target.symlink_to(self.repo, target_is_directory=True)
        for path in (self.out, self.source / "build", target / "new", self.root / "../escape"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                builder.build(self.repo, path)
        self.assertFalse(self.log.exists())
        self.assertEqual(list(self.out.iterdir()), [])

    def test_git_apply_refuses_traversal(self):
        self.diff.write_text("--- /dev/null\n+++ b/../escape\n@@ -0,0 +1 @@\n+unexpected\n")
        with self.assertRaises(subprocess.CalledProcessError):
            builder.build(self.repo, self.out)
        self.assertFalse(self.log.exists() or self.out.exists())

    def test_failed_tests_or_incomplete_build_leave_no_mod(self):
        for failure, error in [("test", subprocess.CalledProcessError),
                               ("handoff", subprocess.CalledProcessError),
                               ("catalog", ValueError)]:
            with self.subTest(failure=failure), self.assertRaises(error):
                os.environ["STUB_FAIL"] = failure
                builder.build(self.repo, self.out)
            self.assertFalse(self.out.exists())
        self.assertEqual(len(self.log.read_text().splitlines()), 6)


if __name__ == "__main__":
    unittest.main()
