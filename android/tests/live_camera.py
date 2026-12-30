"""Exercise the signed app against an isolated game already in camera mode."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shlex
import statistics
import subprocess
import sys
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

from PIL import Image

import emulator
from camera_emulator import check_details, choose, dialog, recording, require_avd, saved
from emulator import APP, adb, shell, tap, views, wait_for

sys.path.insert(0, str(emulator.ROOT / 'scripts/benchmark'))
from clips import decoded, movement


def check_target(local, expected):
    with urllib.request.urlopen(local + '/network', timeout=5) as res:
        address = json.load(res)['android']['address']
    if not address or 'https://' + address != expected:
        raise ValueError('Check the isolated relay and secure Android origin')


def desktop(local, path):
    req = urllib.request.Request(local + path, method='POST',
                                 headers={'Origin': local, 'X-iFruit-Setup': '1'})
    with urllib.request.urlopen(req, timeout=5) as res:
        return res.read()


def stable_setup():
    # A first-boot resource overlay can still move controls after the
    # intent has opened Setup. Wait for two matching layouts before tapping.
    last = None
    for _ in range(6):
        ui = views()
        if 'connectBtn' in ui and 'chkHaptics' in ui:
            bounds = tuple(ui[name].get('bounds') for name in ('connectBtn', 'chkHaptics'))
            if bounds == last:
                return ui
            last = bounds
        else:
            last = None
    raise AssertionError('Setup layout did not settle')


def upgrade(previous, apk):
    """Exercise a legacy header-auth pairing before switching to the game QR."""
    require_avd()
    # 10.0.2.2 is the emulator's alias for desktop loopback. This server
    # only accepts the test credentials built into emulator.Fixture.
    with emulator.fixture() as fixture:
        adb('install', '--no-incremental', previous)
        launch = ['am', 'start', '-W', '-n', APP + '/.MainActivity']
        address = 'http://10.0.2.2:' + str(fixture.server_port)
        shell(*launch, '--es', 'host', address, '--es', 'token', 'fixture-0123456789', '--es', 'pin', '1234')
        ui = stable_setup()
        assert ui['hostInput'].get('text') == address and not fixture.polls
        assert ui['chkHaptics'].get('checked') == 'true'
        tap(ui['chkHaptics'])
        assert views()['chkHaptics'].get('checked') == 'false'
        tap(views()['connectBtn'])
        wait_for(lambda: fixture.streams and fixture.polls, 15)
        assert 'handle' in views() and not fixture.bad_auth
        print('Earlier APK connected to the isolated fixture')
        adb('install', '--no-incremental', '-r', apk)
        fixture.polls.clear()
        count = fixture.streams
        shell(*launch)
        wait_for(lambda: fixture.streams > count and fixture.polls, 15)
        assert 'handle' in views() and not fixture.bad_auth
        shell('am force-stop ' + APP)
        print('Signed upgrade reconnected with saved credentials')


def bundled_apk(scratch, local, pinned):
    apk = scratch / 'iFruitCompanion.apk'
    with urllib.request.urlopen(local + '/' + apk.name, timeout=10) as res:
        data = res.read()
    if data != pinned.read_bytes():
        raise ValueError('The running game served a different APK')
    apk.write_bytes(data)
    return apk


def check_installed(digest):
    require_avd()
    package = shell('pm path ' + APP).removeprefix('package:')
    assert shell('sha256sum', shlex.quote(package)).split()[0] == digest
    assert not adb('reverse', '--list').strip()
    print('Installed exact bundled APK', digest)


def connect(scratch, local, expected, previous=None, *, early=False, pinned=None):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm dismiss-keyguard')
    if pinned is None:
        pinned = emulator.ROOT / 'pengvin/ifruit-companion/native/assets/iFruitCompanion.apk'
    apk = bundled_apk(scratch, local, pinned)
    digest = hashlib.sha256(apk.read_bytes()).hexdigest()
    if previous is None:
        adb('install', '--no-incremental', apk)
    else:
        upgrade(previous, apk)
    check_installed(digest)
    check_target(local, expected)
    qr = desktop(local, '/secure-qr')
    link = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=qr,
                                   stderr=subprocess.DEVNULL).decode().strip()
    url = urllib.parse.urlsplit(link)
    if (url.scheme, url.netloc, urllib.parse.parse_qs(url.query).get('host')) != ('ifruit', 'pair', [expected]):
        raise ValueError('Unexpected game pairing target')
    # Keep the one-time QR out of process arguments, diagnostics and files.
    command = 'am start -W -n ' + APP + '/.MainActivity -a android.intent.action.VIEW -d ' + shlex.quote(link)
    subprocess.run([emulator.ADB, '-s', emulator.SERIAL, 'shell', '-T'], input=(command + '\n').encode(),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True, timeout=20)
    ui = stable_setup()
    if previous is not None:
        assert ui['chkHaptics'].get('checked') == 'false'
        print('Previous haptics preference retained on secure pairing screen')
    for name in ('chkVolumeRecord', 'chkVolumeShutter', 'chkSourceCopy'):
        button = scroll(name)
        assert button.get('checked') == 'false', name
        tap(button)
        assert views()[name].get('checked') == 'true', name
    if early:
        spinner = scroll('cameraPacing')
        assert any(n.get('text') == 'Follow PC' for n in spinner.iter('node'))
        tap(spinner)
        choose('early pacing')
        spinner = views()['cameraPacing']
        assert any(n.get('text') == 'Early pacing' for n in spinner.iter('node'))
    tap(scroll('connectBtn', up=True))
    wait_for(lambda: 'camRecord' in views(), 20)
    print('Paired, game camera visible')
    if early:
        for restart in (False, True):
            if restart:
                shell('am force-stop ' + APP)
                shell('am start -W -n ' + APP + '/.MainActivity')
                wait_for(lambda: 'camRecord' in views(), 20)
            tap(views()['camGyroGear'])
            assert 'Camera pacing · early' in dialog()
            choose('ok')
        print('Early pacing confirmed before and after reconnect')


def scroll(name, up=False):
    for _ in range(6):
        button = views().get(name)
        if button is not None:
            return button
        shell('input swipe 500 950 500 1770 400' if up else 'input swipe 500 1770 500 950 400')
    raise AssertionError(name)


def record(interrupt=False):
    button = views()['camRecord']
    tap(button)
    time.sleep(1.5)
    assert recording(button), 'Missing recording indicator'
    # Put the midpoint near the far end of the pan, away from the opening.
    for start, end in ((200, 760), (240, 670), (670, 240), (760, 200)):
        shell('input', 'swipe', start, 600, end, 600, 750)
    assert recording(button), 'Recording stopped during pan'
    shell('am force-stop ' + APP if interrupt else 'input keyevent KEYCODE_VOLUME_DOWN')


def verify(scratch, remote, label):
    if not re.fullmatch('/sdcard/Movies/iFruit/iFruit-[0-9]+[.]mp4', remote):
        raise ValueError('Unexpected video name')
    path = scratch / (label + '.mp4')
    adb('pull', remote, path)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    assert shell('sha256sum', remote).split()[0] == digest
    stats, packets = decoded(path)
    stats['changes'] = movement(path, stats['frames'])
    print(json.dumps(stats))
    assert stats['seconds'] > 2, f'{label} ended within two seconds'
    assert stats['changes'] > 0, (f'No motion detected in {label}. Check the pan and try '
                                  'a brighter scene with detail away from the vehicle.')
    return digest, [t / 1e6 for t, _ in packets]


def check_picture(path, layout):
    # Completion seeks back to the first frame. Compare luma structure
    # rather than assuming that the emulator and FFmpeg use the same range.
    player, = (e for e in ET.fromstring(layout).iter('node')
               if e.get('class') == 'android.widget.VideoView')
    bounds = tuple(map(int, re.findall(r'\d+', player.get('bounds'))))
    first = subprocess.check_output([
        'ffmpeg', '-v', 'error', '-xerror', '-i', path, '-frames:v', '1', '-vf', 'scale=64:64',
        '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'])
    expected = Image.frombytes('RGB', (64, 64), first).convert('L').tobytes()
    assert statistics.pstdev(expected) > 3, 'Choose a scene with visible detail'
    best = 0
    for _ in range(5):
        actual = emulator.screenshot().crop(bounds).resize((64, 64)).convert('L').tobytes()
        if statistics.pstdev(actual) > 3:
            best = max(best, statistics.correlation(expected, actual))
            if best >= .90:
                print('Replay picture correlation', path.stem, round(best, 4))
                return
        time.sleep(.4)
    raise AssertionError(('Replay image mismatch', path.stem, best))


def check_gap(stamps, layout):
    # The phone and PC copy may have different starting points and gaps.
    gaps = [round((b - a) * 1e6) for a, b in zip(stamps, stamps[1:])]
    buttons = [n for n in ET.fromstring(layout).iter('node')
               if n.get('resource-id', '').endswith(':id/clipGap')]
    if max(gaps) <= 250_000:
        assert not buttons, 'Unexpected jump on a smooth recording'
        return
    assert len(buttons) == 1, 'Missing gap button'
    label = buttons[0].get('text')
    match = re.fullmatch(r'Review gap at (\d+):(\d+\.\d)', label)
    at = stamps[gaps.index(max(gaps))]
    assert match and -.001 <= at - (int(match[1]) * 60 + float(match[2])) <= .101, (label, at)


def match_seek(stamps, frames, target, actual):
    """Require a new picture near the requested time, independent of slider text."""
    assert len(stamps) == len(frames) and stamps[0] == 0 < target < stamps[-1]
    assert statistics.pstdev(actual) > 3 and statistics.pstdev(frames[0]) > 3
    opening = statistics.correlation(frames[0], actual)
    closest = min(range(len(stamps)), key=lambda i: abs(stamps[i] - target))
    # Millisecond seeking and the decoder can pick either neighboring picture.
    # Include the nearest sample if the midpoint falls inside a long hold.
    candidates = [(statistics.correlation(frame, actual), i)
                  for i, frame in enumerate(frames) if i > 0
                  and (i == closest or abs(stamps[i] - target) <= .10)
                  and statistics.pstdev(frame) > 3]
    assert candidates, 'Missing detailed pictures near the seek time'
    score, index = max(candidates, key=lambda pair: (pair[0], -abs(stamps[pair[1]] - target)))
    assert score >= .90 and score - opening >= .02, ('Indistinct seek', target, score, opening)
    return index, score, opening


def check_seek(path, stamps, layout):
    ui = {n.get('resource-id', '').split('/')[-1]: n for n in ET.fromstring(layout).iter('node')}
    seek = ui['clipSeek']
    assert seek.get('enabled') == 'true' and seek.get('content-desc') == 'Playback position'
    bounds = tuple(map(int, re.findall(r'\d+', ui['clipVideo'].get('bounds'))))
    # SeekBar's midpoint is independent of its symmetric thumb padding.
    # Use the actual track duration including the final sample, not frame count.
    duration = float(subprocess.check_output([
        'ffprobe', '-v', 'error', '-show_entries', 'stream=duration', '-of', 'csv=p=0', path]))
    raw = subprocess.check_output([
        'ffmpeg', '-v', 'error', '-xerror', '-i', path, '-vf', 'scale=64:64', '-enc_time_base', 'demux', '-fps_mode', 'passthrough',
        '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'])
    size = 64 * 64 * 3
    assert len(raw) == size * len(stamps)
    frames = [Image.frombytes('RGB', (64, 64), raw[i:i + size]).convert('L').tobytes()
              for i in range(0, len(raw), size)]
    tap(seek)
    paused = dialog()
    assert any(n.get('text', '').lower() == 'play' for n in ET.fromstring(paused).iter('node'))
    actual = emulator.screenshot().crop(bounds).resize((64, 64)).convert('L').tobytes()
    i, score, first = match_seek(stamps, frames, duration / 2, actual)
    print('Paused seek', path.stem, json.dumps(dict(target=duration / 2, matched=stamps[i],
                                                   correlation=round(score, 4), opening=round(first, 4))))


def play(title, stamps, path):
    wait_for(lambda: 'replay' in dialog().lower(), 30)
    layout = dialog()
    assert title in layout
    check_picture(path, layout)
    check_gap(stamps, layout)
    check_seek(path, stamps, layout)
    choose('details')
    text = dialog()
    check_details(text, stamps)
    choose('done')
    choose('close')
    print('Completed replay and checked details for', title)


def exercise(scratch):
    require_avd()
    assert not saved()
    record()
    wait_for(lambda: len(saved()) == 2, 35)
    original, copy = sorted(saved())
    first, phone_pts = verify(scratch, original, 'phone')
    second, copy_pts = verify(scratch, copy, 'pc')
    assert copy_pts[-1] >= 0.8 * phone_pts[-1]
    tap(views()['camReview'])
    wait_for(lambda: 'Compare recordings' in dialog())
    for title, stamps, label in [('Phone recording', phone_pts, 'phone'), ('PC copy', copy_pts, 'pc')]:
        choose('play ' + title.lower())
        play(title, stamps, scratch / (label + '.mp4'))
        wait_for(lambda: 'Compare recordings' in dialog())
    choose('done')
    require_avd()
    before = saved()
    record(interrupt=True)
    assert saved() == before
    assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
    shell('am start -W -n ' + APP + '/.MainActivity')
    wait_for(lambda: 'camRecord' in views(), 20)
    button = views()['camRecord']
    assert button.get('content-desc') == 'Recover interrupted recording'
    tap(button)
    assert 'Interrupted recording' in dialog()
    choose('save clip')
    wait_for(lambda: len(saved() - before) == 1, 20)
    recovered, = saved() - before
    _, stamps = verify(scratch, recovered, 'recovered')
    tap(views()['camReview'])
    play('Last clip', stamps, scratch / 'recovered.mp4')
    assert saved() == before | {recovered}
    assert shell('sha256sum', original).split()[0] == first
    assert shell('sha256sum', copy).split()[0] == second
    assert not adb('reverse', '--list').strip()
    print('Recovered draft and verified earlier files unchanged')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--isolated-game', required=True, metavar='HTTPS_ORIGIN',
                        help='Expected secure Android origin of the test game')
    parser.add_argument('--desktop-port', type=int, default=18767)
    parser.add_argument('--early-pacing', action='store_true',
                        help='Request early pacing and check the PC response across restart')
    parser.add_argument('--upgrade-from', type=Path,
                        help='Trusted earlier signed APK to install before the bundled update')
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit('Run with Python checks enabled')
    local = f'http://127.0.0.1:{args.desktop_port}'
    check_target(local, args.isolated_game)
    with emulator.disposable_avd() as directory:
        connect(directory, local, args.isolated_game, args.upgrade_from, early=args.early_pacing)
        exercise(directory)
