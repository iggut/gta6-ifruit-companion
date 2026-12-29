"""Keep one disposable Android device paired across three isolated game launches."""
import argparse
import hashlib
from pathlib import Path
import time

from camera_emulator import recording, require_avd, saved
from emulator import APP, adb, disposable_avd, shell, tap, views, wait_for
from live_camera import bundled_apk, check_installed, check_target, connect, record, verify
from clips import video_deltas


def check_files(clips):
    if saved() != set(clips):
        raise AssertionError('Unexpected recording list')
    for path, expected in clips.items():
        if shell('sha256sum', path).split()[0] != expected:
            raise AssertionError('Earlier recording changed')


def long_pan():
    button = views()['camRecord']
    tap(button)
    start = time.monotonic()
    time.sleep(2)
    assert recording(button)
    while time.monotonic() - start < 72:
        for x, end in ((200, 760), (240, 670), (670, 240), (760, 200)):
            shell('input', 'swipe', x, 600, end, 600, 750)
    assert recording(button)
    shell('input keyevent KEYCODE_VOLUME_DOWN')


def check_long(path, stamps):
    if stamps[-1] < 70:
        raise AssertionError('Long recording ended early')
    deltas = video_deltas(path, len(stamps))
    changes = sum(t > 60 and delta > 3 * 1024
                  for t, delta in zip(stamps[1:], deltas, strict=True))
    if not changes:
        raise AssertionError('No motion detected after the PC limit')
    print('Changed frames after 60 seconds', changes)


def capture(scratch, clips, stage, *, long=False):
    require_avd()
    check_files(clips)
    if long:
        long_pan()
    else:
        record()
    # Camera Pro publishes the original before it starts saving the PC copy.
    labels = ['phone'] if long else ['phone', 'pc']
    wait_for(lambda: len(saved() - clips.keys()) >= len(labels), 50)
    for path, label in zip(sorted(saved() - clips.keys()), labels, strict=True):
        name = stage + '-' + label
        digest, stamps = verify(scratch, path, name)
        if long:
            check_long(scratch / (name + '.mp4'), stamps)
        clips[path] = digest
    check_files(clips)


def exercise(scratch, local, origin, previous, current, long):
    clips = {}
    check_target(local, origin)
    connect(scratch, local, origin, pinned=previous)
    capture(scratch, clips, 'previous')
    for stage, host in [('upgrade', current), ('rollback', previous)]:
        shell('am force-stop ' + APP)
        input(f'Close the game, {stage} the desktop plugin and reopen Camera. '
              'Press Enter when ready. ')
        require_avd()
        check_target(local, origin)
        apk = bundled_apk(scratch, local, host)
        if stage == 'upgrade':
            adb('install', '--no-incremental', '-r', apk)
        # Roll back only the desktop. Never reinstall or re-pair Android.
        check_installed(hashlib.sha256(current.read_bytes()).hexdigest())
        check_files(clips)
        shell('am start -W -n ' + APP + '/.MainActivity')
        wait_for(lambda: 'camRecord' in views(), 25)
        print('Reconnected with saved pairing after', stage)
        capture(scratch, clips, stage)
        if long and stage == 'upgrade':
            capture(scratch, clips, 'long', long=True)
    print('Verified', len(clips), 'recordings across all three launches')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--isolated-game', required=True, metavar='HTTPS_ORIGIN')
    parser.add_argument('--desktop-port', type=int, default=18767)
    parser.add_argument('--previous-apk', required=True, type=Path)
    parser.add_argument('--current-apk', required=True, type=Path)
    parser.add_argument('--long', action='store_true', help='Also record past the PC copy limit')
    args = parser.parse_args()
    if not __debug__:
        parser.error('Run with Python checks enabled')
    if args.previous_apk.read_bytes() == args.current_apk.read_bytes():
        parser.error('Choose two different trusted APKs')
    with disposable_avd() as directory:
        exercise(directory, f'http://127.0.0.1:{args.desktop_port}', args.isolated_game,
                 args.previous_apk, args.current_apk, args.long)
