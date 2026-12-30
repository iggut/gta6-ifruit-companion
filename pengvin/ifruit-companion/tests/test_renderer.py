"""Exercise update and rollback against a real git checkout and a stub compiler."""
from contextlib import redirect_stdout
import fcntl
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import renderer


class RendererUpdates(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.mod = self.root / "mods/ifruit-companion"
        self.mod.mkdir(parents=True)
        (self.mod / "mod.toml").touch()
        (self.root / "update.lock").touch()
        self.state = self.root / "mods/.pengvin/state.toml"
        self.state.parent.mkdir()
        self.set_enabled()

        src = self.root / "source"
        (src / "apps/pengvin").mkdir(parents=True)
        (src / "apps/pengvin/Cargo.toml").write_text("interpreted = []\n")
        (src / "list.rs").write_text("stock\n")
        (src / "screens.rs").write_text("before\n")
        (src / "camera.rs").write_text("original\n")
        git = ["git", "-C", src, "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
               "-c", "commit.gpgsign=false"]
        subprocess.run([*git, "init", "-q"], check=True)
        subprocess.run([*git, "add", "."], check=True)
        subprocess.run([*git, "commit", "-qm", "fixture"], check=True)
        head = subprocess.check_output([*git, "rev-parse", "HEAD"]).decode().strip()
        self.stock = self.root / "versions" / (head[:12] + "-abcd1234")
        self.stock.mkdir(parents=True)
        src.rename(self.stock / "source")
        (self.stock / "channel").write_text("unstable " + head)
        self.executable(self.stock / "pengvin", "exit 0")
        self.current = self.root / "current"
        self.current.symlink_to(self.stock.relative_to(self.root))
        self.patch = self.mod / renderer.PATCH
        self.patch.write_text("--- a/list.rs\n+++ b/list.rs\n@@ -1 +1 @@\n-stock\n+patched\n")
        self.post = self.mod / "pengvin-post-paint.patch"
        self.view = self.mod / "pengvin-phone-view.patch"
        env = patch.dict(os.environ, PATH=str(self.root) + os.pathsep + os.environ["PATH"])
        env.start()
        self.addCleanup(env.stop)
        self.compiler()

    @staticmethod
    def executable(file, body):
        file.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
        file.chmod(0o755)

    def compiler(self, extra="", expected="patched"):
        self.executable(self.root / "cargo", f"""
            test "$2" = --target-dir
            case "$3" in */versions/*) exit 3;; esac
            test "$(cat list.rs)" = {expected}
            echo "$*" | grep -q -- '--no-default-features --features launcher'
            mkdir -p "$3/release"
            cp ../pengvin "$3/release/pengvin"
            {extra}
        """)

    def post_patch(self, before="before", after="after"):
        self.post.write_text(f"--- a/screens.rs\n+++ b/screens.rs\n@@ -1 +1 @@\n-{before}\n+{after}\n")

    def view_patch(self, before="original", after="adjusted"):
        self.view.write_text(f"--- a/camera.rs\n+++ b/camera.rs\n@@ -1 +1 @@\n-{before}\n+{after}\n")

    def test_status_separates_installed_patch_from_selected_renderer(self):
        def report():
            with patch("renderer.run", side_effect=AssertionError("status ran a command")):
                output = io.StringIO()
                with redirect_stdout(output):
                    renderer.status(self.root)
            self.assertEqual(self.current.resolve(), self.stock)
            return output.getvalue()

        text = report()
        self.assertIn("installed mod: missing", text)
        self.assertIn("executable: not found", text)
        (self.mod / renderer.CAMERA_READBACK).touch()
        binary = self.stock / "pengvin"
        binary.write_bytes(b"x" * (1024 * 1024 - 4) + b"IFRUIT_CAMERA_READBACK")
        text = report()
        self.assertIn("installed mod: present", text)
        self.assertIn("executable: not found", text)
        self.assertIn("install command", text)
        with binary.open("ab") as stream:
            stream.write(b"camera readback idle")
        text = report()
        self.assertIn("executable: found", text)
        self.assertIn("Only a runtime trace", text)
        self.state.unlink()
        self.assertIn("Enable iFruit", report())
        self.assertFalse(self.state.exists())

    def test_status_rejects_unmanaged_or_changing_versions(self):
        self.current.unlink()
        with self.assertRaises(RuntimeError):
            renderer.status(self.root)
        self.current.symlink_to(self.root)
        with self.assertRaises(RuntimeError):
            renderer.status(self.root)
        self.current.unlink()
        self.current.symlink_to(self.stock)
        with patch("renderer.camera_markers", side_effect=lambda _: self.current.unlink()):
            with self.assertRaisesRegex(RuntimeError, "changed versions"):
                renderer.status(self.root)

    def test_readback_is_optional_and_independent_of_phone_view(self):
        src = self.stock / "source"
        self.view_patch(before="incompatible")
        readback = self.mod / "pengvin-camera-readback.patch"
        readback.write_text("--- a/screens.rs\n+++ b/screens.rs\n@@ -1 +1 @@\n-before\n+pooled\n")
        files = renderer.patch_files(self.mod)
        patches = renderer.needed_patches(src, files)
        self.assertEqual(patches, [self.patch.read_bytes(), readback.read_bytes()])
        subprocess.run(["git", "apply"], input=b"\n".join(patches), cwd=src, check=True)
        self.assertEqual(renderer.needed_patches(src, files), [])
        (src / "screens.rs").write_text("incompatible\n")
        self.view_patch()
        self.assertEqual(renderer.needed_patches(src, renderer.patch_files(self.mod)), [self.view.read_bytes()])

    def test_post_paint_requires_a_complete_module_move(self):
        src = self.stock / "source"
        gpu = src / "crates/pengvin-gpu/src"
        vk = src / "crates/pengvin-vk/src"
        gpu.mkdir(parents=True)
        vk.mkdir(parents=True)
        original = (Path(renderer.__file__).parent / renderer.POST_PAINT).read_bytes()
        (vk / "screens.rs").touch()
        self.assertEqual(renderer.post_paint_patch(src, original), original)
        (gpu / "screens.rs").touch()
        (vk / "texture_layers.rs").touch()
        self.assertEqual(renderer.post_paint_patch(src, original), original)
        (gpu / "screens.rs").unlink()
        moved = renderer.post_paint_patch(src, original)
        self.assertIn(b"crates/pengvin-vk/src/texture_layers.rs", moved)
        self.assertIn(b"crates/pengvin-vk/src/screens.rs", moved)
        self.assertIn(b"+pub fn deliver_frame(", moved)
        self.assertIn(b"+    pub fn count(", moved)
        self.assertNotIn(b"pengvin_gpu::screens::", moved)
        self.assertNotIn(b"pengvin_gpu::d3d12x::texture_layers::", moved)

    def test_optional_home_controls_keep_the_host_rotation_and_edit_rules(self):
        src = self.stock / "source"
        vk = src / "crates/pengvin-vk/src"
        vk.mkdir(parents=True)
        (vk / "screens.rs").touch()
        (vk / "texture_layers.rs").touch()
        path = src / "crates/pengvin-runtime/src/phone/mod.rs"
        path.parent.mkdir(parents=True)
        original = (Path(renderer.__file__).parent / renderer.POST_PAINT).read_bytes()
        old = renderer.post_paint_patch(src, original)
        rotate = ("                    // It stays so once the app is closed, if the home can be turned too.\n"
                  "                    open_apps(|o| o.hold(landscape && extras()));\n")
        edits = ("    let edits = if extras() { SECOND } else { 0 };\n"
                 "    HOME_TAKES.store(edits | past, Ordering::Release);\n")
        for half in (rotate, edits):
            path.write_text(half)
            self.assertEqual(renderer.post_paint_patch(src, original), old)
        path.write_text(rotate + edits)
        updated = renderer.post_paint_patch(src, original)
        self.assertIn(b"o.hold(landscape && extras())", updated)
        self.assertIn(b"HOME_TAKES.store(edits | past", updated)
        self.assertNotIn(b"HOME_TAKES.store(SECOND | past", updated)
        self.assertEqual(renderer.post_paint_patch(src, updated), updated)
        # The two changes affect only context. Do not discard the new
        # host restrictions, including when the helper is turned off again.
        def changes(data):
            return [s for s in data.splitlines() if s.startswith((b"+", b"-"))]
        self.assertEqual(changes(old), changes(updated))

    def test_public_picture_module_keeps_host_visibility(self):
        src = self.stock / "source"
        vk = src / "crates/pengvin-vk/src"
        vk.mkdir(parents=True)
        (vk / "screens.rs").touch()
        (vk / "texture_layers.rs").touch()
        path = src / "crates/pengvin-runtime/src/phone/mod.rs"
        path.parent.mkdir(parents=True)
        original = (Path(renderer.__file__).parent / renderer.POST_PAINT).read_bytes()
        path.write_text("mod penguins;\nmod picture;\nmod places;\nmod screen;\n")
        before = renderer.post_paint_patch(src, original)
        path.write_text("mod penguins;\npub(crate) mod picture;\nmod places;\nmod screen;\n")
        after = renderer.post_paint_patch(src, original)
        self.assertIn(b" pub(crate) mod picture;\n mod places;\n-mod screen;", after)
        self.assertEqual(after.replace(b" pub(crate) mod picture;", b" mod picture;"), before)
        self.assertEqual(renderer.post_paint_patch(src, after), after)

    def test_readback_supports_preallocated_capture_thread(self):
        src = self.stock / "source"
        path = src / "crates/pengvin-gpu/src/d3d12x/capture.rs"
        path.parent.mkdir(parents=True)
        original = (Path(renderer.__file__).parent / renderer.CAMERA_READBACK).read_bytes()
        channel = b"    let (hand, taken) = std::sync::mpsc::sync_channel::<Box<dyn FnOnce() + Send>>(1);"
        worker = (b'    pengvin_linux::thread::spawn(pengvin_linux::thread::Class::Background, '
                  b'"pengvin capture", 0, move || {')
        path.write_bytes(b"\n".join([channel, worker, b"        if let Ok(finish) = taken.recv() {"]))
        updated = renderer.readback_patch(src, original)
        self.assertIn(b"\n " + channel + b"\n " + worker, updated)
        self.assertEqual(renderer.readback_patch(src, updated), updated)
        self.assertEqual([s for s in original.splitlines() if s.startswith((b"+", b"-"))],
                         [s for s in updated.splitlines() if s.startswith((b"+", b"-"))])
        path.write_bytes(channel + b"\n    different_worker();")
        self.assertEqual(renderer.readback_patch(src, original), original)
        path.unlink()
        self.assertEqual(renderer.readback_patch(src, original), original)

    def test_split_renderer_applies_once_and_keeps_the_packaged_patch_intact(self):
        src = self.stock / "source"
        vk = src / "crates/pengvin-vk/src"
        vk.mkdir(parents=True)
        screens = vk / "screens.rs"
        layers = vk / "texture_layers.rs"
        screens.write_text("original\n")
        layers.write_text("pub fn count() {}\n")
        (src / "runtime.rs").write_text("use pengvin_vk::screens::Paint;\n")
        self.post.write_text("""--- a/crates/pengvin-gpu/src/screens.rs
+++ b/crates/pengvin-gpu/src/screens.rs
@@ -1 +1 @@
-original
+pub(crate) fn deliver_frame() {}
--- a/crates/pengvin-gpu/src/d3d12x/texture_layers.rs
+++ b/crates/pengvin-gpu/src/d3d12x/texture_layers.rs
@@ -1 +1 @@
-pub(crate) fn count() {}
+pub(crate) fn count(record: bool) {}
--- a/runtime.rs
+++ b/runtime.rs
@@ -1 +1,2 @@
 use pengvin_gpu::screens::Paint;
+use pengvin_gpu::d3d12x::texture_layers::PhoneLayer;
""")
        self.view_patch()
        files = renderer.patch_files(self.mod)
        patches = renderer.needed_patches(src, files)
        self.assertEqual(len(patches), 3)
        self.assertEqual(files[renderer.POST_PAINT], self.post.read_bytes())
        subprocess.run(["git", "apply"], input=b"\n".join(patches), cwd=src, check=True)
        self.assertEqual(screens.read_text(), "pub fn deliver_frame() {}\n")
        self.assertEqual(layers.read_text(), "pub fn count(record: bool) {}\n")
        self.assertIn("use pengvin_vk::texture_layers::PhoneLayer;", (src / "runtime.rs").read_text())
        self.assertEqual(renderer.needed_patches(src, files), [])

    def test_manual_apply_uses_adjacent_patches_and_skips_incompatible_optional(self):
        src = self.stock / "source"
        self.post_patch(before="incompatible")
        self.view_patch()
        script = self.mod / "renderer.py"
        script.write_bytes(Path(renderer.__file__).read_bytes())
        for _ in range(2):
            subprocess.run([sys.executable, script, "apply"], cwd=src, check=True)
        self.assertEqual((src / "list.rs").read_text(), "patched\n")
        self.assertEqual((src / "screens.rs").read_text(), "before\n")
        self.assertEqual((src / "camera.rs").read_text(), "adjusted\n")

    def test_phone_view_and_post_paint_are_independent(self):
        self.view_patch()
        self.post_patch(before="incompatible")
        renderer.sync(self.root)
        view_only = self.current.resolve()
        self.assertEqual((view_only / "source/camera.rs").read_text(), "adjusted\n")
        self.assertEqual((view_only / "source/screens.rs").read_text(), "before\n")
        self.post_patch()
        renderer.sync(self.root)
        both = self.current.resolve()
        self.assertEqual((both / "source/screens.rs").read_text(), "after\n")
        self.assertEqual((both / "source/camera.rs").read_text(), "adjusted\n")
        self.assertEqual((self.stock / "source/camera.rs").read_text(), "original\n")
        self.view_patch(after="revised")
        renderer.sync(self.root)
        self.assertEqual((self.current / "source/camera.rs").read_text(), "revised\n")
        self.compiler("exit 1")
        self.view_patch()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), both)
        self.post.unlink()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), view_only)

    def test_skipping_phone_view_reuses_post_paint_build(self):
        self.post_patch()
        renderer.sync(self.root)
        post_only = self.current.resolve()
        self.compiler("exit 1")
        for before, after in [("incompatible", "adjusted"), ("older", "original")]:
            with self.subTest(before=before):
                renderer.sync(self.root, restore=True)
                self.view_patch(before, after)
                with patch("builtins.print") as log:
                    renderer.sync(self.root)
                self.assertIn("phone-view", str(log.call_args_list))
                self.assertEqual(self.current.resolve(), post_only)

    def test_phone_view_cannot_conflict_with_post_paint(self):
        self.post_patch()
        self.view.write_text(self.post.read_text().replace("+after", "+other"))
        renderer.sync(self.root)
        self.assertEqual((self.current / "source/screens.rs").read_text(), "after\n")

    def test_phone_view_removed_with_other_patches_already_upstream(self):
        self.patch.write_text("--- a/list.rs\n+++ b/list.rs\n@@ -1 +1 @@\n-older\n+stock\n")
        self.post_patch(before="older", after="before")
        self.view_patch()
        self.compiler(expected="stock")
        renderer.sync(self.root)
        self.assertEqual((self.current / "source/camera.rs").read_text(), "adjusted\n")
        self.view.unlink()
        self.compiler("exit 1")
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_phone_view_changed_during_build_discards_result(self):
        self.view_patch()
        self.compiler('echo changed >> "$3/../../../mods/ifruit-companion/pengvin-phone-view.patch"')
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)
        self.assertEqual(list(self.stock.parent.iterdir()), [self.stock])

    def test_add_update_and_remove_post_paint_reuses_original_build(self):
        renderer.sync(self.root)
        original = self.current.resolve()
        self.post_patch()
        self.compiler('flock -n "$3/../../../update.lock" true')
        renderer.sync(self.root)
        combined = self.current.resolve()
        self.assertNotEqual(original, combined)
        self.assertEqual((combined / "source/screens.rs").read_text(), "after\n")
        self.assertEqual((combined / renderer.MARKER).read_text(), self.stock.name)
        self.assertEqual((self.stock / "source/screens.rs").read_text(), "before\n")
        self.post_patch(after="newer")
        renderer.sync(self.root)
        self.assertNotEqual(self.current.resolve(), combined)
        self.assertEqual((self.current / "source/screens.rs").read_text(), "newer\n")
        self.compiler("exit 1")
        self.post.unlink()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), original)
        self.post_patch()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), combined)
        renderer.sync(self.root, restore=True)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_incompatible_post_paint_keeps_original_cache(self):
        renderer.sync(self.root)
        original = self.current.resolve()
        renderer.sync(self.root, restore=True)
        self.compiler("exit 1")
        self.post_patch(before="incompatible")
        with patch("builtins.print") as log:
            renderer.sync(self.root)
        self.assertIn("post-paint", str(log.call_args_list))
        self.assertEqual(self.current.resolve(), original)
        self.assertEqual((original / "source/screens.rs").read_text(), "before\n")

    def test_already_upstream_phone_patch_still_allows_post_paint(self):
        self.patch.write_text("--- a/list.rs\n+++ b/list.rs\n@@ -1 +1 @@\n-older\n+stock\n")
        self.post_patch()
        self.compiler(expected="stock")
        renderer.sync(self.root)
        self.assertEqual((self.current / "source/screens.rs").read_text(), "after\n")
        renderer.sync(self.root, restore=True)
        self.assertEqual(self.current.resolve(), self.stock)
        self.post_patch(before="older", after="before")
        self.compiler("exit 1")
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_post_paint_removed_during_build_discards_result(self):
        self.post_patch()
        self.compiler('rm "$3/../../../mods/ifruit-companion/pengvin-post-paint.patch"')
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)
        self.assertEqual(list(self.stock.parent.iterdir()), [self.stock])

    def test_update_repeat_rollback_and_reenable(self):
        renderer.sync(self.root)
        patched = self.current.resolve()
        self.assertNotEqual(patched, self.stock)
        self.assertEqual((patched / "channel").read_bytes(), (self.stock / "channel").read_bytes())
        self.assertEqual((patched / "source/list.rs").read_text(), "patched\n")
        self.assertEqual((self.stock / "source/list.rs").read_text(), "stock\n")
        self.compiler("exit 1")
        renderer.sync(self.root)
        self.state.write_text("[enabled]\nifruit-companion = false\n")
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)
        self.set_enabled()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), patched)
        renderer.sync(self.root, restore=True)
        self.assertEqual(self.current.resolve(), self.stock)

    def set_enabled(self):
        self.state.write_text("[enabled]\nifruit-companion = true\n")

    def test_disabled_or_missing_mod_does_not_build(self):
        self.compiler("exit 1")
        self.state.unlink()
        renderer.sync(self.root)
        self.set_enabled()
        (self.mod / "mod.toml").unlink()
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_incompatible_patch_and_failed_build_leave_stock_intact(self):
        original = self.patch.read_text()
        self.patch.write_text(original.replace("-stock", "-other"))
        with self.assertRaises(subprocess.CalledProcessError):
            renderer.sync(self.root)
        self.patch.write_text(original)
        self.compiler("exit 1")
        with self.assertRaises(subprocess.CalledProcessError):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)
        self.assertEqual(list(self.stock.parent.iterdir()), [self.stock])

    def test_already_patched_and_local_edits(self):
        self.compiler("exit 1")
        file = self.stock / "source/list.rs"
        file.write_text("patched\n")
        renderer.sync(self.root)
        file.write_text("user edits\n")
        with self.assertRaisesRegex(RuntimeError, "modified"):
            renderer.sync(self.root)
        self.assertEqual(file.read_text(), "user edits\n")
        self.assertEqual(self.current.resolve(), self.stock)

    def test_build_does_not_block_launcher_updates(self):
        self.compiler('flock -n "$3/../../../update.lock" true')
        renderer.sync(self.root)
        self.assertNotEqual(self.current.resolve(), self.stock)

    def test_sigterm_reaps_build_and_cleans_work_without_switching(self):
        self.compiler('echo $$ > "$3/../../../building"; exec sleep 10')
        (self.root / "PengVIn").symlink_to(self.root)
        env = dict(os.environ, XDG_DATA_HOME=str(self.root))
        with subprocess.Popen([sys.executable, renderer.__file__, "sync"], env=env) as helper:
            try:
                ready = self.root / "building"
                for _ in range(250):
                    if (ready.exists() and ready.stat().st_size) or helper.poll() is not None:
                        break
                    time.sleep(.02)
                self.assertTrue(ready.exists())
                child = int(ready.read_text())
                # Other helpers must not prune the workspace while Cargo
                # is running with the launcher's update lock released.
                fd = os.open(self.root / ".ifruit-builds", os.O_DIRECTORY)
                try:
                    with self.assertRaises(BlockingIOError):
                        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                finally:
                    os.close(fd)
                helper.terminate()
                self.assertEqual(helper.wait(timeout=5), 143)
                self.assertFalse(Path(f"/proc/{child}").exists())
                self.assertFalse(list(self.root.glob(".ifruit-builds/tmp*")))
                self.assertEqual(self.current.resolve(), self.stock)
            finally:
                if helper.poll() is None:
                    helper.kill()

    def test_uninstall_prunes_abandoned_work_only_even_without_current(self):
        self.current.unlink()
        builds = self.root / ".ifruit-builds"
        abandoned = builds / "tmp1x2y3z4_"
        (abandoned / "target").mkdir(parents=True)
        (abandoned / "target/file").write_text("stale")
        (abandoned / "version").symlink_to(self.stock)
        unrelated = builds / "tmp12345678"
        unrelated.mkdir()
        (unrelated / "mine").touch()
        link = builds / "tmp00000000"
        link.symlink_to(self.stock)
        self.executable(self.root / "systemctl", "exit 0")
        with patch.dict(os.environ, XDG_CONFIG_HOME=str(self.root / "config")):
            renderer.configure(self.root, False)
            self.assertFalse(abandoned.exists())
            self.assertTrue((unrelated / "mine").exists() and link.is_symlink())
            self.assertTrue((self.stock / "pengvin").is_file())
            link.unlink()
            (unrelated / "mine").unlink()
            renderer.configure(self.root, False)
            self.assertFalse(builds.exists())

    def test_symlinked_build_root_is_untouched(self):
        external = self.root / "elsewhere"
        stale = external / "tmpabcdefgh/target"
        stale.mkdir(parents=True)
        (self.root / ".ifruit-builds").symlink_to(external)
        with self.assertRaises(OSError):
            renderer.sync(self.root)
        self.assertTrue(stale.exists())
        self.assertEqual(self.current.resolve(), self.stock)

    def test_pruned_stock_keeps_a_working_launcher_on_uninstall(self):
        renderer.sync(self.root)
        active = self.current.resolve()
        self.stock.rename(self.root / "pruned")
        with patch.dict(os.environ, XDG_CONFIG_HOME=str(self.root / "config")):
            units = self.root / "config/systemd/user"
            units.mkdir(parents=True)
            for suffix in (".path", ".service"):
                (units / (renderer.UNIT + suffix)).touch()
            self.executable(self.root / "systemctl", """
                if test "$2" = disable; then
                    test -f "$XDG_CONFIG_HOME/systemd/user/$4"
                fi
            """)
            for _ in range(2):
                with patch("builtins.print") as log:
                    renderer.configure(self.root, False)
                    self.assertIn("stock", log.call_args.args[0])
                self.assertFalse(list(units.iterdir()))
                self.assertEqual(self.current.resolve(strict=True), active)
                subprocess.run([self.current / "pengvin", "--version"], check=True)

    def test_changed_patch_discards_build(self):
        self.compiler('echo changed >> "$3/../../../mods/ifruit-companion/' + renderer.PATCH + '"')
        renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)
        self.assertEqual(list(self.stock.parent.iterdir()), [self.stock])

    def test_stock_edits_during_build_prevent_activation(self):
        self.compiler('echo changed >> "$3/../../../current/source/list.rs"')
        with self.assertRaisesRegex(RuntimeError, "changed"):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_stock_removed_during_build_prevents_activation(self):
        self.compiler('mv "$3/../../../current/source" "$3/../../../pruned"')
        with self.assertRaisesRegex(RuntimeError, "changed versions"):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_concurrent_switch_is_preserved(self):
        other = self.stock.parent / "123456abcdef-aabbccdd"
        other.mkdir()
        self.compiler('flock -n "$3/../../../update.lock" ln -sfn versions/123456abcdef-aabbccdd "$3/../../../current"')
        with self.assertRaisesRegex(RuntimeError, "changed versions"):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(strict=True), other)

    def test_concurrent_rollback_is_preserved(self):
        renderer.sync(self.root)
        self.patch.write_text(self.patch.read_text() + "\n")
        self.compiler(f'flock -n "$3/../../../update.lock" ln -sfn versions/{self.stock.name} "$3/../../../current"')
        with self.assertRaisesRegex(RuntimeError, "changed versions"):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), self.stock)

    def test_disabled_during_build_keeps_stock(self):
        self.compiler('rm "$3/../../../mods/.pengvin/state.toml"')
        renderer.sync(self.root)
        self.assertEqual(list(self.stock.parent.iterdir()), [self.stock])
        self.assertEqual(self.current.resolve(), self.stock)

    def test_launcher_revision_must_match(self):
        other = self.stock.rename(self.stock.parent / "123456abcdef-aabbccdd")
        self.current.unlink()
        self.current.symlink_to(other)
        with self.assertRaisesRegex(RuntimeError, "revision"):
            renderer.sync(self.root)
        self.assertEqual(self.current.resolve(), other)
