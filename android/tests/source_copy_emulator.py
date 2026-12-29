"""Camera Pro PC copy through the pinned relay on a disposable Android emulator."""
import argparse
import json
import os
import re
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

from PIL import Image

import emulator
from camera_emulator import check_details, check_player, check_timing, choose, decode, dialog, picture, recording, require_avd, saved
from emulator import adb, shell, tap, views, wait_for


def marker_x(frame):
    # Sample a row through the yellow ball in the fixture's blue top half.
    xs = [x for x in range(128) if frame.getpixel((x, 52))[0] > 165]
    assert xs
    return (min(xs) + max(xs)) / 2


def markers(remote, count):
    with tempfile.TemporaryDirectory() as scratch:
        path = Path(scratch) / 'marker.mp4'
        adb('pull', remote, path)
        data = subprocess.check_output([
            'ffmpeg', '-v', 'error', '-xerror', '-i', path, '-vf', 'scale=128:128',
            '-enc_time_base', 'demux', '-fps_mode', 'passthrough', '-pix_fmt', 'rgb24',
            '-f', 'rawvideo', '-'])
    size = 128 * 128 * 3
    assert len(data) == count * size
    return [marker_x(Image.frombytes('RGB', (128, 128), data[i:i+size]))
            for i in range(0, len(data), size)]


def review_match(original, copy, stamps, recovered, replay, area, legacy=False):
    # The last and longest hold in the shared fixture affects both files.
    # Review both shorter phone-only holds on the two different clocks.
    gaps = [(round((b - a) * 1e6), a) for a, b in zip(stamps, stamps[1:]) if b - a > .45]
    shared = max(b - a for a, b in zip(recovered, recovered[1:])) > .9
    assert len(gaps) == (3 if shared else 1), gaps
    if shared:
        assert gaps[2][0] > gaps[0][0] > gaps[1][0], gaps
        print('Shared gap skipped', gaps.pop(), 'reviewing', gaps)
    if legacy:
        gaps = gaps[:1]
    phone = markers(original, len(stamps))
    pc = markers(copy, len(recovered))

    def clock(t):
        ticks = round(t * 1_000_000) // 10_000
        return f'{ticks // 6000}:{ticks // 100 % 60:02d}.{ticks % 100:02d}'

    for i, (gap, at) in enumerate(gaps):
        frames = round(gap / 80_000) - 1
        assert frames > 0
        # Resolve the marker cycle independently of the app's saved index.
        start, = [t for t, x in zip(recovered, pc)
                  if abs(t - at) < .7 and abs(x - phone[stamps.index(at)]) < 1]
        ui = views()
        count = f' {i + 1} of {len(gaps)}' if len(gaps) > 1 else ''
        length = '' if legacy else f' · {round(gap / 1000)} ms'
        info = ui['matchInfo'].get('text')
        expected = (f'Phone gap{count}{length} Phone {clock(at)} · PC {clock(start)} '
                    f'{frames} extra PC frames')
        assert ' '.join(info.split()) == expected, (info, expected)
        assert ('nextGap' in ui) == ('previousGap' in ui) == (len(gaps) > 1)
        emulator.capture('match-' + str(i + 1))
        for key, title, times, pixels, where in [
                ('playMatch', 'PC copy', recovered, pc, start),
                ('playPhoneMatch', 'Phone recording', stamps, phone, at)]:
            tap(views()[key])
            check_match_playback(title, where, times, pixels, replay, area,
                                 shared or key == 'playPhoneMatch', f'{key}-{i + 1}')
            assert views()['matchInfo'].get('text') == info
        if len(gaps) > 1:
            tap(views()['nextGap'])
    if len(gaps) > 1:
        assert '1 of 2' in views()['matchInfo'].get('text')
        tap(views()['previousGap'])
        assert '2 of 2' in views()['matchInfo'].get('text')
    print('Reviewed both tracks for', len(gaps), 'matched gaps')


