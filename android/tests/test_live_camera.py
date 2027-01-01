"""Local checks for Camera Pro's device test assertions. No ADB calls."""
import hashlib
import io
import os
import tempfile
import unittest
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import MagicMock, call, patch

from PIL import Image

import camera_emulator
import emulator
import live_camera
import live_upgrade


class DisposableEmulator(unittest.TestCase):
    def test_preflight_checks_only_the_selected_local_ports(self):
        with patch('emulator.socket.socket') as sock, patch('emulator.subprocess.run') as process:
            emulator.check_emulator_ports()
            self.assertEqual(sock.return_value.__enter__.return_value.bind.call_args_list,
                             [call(('127.0.0.1', p)) for p in (emulator.PORT, emulator.PORT + 1)])
            process.assert_not_called()

    def test_occupied_emulator_or_debug_port_aborts_before_launch(self):
        for failure in ([OSError()], [None, OSError()]):
            with patch('emulator.socket.socket') as sock, patch('emulator.subprocess.run') as process:
                sock.return_value.__enter__.return_value.bind.side_effect = failure
                with self.assertRaisesRegex(SystemExit, 'IFRUIT_EMULATOR_PORT'):
                    with emulator.disposable_avd():
                        self.fail('occupied emulator accepted')
                process.assert_not_called()


