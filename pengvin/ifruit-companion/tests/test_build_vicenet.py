"""Test the ViceNet builder with a synthetic Git catalog and no compilers or services."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sdk"))
import build_vicenet as builder


class ViceNetBuilder(unittest.TestCase):
    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
             "-c", "commit.gpgsign=false", *args], env=builder.git_env(), cwd=self.repo
        ).decode().strip()

    def pin(self):
        self.git("add", ".")
        self.git("commit", "-qm", "fixture")
        self.commit = self.git("rev-parse", "HEAD")
        self.pinned = {k: self.git("rev-parse", f"HEAD:{k}") for k in builder.RELEASES["2.2.3"][1]}
        builder.RELEASES["2.2.3"] = self.commit, self.pinned

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.out = self.root / "new vicenet"
        self.repo = self.root / "community"
        self.repo.mkdir()
        self.git("init", "-q")
        self.mod = self.repo / "vicenet"
        self.sdk = self.root / "sdk"
        self.sdk.mkdir()
        (self.sdk / "LICENSE-ViceNet-MIT.txt").write_text("ViceNet notice")
        (self.root / "LICENSE").write_text("GPL")
        self.diff = self.sdk / "vicenet-2.2.3.patch"
        self.diff.write_text("--- a/scripts/lib/vicenet_phone_screen.luau\n"
                             "+++ b/scripts/lib/vicenet_phone_screen.luau\n"
                             "@@ -1 +1 @@\n-stock\n+drawn rows\n")
        self.enterContext(patch.object(builder, "SDK", self.sdk))
        self.enterContext(patch.dict(builder.RELEASES))
        for path in ("sdk/pengvin-mod/LICENSE", "vise-bridge/Cargo.toml", "Cargo.toml",
                     "Cargo.lock", "rust-toolchain.toml", "unrelated"):
            file = self.repo / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(path)
        for path in ("mod.toml", "README.md", "Cargo.lock", "port/ifruit_touch_test.cpp",
                     "port/ifruit_touch_host_test.cpp", "ViceNet/companion/ifruit_touch.go",
                     "scripts/lib/vicenet_phone_screen.luau", "ViceNet/run-companion.sh",
                     "ViceNet/companion/ifruit_touch_test.go", "ViceNet/gamedata/content.json",
                     "third_party/modmee/LICENSE", "third_party/modmee/NOTICE.md",
                     "third_party/modmee/adult_tables.inc"):
            file = self.mod / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text("stock\n")
        (self.mod / "ViceNet/run-companion.sh").chmod(0o755)
        self.pin()
        self.calls = []
        self.failure = ""
        mock = patch.object(builder, "subprocess", wraps=subprocess)
        mock.start().run.side_effect = self.command
        self.addCleanup(mock.stop)

    def command(self, argv, *, cwd, env, check, **kwargs):
        self.assertTrue(check)
        if argv[0] == "git":
            return subprocess.run(argv, cwd=cwd, env=env, check=check, **kwargs)
        self.assertNotIn("VICENET_SOCK", env)
        self.assertNotIn("VICENET_MOCK", env)
        self.assertNotIn("CARGO_BUILD_BUILD_DIR", env)
        self.assertNotIn("RUSTUP_TOOLCHAIN", env)
        target = Path(env["CARGO_TARGET_DIR"])
        source = target.parent / "vicenet"
        self.assertEqual(env["CARGO_NET_OFFLINE"], "true")
        self.assertEqual(env["RUSTUP_AUTO_INSTALL"], "0")
        self.assertEqual((source / "scripts/lib/vicenet_phone_screen.luau").read_text(), "drawn rows\n")
        self.assertTrue((source.parent / "vise-bridge/Cargo.toml").is_file())
        self.assertFalse((source.parent / "unrelated").exists())
        self.assertFalse(os.access(source / "ViceNet/run-companion.sh", os.X_OK))
        if argv[0] == "go":
            self.assertEqual(cwd, source / "ViceNet/companion")
            self.assertEqual(argv[1:], ["test", ".", "-run", "^TestIFruit"])
            self.assertNotIn("GOFLAGS", env)
            for key, want in [("GOTOOLCHAIN", "local"), ("GOPROXY", "off"),
                              ("GOSUMDB", "off"), ("GOWORK", "off"), ("GOENV", "off"),
                              ("CGO_ENABLED", "0")]:
                self.assertEqual(env[key], want)
            call = "go"
        elif argv[0] == "c++":
            self.assertEqual(cwd, source)
            self.assertIn("-std=c++17", argv)
            if "port/ifruit_touch_host_test.cpp" in argv:
                self.assertTrue({"-DPENGVIN_NATIVE=1", "-ffunction-sections", "-fdata-sections",
                                 "-Wl,--gc-sections", "-Iport", "-Ithird_party", "-Ithird_party/vicehook",
                                 "-I../vise-bridge/sdk/include", "-I../sdk/pengvin-mod/include"} <= set(argv))
                call = "compile_host"
            else:
                self.assertTrue({"-Wall", "-Wextra", "-Werror", "port/ifruit_touch_test.cpp"} <= set(argv))
                call = "compile"
            self.checker = Path(argv[argv.index("-o") + 1])
            self.assertEqual(self.checker.parent, target.parent)
            self.assertFalse(self.checker.exists())
            self.checker.touch()
        elif argv[0] == "cargo":
            self.assertEqual(cwd, source)
            self.assertEqual(set(argv[2:]), {"--offline", "--locked", "--release"})
            call = argv[1]
            if call == "test":
                self.assertEqual(env["TMPDIR"], env["XDG_RUNTIME_DIR"])
                self.assertTrue(Path(env["TMPDIR"]).is_dir())
                self.assertEqual(Path(env["TMPDIR"]).parent, Path("/tmp"))
            if call == "build":
                out = target / "release/libvicenet.so"
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(b"bad" if self.failure == "elf" else b"\x7fELFfixture")
                if self.failure == "addition":
                    (source / "ViceNet/vicenet-linux").touch()
                if self.failure == "change":
                    (source / "ViceNet/gamedata/content.json").write_text("changed")
                if self.failure == "link":
                    (source / "scripts/other").symlink_to(self.repo)
        else:
            self.assertEqual([Path(arg) for arg in argv], [self.checker])
            call = "run_host" if self.calls[-1] == "compile_host" else "run"
        self.calls.append(call)
        if self.failure == call:
            raise subprocess.CalledProcessError(1, argv)

    def test_separate_runtime_from_pinned_sources_only(self):
        (self.mod / "ViceNet/settings.json").touch()
        (self.mod / "ViceNet/vicenet-linux").touch()
        (self.mod / "scripts/lib/vicenet_phone_screen.luau").write_text("local changes")
        before = self.git("status", "--porcelain")
        with patch.dict(os.environ, VICENET_SOCK="/example", CARGO_TARGET_DIR=str(self.repo),
                        RUSTUP_TOOLCHAIN="bad", CARGO_BUILD_BUILD_DIR=str(self.repo), GOWORK="bad",
                        VICENET_MOCK="yes", GOFLAGS="-overlay=unexpected"):
            builder.build(self.repo, self.out)
        self.assertEqual(self.git("status", "--porcelain"), before)
        self.assertEqual(self.calls, ["compile", "run", "compile_host", "run_host", "go", "test", "build"])
        self.assertFalse(self.checker.exists())
        self.assertEqual((self.out / "libvicenet.so").read_bytes(), b"\x7fELFfixture")
        self.assertEqual((self.out / "LICENSE-ViceNet-MIT.txt").read_text(), "ViceNet notice")
        self.assertEqual((self.out / "scripts/lib/vicenet_phone_screen.luau").read_text(), "drawn rows\n")
        self.assertTrue(os.access(self.out / "ViceNet/run-companion.sh", os.X_OK))
        for path in ("mod.toml", "README.md", "ViceNet/companion/ifruit_touch_test.go",
                     "ViceNet/gamedata/content.json", "third_party/modmee/LICENSE",
                     "third_party/modmee/NOTICE.md"):
            self.assertEqual((self.out / path).read_text(), "stock\n")
        for path in ("ViceNet/settings.json", "ViceNet/vicenet-linux", "port", "target",
                     "third_party/modmee/adult_tables.inc"):
            self.assertFalse((self.out / path).exists())

    def test_current_uses_shared_files_and_version_specific_patch(self):
        for version in ("2.2.40", "2.3.2"):
            builder.RELEASES[version] = self.commit, self.pinned
        with self.diff.open("a") as f:
            for path in ("port/vicenet.cpp", "ViceNet/companion/phoneapp.go"):
                f.write(f"--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-legacy only\n+wrong\n")
        self.diff.with_name("vicenet-2.2.40.patch").write_text(
            "--- a/ViceNet/companion/ifruit_touch_test.go\n"
            "+++ b/ViceNet/companion/ifruit_touch_test.go\n@@ -1 +1 @@\n-stock\n+mission\n")
        for version in ("2.2.40", "2.3.2"):
            with self.subTest(version=version):
                out = self.root / version
                builder.build(self.repo, out, version)
                self.assertEqual((out / "ViceNet/companion/ifruit_touch_test.go").read_text(), "mission\n")

    def test_current_requires_explicit_selection_even_if_all_commits_exist(self):
        for version in ("2.2.40", "2.3.2"):
            builder.RELEASES[version] = self.commit, self.pinned
        builder.build(self.repo, self.out)
        self.assertEqual((self.out / "ViceNet/companion/ifruit_touch_test.go").read_text(), "stock\n")

    def test_bad_current_pin_does_not_fall_back_to_legacy(self):
        for version in ("2.2.40", "2.3.2"):
            builder.RELEASES[version] = self.commit, {**self.pinned, "vise-bridge": "0" * 40}
            with self.assertRaisesRegex(ValueError, "Unexpected catalog object"):
                builder.build(self.repo, self.out, version)
        with self.assertRaisesRegex(ValueError, "Unsupported ViceNet"):
            builder.build(self.repo, self.out, "2.2.400")
        self.assertFalse(self.out.exists() or self.calls)

    def test_bad_pin_or_unexpected_executable_stops_before_build(self):
        with patch.dict(self.pinned, {"vise-bridge": "0" * 40}), self.assertRaises(ValueError):
            builder.build(self.repo, self.out)
        other = self.mod / "ViceNet/companion/run-companion.sh"
        other.write_text("not the launcher")
        other.chmod(0o755)
        self.pin()
        with self.assertRaisesRegex(ValueError, "Git mode"):
            builder.build(self.repo, self.out)
        self.assertFalse(self.out.exists() or self.calls)

    def test_output_must_be_new_and_outside_checkout(self):
        self.out.mkdir()
        link = self.root / "link"
        link.symlink_to(self.out)
        for target in (self.out, self.mod / "built", link / "built"):
            with self.subTest(target=target), self.assertRaises(ValueError):
                builder.build(self.repo, target)
        self.assertFalse(self.calls or list(self.out.iterdir()))

    def test_rejects_unrelated_changes_before_compiling(self):
        for path in ("mod.toml", "ViceNet/run-companion.sh", "ViceNet/gamedata/content.json",
                     "ViceNet/companion/unrelated.go", "scripts/unrelated.luau"):
            with self.subTest(path=path):
                if not (self.mod / path).exists():
                    self.diff.write_text(f"--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+added\n")
                else:
                    self.diff.write_text(f"--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-stock\n+changed\n")
                with self.assertRaisesRegex(ValueError, "Unexpected change"):
                    builder.build(self.repo, self.out)
                self.assertFalse(self.out.exists() or self.calls)

    def test_failed_checks_and_changed_runtime_leave_no_partial_output(self):
        checks = ("compile", "run", "compile_host", "run_host", "go", "test", "build")
        for failure in (*checks, "elf", "addition", "change", "link"):
            self.failure = failure
            error = subprocess.CalledProcessError if failure in checks else ValueError
            with self.subTest(failure=failure), self.assertRaises(error):
                builder.build(self.repo, self.out)
            self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