def check_match_playback(title, start, times, pixels, replay, area, has_gap, label):
    # The positive button occupies the same location as Replay in the PC
    # player. Reading the hierarchy during playback can block until the end.
    # A fixed delay can expire before the decoder is ready. Tap as soon
    # as the blue background and yellow marker are visible in the player.
    def playing():
        image = emulator.screenshot().crop(area).resize((128, 128))
        row = [image.getpixel((x, 52)) for x in range(128)]
        yellow = sum(r > 165 and g > 150 and b < 100 for r, g, b in row)
        return yellow >= 12 and sum(b > 130 and r < 65 for r, g, b in row) > 80

    wait_for(playing, timeout=4)
    tap(replay)
    text = dialog()
    emulator.capture('match-paused-' + label)
    labels = [n.get('text') for n in ET.fromstring(text).iter('node') if n.get('text')]
    assert title in labels and 'play' in [v.lower() for v in labels] and ('clipGap' in text) == has_gap, labels
    minutes, seconds = re.search(r'text="(\d+):(\d+) / ', text).groups()
    elapsed = int(minutes) * 60 + int(seconds)
    video = next(n for n in ET.fromstring(text).iter('node') if n.get('class') == 'android.widget.VideoView')
    bounds = tuple(map(int, re.findall(r'\d+', video.get('bounds'))))
    paused = marker_x(emulator.screenshot().crop(bounds).resize((128, 128)).convert('RGB'))
    # At 80 ms per frame a picture can straddle a clock boundary. Keep the
    # window shorter than one cycle. A stale 250 ms player tick can fail this.
    candidates = [t for t, x in zip(times, pixels) if abs(x - paused) < 1]
    matches = [t for t in candidates if elapsed - .12 <= t < elapsed + 1.12]
    assert len(matches) == 1, (elapsed, candidates)
    shown, = matches
    assert start - 1.12 <= shown < start + .25, (start, shown, elapsed)
    print('Matched', title, 'gap at', start, 's and paused picture at', shown, 's')
    choose('close')
    wait_for(lambda: 'Compare recordings' in dialog())


def compare_versions(original, copy, stamps, recovered, *, match=False, interrupted=False, legacy=False):
    require_avd()
    wait_for(lambda: views()['camReview'].get('enabled') == 'true')
    tap(views()['camReview'])
    text = dialog()
    assert 'Compare recordings' in text and 'Play phone recording' in text and 'Play PC copy' in text
    if interrupted:
        assert not any(key in text for key in ('playMatch', 'playPhoneMatch', 'matchInfo', 'nextGap', 'previousGap'))
    emulator.capture('versions')
    for title, samples in [('Phone recording', stamps), ('PC copy', recovered)]:
        check_timing(text, samples)
        choose('play ' + title.lower())
        wait_for(lambda: 'replay' in dialog().lower(), 20)
        assert title in dialog()
        check_player(samples)
        if match and title == 'PC copy':
            tree = ET.fromstring(dialog())
            player = next(n for n in tree.iter('node') if n.get('class') == 'android.widget.VideoView')
            area = tuple(map(int, re.findall(r'\d+', player.get('bounds'))))
            replay = next(n for n in tree.iter('node')
                          if n.get('text', '').lower() == 'replay')
        emulator.capture('played-' + title.split()[0])
        choose('details')
        details = dialog()
        check_details(details, samples)
        choose('done')
        choose('close')
        wait_for(lambda: 'Compare recordings' in dialog())
    if match:
        review_match(original, copy, stamps, recovered, replay, area, legacy)
    choose('done')
    assert {original, copy} <= saved()
    print('Compared both saved tracks, played both versions and checked their own details')