class AvdScratch(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        self.root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        self.tmp = self.root / 'tmp'
        self.tmp.mkdir()
        self.cache = self.root / 'cache'
        env = {'HOME': str(self.root), 'XDG_CACHE_HOME': str(self.cache), 'ANDROID_AVD_HOME': 'user-avds'}
        stack.enter_context(patch.dict(os.environ, env, clear=True))
        stack.enter_context(patch('sys.platform', 'linux'))
        stack.enter_context(patch('tempfile.tempdir', str(self.tmp)))
        stack.enter_context(patch('emulator.check_emulator_ports'))
        stack.enter_context(patch('emulator.subprocess.Popen', side_effect=AssertionError('unexpected launch')))
        self.stat = stack.enter_context(patch('emulator.subprocess.check_output'))
        self.stat.side_effect = lambda args, **kw: 'tmpfs\n' if Path(args[-1]) == self.tmp else 'ext4\n'

    def scratch_parent(self):
        def fail_creation(command, *, env, **kw):
            self.scratch = Path(env['ANDROID_AVD_HOME'])
            self.assertEqual(self.scratch.stat().st_mode & 0o077, 0)
            (self.scratch / 'test.avd').mkdir()
            raise RuntimeError('creation failed')

        with patch('emulator.subprocess.run', side_effect=fail_creation):
            with self.assertRaisesRegex(RuntimeError, 'creation failed'), emulator.disposable_avd():
                self.fail('AVD creation should have failed')
        self.assertFalse(self.scratch.exists())
        self.assertEqual(os.environ['ANDROID_AVD_HOME'], 'user-avds')
        return self.scratch.parent

    def test_tmpfs_uses_private_disk_cache_and_cleans_up_after_failed_creation(self):
        self.assertEqual(self.scratch_parent(), self.cache)

    def test_default_user_cache(self):
        del os.environ['XDG_CACHE_HOME']
        self.assertEqual(self.scratch_parent(), self.root / '.cache')

    def test_explicit_temp_paths_and_non_linux_defaults_are_respected(self):
        for name in ('TMPDIR', 'TEMP', 'TMP'):
            with self.subTest(name=name), patch.dict(os.environ, {name: str(self.tmp)}):
                self.assertEqual(self.scratch_parent(), self.tmp)
        with patch('sys.platform', 'darwin'):
            self.assertEqual(self.scratch_parent(), self.tmp)
        self.stat.assert_not_called()

    def test_disk_default_or_failed_probe_keeps_normal_scratch(self):
        self.stat.side_effect = ['ext4\n', FileNotFoundError()]
        self.assertEqual(self.scratch_parent(), self.tmp)
        self.assertEqual(self.scratch_parent(), self.tmp)
        self.assertFalse(self.cache.exists())

    def test_memory_backed_or_unusable_cache_falls_back(self):
        self.stat.side_effect = ['tmpfs\n', 'tmpfs\n']
        self.assertEqual(self.scratch_parent(), self.tmp)
        self.stat.side_effect = ['tmpfs\n']
        with patch.dict(os.environ, {'XDG_CACHE_HOME': str(self.root / 'file')}):
            (self.root / 'file').touch()
            self.assertEqual(self.scratch_parent(), self.tmp)


class PairingTarget(unittest.TestCase):
    @patch('live_camera.urllib.request.urlopen')
    def test_require_matching_secure_listener(self, request):
        for actual, expected, ok in [('host:9768', 'https://host:9768', True),
                                     ('host:9768', 'http://host:9768', False),
                                     ('host:9768', 'https://host:9769', False),
                                     ('', 'https://', False)]:
            with self.subTest(actual=actual, expected=expected):
                request.return_value = io.BytesIO(('{"android":{"address":"' + actual + '"}}').encode())
                if ok:
                    live_camera.check_target('http://127.0.0.1:18767', expected)
                else:
                    with self.assertRaises(ValueError):
                        live_camera.check_target('http://127.0.0.1:18767', expected)


class HostUpgrade(unittest.TestCase):
    @patch('live_camera.urllib.request.urlopen')
    def test_reject_wrong_apk_without_overwriting_download(self, request):
        with tempfile.TemporaryDirectory() as root:
            scratch = Path(root)
            pinned = scratch / 'trusted.apk'
            pinned.write_bytes(b'earlier')
            request.side_effect = [io.BytesIO(b'earlier'), io.BytesIO(b'newer')]
            path = live_camera.bundled_apk(scratch, 'http://localhost', pinned)
            with self.assertRaises(ValueError):
                live_camera.bundled_apk(scratch, 'http://localhost', pinned)
            self.assertEqual(path.read_bytes(), b'earlier')

    @patch('live_upgrade.shell')
    @patch('live_upgrade.saved')
    def test_previous_files_must_be_unchanged(self, saved, shell):
        clips = {'original': 'abc', 'copy': 'def'}
        for paths in ({'original'}, {'original', 'copy', 'extra'}):
            saved.return_value = paths
            with self.assertRaises(AssertionError):
                live_upgrade.check_files(clips)
        saved.return_value = set(clips)
        shell.side_effect = ['abc original', 'def copy', 'abc original', 'xyz copy']
        live_upgrade.check_files(clips)
        with self.assertRaises(AssertionError):
            live_upgrade.check_files(clips)

    def test_roll_back_host_only_without_pairing_again(self):
        names = ('check_target', 'connect', 'capture', 'shell', 'require_avd',
                 'check_installed', 'check_files', 'wait_for', 'bundled_apk', 'adb')
        mocks = {name: MagicMock() for name in names}
        previous, current = Path('previous.apk'), Path(__file__)
        scratch = Path('scratch')
        download = scratch / 'iFruitCompanion.apk'
        mocks['bundled_apk'].return_value = download
        with patch.multiple(live_upgrade, **mocks), patch('builtins.input'), patch('builtins.print'):
            live_upgrade.exercise(scratch, 'local', 'origin', previous, current, 2)
        mocks['connect'].assert_called_once_with(scratch, 'local', 'origin', pinned=previous)
        self.assertEqual(mocks['bundled_apk'].call_args_list, [
            call(scratch, 'local', current), call(scratch, 'local', previous)])
        mocks['adb'].assert_called_once_with('install', '--no-incremental', '-r', download)
        self.assertEqual([c.args[2] for c in mocks['capture'].call_args_list],
                         ['previous', 'upgrade', 'long1', 'long2', 'rollback'])
        digest = hashlib.sha256(current.read_bytes()).hexdigest()
        self.assertEqual(mocks['check_installed'].call_args_list, [call(digest), call(digest)])

    @patch('live_upgrade.video_deltas')
    def test_long_clip_needs_motion_in_every_window(self, deltas):
        with self.assertRaisesRegex(AssertionError, 'ended early'):
            live_upgrade.check_long(Path('clip'), [0, 59])
        stamps = list(range(5, 76, 5))
        deltas.return_value = [3073, 0] * 7
        live_upgrade.check_long(Path('clip'), stamps)
        for index in (0, 3, 6):
            with self.subTest(window=index):
                # Even a big change across the window boundary cannot mask
                # a static window, including one before the copy deadline.
                values = [4000] * 14
                values[2 * index] = 3072
                deltas.return_value = values
                with self.assertRaisesRegex(AssertionError, f'No motion.*seconds {10*index} to'):
                    live_upgrade.check_long(Path('clip'), stamps)


    @patch('live_camera.movement', return_value=0)
    @patch('live_camera.decoded')
    @patch('live_camera.shell')
    @patch('live_camera.adb')
    def test_dark_clip_does_not_pass_based_on_duration(self, adb, shell, decoded, movement):
        remote = '/sdcard/Movies/iFruit/iFruit-123.mp4'
        payload = b'clip'
        shell.return_value = hashlib.sha256(payload).hexdigest() + '  ' + remote
        decoded.return_value = ({'seconds': 5.95, 'frames': 119}, [])
        with tempfile.TemporaryDirectory() as root, patch('builtins.print'):
            path = Path(root) / 'dark.mp4'
            path.write_bytes(payload)
            with self.assertRaisesRegex(AssertionError, 'No motion detected in dark.*brighter'):
                live_camera.verify(Path(root), remote, 'dark')
            adb.assert_called_once_with('pull', remote, path)
            movement.assert_called_once_with(path, 119)


class ScreenCapture(unittest.TestCase):
    @patch("emulator.adb")
    def test_multiple_display_warning_before_png(self, adb):
        buffer = io.BytesIO()
        Image.new("RGB", (8, 4), "red").save(buffer, "PNG")
        png = buffer.getvalue()
        warning = b"[Warning] Multiple displays were found, but no display id was specified!\n"
        for data in (png, warning + png):
            adb.return_value = data
            self.assertEqual(emulator.screenshot().getpixel((2, 1)), (255, 0, 0))
            self.assertEqual(emulator.screen_png(), png)
        for broken in (warning, b"unexpected" + png, warning + b"x" * 4096 + png):
            adb.return_value = broken
            with self.assertRaises(ValueError):
                emulator.screen_png()


class SetupLayout(unittest.TestCase):
    @patch('live_camera.views')
    def test_wait_for_consecutive_stable_controls(self, views):
        def layout(y):
            return {'connectBtn': {'bounds': '[1,2][3,4]'},
                    'chkHaptics': {'bounds': f'[1,{y}][3,9]'}}

        views.side_effect = [layout(1), layout(4), {}, layout(4), layout(6), layout(6)]
        self.assertEqual(live_camera.stable_setup(), layout(6))
        self.assertEqual(views.call_count, 6)
        views.side_effect = [layout(i) for i in range(6)]
        with self.assertRaisesRegex(AssertionError, 'did not settle'):
            live_camera.stable_setup()


class RecordingDetails(unittest.TestCase):
    def test_hold_boundary_and_rounding(self):
        samples = [0, .25, .5, .750001, 1.250001]
        text = ('Recording details\n5 frames over 1.25 seconds\n'
                'Longest frame interval 500 ms at 0.75 s\n'
                'Intervals over 250 ms · 2\nExtra time beyond 250 ms · 250 ms')
        self.assertEqual(camera_emulator.check_details(text, samples), .5)
        for original, replacement in [('5 frames', '6 frames'), ('1.25', '1.35'),
                                      ('500 ms', '200 ms'), ('· 2\n', '· 20\n'),
                                      ('· 250 ms', '· 252 ms')]:
            with self.subTest(original=original), self.assertRaises(AssertionError):
                camera_emulator.check_details(text.replace(original, replacement), samples)

    def test_no_intervals(self):
        text = ('Recording details\n3 frames over 0.50 seconds\n'
                'Longest frame interval 250 ms at 0.00 s\nNo intervals over 250 ms')
        self.assertEqual(camera_emulator.check_details(text, [0, .25, .5]), .25)
        with self.assertRaises(AssertionError):
            camera_emulator.check_details(text.replace('No intervals', 'Intervals'), [0, .25, .5])

    @patch('live_camera.time.sleep')
    @patch('live_camera.emulator.screenshot')
    @patch('live_camera.subprocess.check_output')
    def test_replay_checks_visible_pixels(self, ffmpeg, capture, _sleep):
        layout = '<node class="android.widget.VideoView" bounds="[12,10][76,74]"/>'
        reference = Image.new('RGB', (64, 64))
        reference.paste('white', (0, 0, 32, 64))
        ffmpeg.return_value = reference.tobytes()
        screen = Image.new('RGB', (90, 90))
        capture.return_value = screen
        with self.assertRaisesRegex(AssertionError, 'Replay image mismatch'):
            live_camera.check_picture(Path('black.mp4'), layout)
        screen.paste(reference.rotate(180), (12, 10))
        with self.assertRaisesRegex(AssertionError, 'Replay image mismatch'):
            live_camera.check_picture(Path('inverted.mp4'), layout)
        screen.paste(reference, (12, 10))
        live_camera.check_picture(Path('match.mp4'), layout)


class SeekChecks(unittest.TestCase):
    def test_midpoint_uses_timestamps_and_distinguishes_the_opening(self):
        first = bytes([0, 180, 0, 180]) * 1024
        target = bytes([0, 0, 180, 180]) * 1024
        # Frame-count midpoint is still near the start of this uneven recording.
        frames = [first, first, first, first, target, first]
        stamps = [0, .12, .20, .39, 1.98, 3.8]
        self.assertEqual(live_camera.match_seek(stamps, frames, 2, target), (4, 1, 0))
        for image in (first, bytes(4096), target[::-1]):
            with self.assertRaises(AssertionError):
                live_camera.match_seek(stamps, frames, 2, image)
        with self.assertRaises(AssertionError):
            live_camera.match_seek(stamps, frames[:-1], 2, target)
        with self.assertRaises(AssertionError):
            live_camera.match_seek(stamps, [target] * 6, 2, target)
        with self.assertRaises(AssertionError):
            live_camera.match_seek(stamps, frames, .2, target)

    def test_inside_long_hold_only_the_nearest_picture_is_eligible(self):
        opening = bytes([0, 180, 0, 180]) * 1024
        before = bytes([0, 0, 180, 180]) * 1024
        after = bytes([180, 180, 0, 0]) * 1024
        stamps = [0, 1.5, 2.7, 3.8]
        frames = [opening, before, after, opening]
        self.assertEqual(live_camera.match_seek(stamps, frames, 2, before), (1, 1, 0))
        with self.assertRaises(AssertionError):
            live_camera.match_seek(stamps, frames, 2, after)

    def test_gap_affordance_belongs_to_this_file(self):
        layout = '<node resource-id="com.gta6.ifruit:id/clipGap" text="Review gap at 0:00.2"/>'
        live_camera.check_gap([0, .25, .75, 1.25], layout)
        live_camera.check_gap([0, .25, .5], '<node/>')
        with self.assertRaises(AssertionError):
            live_camera.check_gap([0, .25, .5], layout)
        with self.assertRaises(AssertionError):
            live_camera.check_gap([0, .25, .51], '<node/>')
        with self.assertRaises(AssertionError):
            live_camera.check_gap([0, .25, .75, 1.3], layout)


if __name__ == '__main__':
    unittest.main()