def large_text_versions(multiple):
    require_avd()
    previous = shell('settings get system font_scale')
    try:
        shell('settings put system font_scale 2.0')
        time.sleep(2)
        wait_for(lambda: 'camReview' in views(), 15)
        tap(views()['camReview'])
        scale = int(re.findall(r'density: (\d+)', shell('wm density'))[-1]) / 160
        controls = [('playPhone', 'Play phone recording'), ('playCopy', 'Play PC copy')]
        if multiple:
            controls += [('previousGap', 'Previous gap'), ('nextGap', 'Next gap')]
        controls += [('playPhoneMatch', 'Review original'), ('playMatch', 'Review PC copy')]
        for button, title in controls:
            for _ in range(5):
                node = views().get(button)
                if node is not None:
                    x, y, right, bottom = map(int, re.findall(r'\d+', node.get('bounds')))
                    if min(bottom - y, right - x) >= round(48 * scale):
                        break
                shell('input swipe 540 1590 540 1010 420')
            else:
                raise AssertionError(button)
            assert node.get('text') == title and node.get('enabled') == 'true'
            emulator.capture('large-' + button)
        choose('done')
        print('Both versions and matched playback accessible with 200% text')
    finally:
        if previous == 'null':
            shell('settings delete system font_scale')
        else:
            shell('settings put system font_scale ' + str(float(previous)))
        time.sleep(2)
        wait_for(lambda: 'camRecord' in views(), 15)


def check_status(ui, button, expected):
    status = ui['camCopyStatus']
    text = ' '.join(status.get('text').split())
    assert re.fullmatch(expected, text), (expected, text)
    assert ui['camRecord'].get('bounds') == button.get('bounds')
    assert ui['camRecord'].get('enabled') == 'true'
    assert ui['camRecord'].get('text') == 'Skip copy'
    assert ui['camRecord'].get('content-desc') == 'Original saved, skip PC copy'
    assert int(re.findall(r'\d+', status.get('bounds'))[-1]) <= int(re.findall(r'\d+', button.get('bounds'))[1])
    print('Stable controls and status', text)


def recover_pair(before):
    require_avd()
    wait_for(lambda: len(saved() - before) == 1)
    original, = saved() - before
    digest = shell('sha256sum', original)
    assert views()['camRecord'].get('text') == 'Skip copy'
    # 180 ms per picture on the test relay. Let a playable prefix arrive.
    time.sleep(4)
    shell('am force-stop ' + emulator.APP)
    assert saved() - before == {original}
    shell('am start -W -n ' + emulator.APP + '/.MainActivity')
    wait_for(lambda: 'camRecord' in views(), 15)
    ui = views()
    assert ui['camRecord'].get('text') == 'Recover'
    tap(ui['camRecord'])
    choose('save clip')
    wait_for(lambda: len(saved() - before) == 2)
    copy, = saved() - before - {original}
    assert digest == shell('sha256sum', original)
    stamps, recovered = decode(original, 'original'), decode(copy, 'recovered-copy')
    assert recovered[-1] < stamps[-1]
    assert max(b - a for a, b in zip(stamps, stamps[1:])) > .60
    assert max(b - a for a, b in zip(recovered, recovered[1:])) <= .25
    compare_versions(original, copy, stamps, recovered, interrupted=True)

    # Remove only the disposable emulator's just-recovered copy.
    assert re.fullmatch(r'/sdcard/Movies/iFruit/iFruit-[0-9]+[.]mp4', copy)
    shell('rm', copy)
    tap(views()['camReview'])
    choose('play pc copy')
    wait_for(lambda: 'Compare recordings' in dialog())
    choose('play phone recording')
    wait_for(lambda: 'replay' in dialog().lower(), 20)
    choose('close')
    choose('done')
    assert digest == shell('sha256sum', original)
    print('Recovered the correct pair. Deleting the copy left the original playable.')


def exercise(f, port, code, local, apk, *, slow=False, extended=False, expired=False,
             hold=None, recover=False, resume=None, packed=False, shared=False, previous=None):
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm dismiss-keyguard')
    adb('install', '--no-incremental', '-r', previous or apk)
    request = urllib.request.Request(local + '/secure-qr', method='POST',
                                     headers={'Origin': local, 'X-iFruit-Setup': '1'})
    with urllib.request.urlopen(request, timeout=5) as res:
        link = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=res.read()).decode().strip()
    host, = urllib.parse.parse_qs(urllib.parse.urlsplit(link).query)['host']
    assert host.startswith('https://127.0.0.1:')
    endpoint = 'tcp:' + host.rsplit(':', 1)[1]
    adb('reverse', endpoint, endpoint)
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    wait_for(lambda: 'connectBtn' in views())
    for _ in range(5):
        ui = views()
        if 'chkSourceCopy' in ui:
            break
        shell('input swipe 500 1770 500 950 400')
    assert ui['chkSourceCopy'].get('checked') == 'false'
    assert 'chkLongCopy' not in ui
    tap(ui['chkSourceCopy'])
    ui = views()
    assert ui['chkSourceCopy'].get('checked') == 'true'
    if 'chkLongCopy' not in ui:
        shell('input swipe 500 1770 500 1350 400')
        ui = views()
    assert ui['chkLongCopy'].get('checked') == 'false'
    if extended:
        tap(ui['chkLongCopy'])
        assert views()['chkLongCopy'].get('checked') == 'true'
    for _ in range(5):
        ui = views()
        if 'connectBtn' in ui:
            break
        shell('input swipe 500 950 500 1770 400')
    frames = [picture(49, i) for i in range(20)]
    if packed:
        # Alternate small ordinary frames and JPEGs with a removable APP14
        # payload. Both decode to the same moving marker sequence.
        padding = b'\xff\xee\x08\x02' + bytes(2048)
        frames = [frame[:20] + padding + frame[20:] if i % 2 else frame
                  for i, frame in enumerate(frames)]
    f.camera, f.frame_route, f.image = True, 49, frames[0]
    done = threading.Event()

    def animate():
        i = 0
        while not done.wait(.08):
            frame = frames[i % len(frames)]
            stamp = b'\xff\xef\x00\x14IFTS1:%012X' % (i * 80_000)
            f.image = frame[:12] + b'%08X' % f.frame_route + stamp + frame[20:]
            i += 1

    worker = threading.Thread(target=animate, daemon=True)
    worker.start()
    try:
        tap(ui['connectBtn'])
        wait_for(lambda: 'camRecord' in views(), timeout=14)
        if expired:
            require_avd()
            # This emulator is discarded after the take. Exercise the limit
            # notice at the largest standard Android text size.
            shell('settings put system font_scale 2.0')
            time.sleep(2)
            wait_for(lambda: 'camRecord' in views(), timeout=14)
        idle = views()
        assert 'camCopyStatus' not in idle
        button = idle['camRecord']
        before = saved()
        if expired:
            emulator.capture('large-idle')
        tap(button)
        if expired:
            time.sleep(2)
            emulator.capture('large-start')
            assert recording(button), 'Recording indicator obscured at start'
        if recover:
            # The recovered prefix should end before this late source gap.
            # Only the full original should offer a jump after restart.
            time.sleep(6)
            f.paused = True
            try:
                time.sleep(.72)
            finally:
                f.paused = False
            time.sleep(1.28)
        else:
            time.sleep(30 if expired else 32 if extended else 4 if slow else 2.5)
        emulator.capture('copy-window')
        assert recording(button)
        if expired:
            # Reuse the button coordinates. UIAutomator can wait until the
            # timer stops, so inspect the recording indicator on screen.
            tap(button)
            wait_for(lambda: len(saved() - before) == 1, 20)
            wait_for(lambda: views()['camReview'].get('enabled') == 'true', 20)
            assert 'camCopyStatus' not in views()
            original, = saved() - before
            stamps = decode(original, 'phone-only')
            assert stamps[-1] >= 30 and not f.bad_auth
            # Build 57 also saved the original, but reported an ordinary
            # deadline as a failed request. Require evidence from this process.
            pid = shell('pidof', '-s', emulator.APP)
            assert pid.isdigit()
            logs = adb('logcat', '-d', '-b', 'main', '--pid=' + pid, '-v', 'raw',
                       'iFruit:I', '*:S').decode()
            assert 'Camera clip received=' in logs
            assert 'PC copy failed stage=' not in logs
            assert 'Camera copy recoveredUs=' not in logs
            print('Expired PC limit preserved the longer phone recording without a copy error')
            return
        if hold:
            # Withhold an interior interval on the phone only so the two
            # playback buttons must use different gap information.
            hold.touch()
            time.sleep(.72)
            hold.unlink()
            time.sleep(1.2)
            if shared:
                hold.touch()
                time.sleep(.48)
                hold.unlink()
                time.sleep(1.2)
                # Withhold upstream of both recordings, then restore movement.
                hold.with_suffix('.both').touch()
                time.sleep(1.12)
                hold.with_suffix('.both').unlink()
                time.sleep(1.2)
            # Also withhold the tail through Stop.
            hold.touch()
            time.sleep(1.2)
        tap(button)
        if resume:
            wait_for(lambda: resume.with_suffix('.skip').exists(), 10)
            time.sleep(.3)
            emulator.capture('copy-retry')
            check_status(views(), button, 'Original saved Reconnecting to PC…')
            wait_for(lambda: resume.with_suffix('.accepted').exists(), 6)
            time.sleep(.35)
            emulator.capture('copy-resumed')
            count = int(resume.read_text())
            check_status(views(), button, f'Original saved PC copy resumed · {900 // count}%')
        if recover:
            recover_pair(before)
            return
        if hold:
            # Android can still accept a final picture after input tap returns.
            # Keep delivery interrupted until the original is saved. The PC
            # capture continues upstream of this test-only delivery gate.
            wait_for(lambda: bool(saved() - before), timeout=20)
            hold.unlink()
        if slow:
            # The original has been sealed. Dropping control permission on this
            # same camera route must not discard the already-recorded pictures.
            wait_for(lambda: len(saved() - before) == 1)
            assert views()['camRecord'].get('text') == 'Skip copy'
            f.view_only = True
            try:
                wait_for(lambda: 'camRecord' not in views(), timeout=5)
                time.sleep(.5)
            finally:
                f.view_only = False
            wait_for(lambda: 'camRecord' in views())
            assert views()['camRecord'].get('text') == 'Skip copy' or len(saved() - before) == 2, \
                'Lost the PC copy when live controls were briefly unavailable'
        wait_for(lambda: len(saved() - before) == 2, timeout=60 if extended else 20)
        wait_for(lambda: 'camCopyStatus' not in views())
        original, copy = sorted(saved() - before)
        stamps = decode(original, 'original')
        recovered = decode(copy, 'pc-copy')
        assert recovered[-1] >= stamps[-1] * .8
        assert all(abs(t - round(t / .08) * .08) < .001 for t in recovered)
        if resume:
            count = int(resume.read_text())
            skip = int(resume.with_suffix('.skip').read_text())
            assert skip == 7 and len(recovered) == count, (count, skip, len(recovered))
            assert all(abs(b - a - .08) < .001 for a, b in zip(recovered, recovered[1:]))
            print('Resumed after', skip, 'complete pictures and verified all', count, 'timestamps')
            compare_versions(original, copy, stamps, recovered)
        if hold:
            assert max(b - a for a, b in zip(stamps, stamps[1:])) > .60
            largest = max(b - a for a, b in zip(recovered, recovered[1:]))
            assert (largest > 1 if shared else largest <= .25), largest
            assert .8 <= recovered[-1] - stamps[-1] <= 1.6, (stamps[-1], recovered[-1])
        if previous:
            require_avd()
            hashes = shell('sha256sum', original, copy)
            shell('am force-stop ' + emulator.APP)
            adb('install', '--no-incremental', '-r', apk)
            shell('am start -W -n ' + emulator.APP + '/.MainActivity')
            wait_for(lambda: 'camRecord' in views(), 15)
            assert shell('sha256sum', original, copy) == hashes
            print('Upgrade preserved the paired clips and reconnected')
        if hold or packed:
            compare_versions(original, copy, stamps, recovered, match=bool(hold), legacy=bool(previous))
        if hold:
            large_text_versions(shared and not previous)
        if extended:
            assert recovered[-1] > 30
        assert not f.bad_auth
        if slow:
            before = saved()
            tap(views()['camRecord'])
            time.sleep(3)
            tap(button)
            wait_for(lambda: len(saved() - before) >= 1)
            original, = saved() - before
            digest = shell('sha256sum', original)
            ui = views()
            check_status(ui, button, r'Original saved PC copy · [0-9]{1,2}%')
            skip = ui['camRecord']
            assert skip.get('text') == 'Skip copy' and skip.get('enabled') == 'true'
            tap(skip)
            wait_for(lambda: views()['camRecord'].get('content-desc') == 'Record silent game video')
            assert saved() - before == {original}
            assert shell('sha256sum', original) == digest
            assert 'camCopyStatus' not in views()
            stamps = decode(original, 'skipped-copy-original')
            tap(views()['camReview'])
            wait_for(lambda: 'replay' in dialog().lower(), 15)
            assert 'Last clip' in dialog()
            choose('details')
            check_timing(dialog(), stamps)
            choose('done')
            choose('close')
            print('Skipping the next copy cleared the old comparison')
            # A real camera change during download invalidates the copy, even
            # if the new page is also a camera with live controls.
            before = saved()
            tap(views()['camRecord'])
            time.sleep(4)
            tap(button)
            wait_for(lambda: len(saved() - before) == 1)
            original, = saved() - before
            digest = shell('sha256sum', original)
            assert views()['camRecord'].get('text') == 'Skip copy'
            f.frame_route = 50
            wait_for(lambda: views().get('camRecord', {}).get('content-desc') == 'Record silent game video')
            assert saved() - before == {original}
            assert shell('sha256sum', original) == digest
            decode(original, 'changed-camera-original')
        # Automatic camera exit closes the recording without a second save.
        before = saved()
        tap(views()['camRecord'])
        time.sleep(1.6)
        f.camera, f.frame_route = False, 51
        wait_for(lambda: len(saved() - before) == 1)
        wait_for(lambda: 'camRecord' not in views())
        path, = saved() - before
        decode(path, 'interrupted-original')
        if packed:
            # Leaving Camera keeps the portrait subscription open. End it
            # before shutting down the managed relay or it may never log.
            require_avd()
            shell('am force-stop ' + emulator.APP)
            request = urllib.request.Request(local + '/camera-trace', method='POST',
                                             headers={'Origin': local, 'X-iFruit-Setup': '1'})

            def completed():
                with urllib.request.urlopen(request, timeout=3) as response:
                    return any(report['decisions'] for report in json.load(response))

            wait_for(completed)
    finally:
        done.set()
        worker.join(2)


def tail_overlay(temp, hold):
    source = emulator.ROOT / 'pengvin/ifruit-companion/native/stream.go'
    text = source.read_text()
    marker = 'flow.capture.observe(part, route)'
    assert text.count(marker) == 1 and text.count('import (') == 1
    text = text.replace('import (', 'import (\n    "os"')
    both = json.dumps(str(hold.with_suffix('.both').resolve()))
    text = text.replace(marker, f'if _, err := os.Stat({both}); err == nil {{ continue }}\n ' + marker)
    path = json.dumps(str(hold.resolve()))
    text = text.replace(marker, marker + f'\n if _, err := os.Stat({path}); err == nil {{ continue }}')
    helper = temp / source.name
    helper.write_text(text)
    overlay = temp / 'overlay.json'
    overlay.write_text(json.dumps({'Replace': {str(source): str(helper)}}))
    return overlay


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--packed', action='store_true', help='mix packed and ordinary pictures on one connection')
    mode.add_argument('--limit', action='store_true', help='record past the 30-second PC limit at 200% text')
    mode.add_argument('--long', action='store_true', help='verify a PC copy past the default 30 seconds')
    mode.add_argument('--recover', action='store_true', help='recover an interrupted PC copy and review both files')
    mode.add_argument('--slow', action='store_true', help='delay the test relay to exercise Skip copy')
    mode.add_argument('--resume', action='store_true', help='cut the connection during picture eight')
    mode.add_argument('--upgrade-match', type=Path, metavar='APK',
                      help='record a pair with build 63 or 64, then review its shortcut after upgrading')
    mode.add_argument('--shared-gap', action='store_true', help='skip a longer pause shared by both copies')
    mode.add_argument('--tail', action='store_true', help='withhold the last 1.2 seconds of live delivery')
    args = parser.parse_args()
    if args.packed:
        os.environ.update(IFRUIT_CAMERA_PACK='1', IFRUIT_CAMERA_TRACE='1')

        def check_log(log):
            reports = re.findall(r'camera pack=zeros-v1 packed=(\d+) saved=(\d+)', log)
            total = sum(int(n) for n, _ in reports)
            saved_bytes = sum(int(n) for _, n in reports)
            assert total >= 10 and saved_bytes > total * 1900, (total, saved_bytes)
            print('Relay packed', total, 'pictures and saved', saved_bytes, 'bytes')

        emulator.main(lambda *values: exercise(*values, packed=True), check_log=check_log)
    elif args.resume:
        # The real HTTPS relay returns a short body with the original Content-Length.
        # Interrupt a JPEG, not just the boundary between two pictures.
        source = emulator.ROOT / 'pengvin/ifruit-companion/native/camera_copy.go'
        text = source.read_text()
        marker = 'if _, err := w.Write(jpg); err != nil {'
        assert text.count(marker) == 1
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = root / 'resume'
            left, right = text.rsplit('for _, jpg := range frames {', 1)
            text = left + 'for index, jpg := range frames {' + right
            inject = """
            if send.transfer != nil {
                if r.Header.Get(resumeHeader) == "ready" && index == 7 {
                    os.WriteFile(PATH, []byte(strconv.Itoa(len(frames))), 0600)
                    w.Write(jpg[:len(jpg)/2])
                    return
                }
                if r.Header.Get(resumeHeader) != "ready" && index == 0 {
                    os.WriteFile(PATH+".skip", []byte(r.Header.Get(resumeHeader)), 0600)
                    time.Sleep(2800 * time.Millisecond)
                }
                if r.Header.Get(resumeHeader) != "ready" && index == 2 {
                    // Keep the UI stable for accessibility inspection below the 3.5 s read timeout.
                    http.NewResponseController(w).Flush()
                    os.WriteFile(PATH+".accepted", []byte("2"), 0600)
                    time.Sleep(2800 * time.Millisecond)
                }
            }
            """.replace('PATH', json.dumps(str(evidence)))
            helper = root / source.name
            helper.write_text(text.replace('import (', 'import (\n    "os"').replace(marker, inject + marker))
            overlay = root / 'overlay.json'
            overlay.write_text(json.dumps({'Replace': {str(source): str(helper)}}))
            os.environ['GOFLAGS'] = f'-overlay={overlay}'
            emulator.main(lambda *values: exercise(*values, resume=evidence))
    elif args.tail or args.shared_gap or args.upgrade_match:
        with tempfile.TemporaryDirectory() as tmp:
            hold = Path(tmp) / 'hold'
            os.environ['GOFLAGS'] = f'-overlay={tail_overlay(Path(tmp), hold)}'
            emulator.main(lambda *values: exercise(*values, hold=hold, shared=not args.tail,
                                                   previous=args.upgrade_match))
    elif not (args.slow or args.recover):
        emulator.main(lambda *values: exercise(*values, extended=args.long, expired=args.limit))
    else:
        # Apply only to the disposable test helper. Leave the signed app unchanged.
        source = emulator.ROOT / 'pengvin/ifruit-companion/native/camera_copy.go'
        text = source.read_text()
        loop = 'for _, jpg := range frames {'
        assert text.count(loop) == 2
        with tempfile.TemporaryDirectory() as tmp:
            overlay, helper = Path(tmp) / 'overlay.json', Path(tmp) / source.name
            left, right = text.rsplit(loop, 1)
            # A constantly changing percentage keeps UIAutomator waiting for
            # idle until the transfer is already over. Give it stable windows
            # during real reads, without exceeding the socket's read timeout.
            helper.write_text(left + """for index, jpg := range frames {
                if index == 5 || index == 18 {
                    http.NewResponseController(w).Flush()
                    time.Sleep(2500 * time.Millisecond)
                }
                time.Sleep(180 * time.Millisecond)
            """ + right)
            overlay.write_text(json.dumps({'Replace': {str(source): str(helper)}}))
            os.environ['GOFLAGS'] = f'-overlay={overlay}'
            emulator.main(lambda *values: exercise(*values, slow=True, recover=args.recover))
