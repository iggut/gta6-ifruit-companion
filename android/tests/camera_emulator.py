"""Record, play and independently decode clips from the bundled app in a disposable AVD."""
import argparse
import io
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time
import urllib.parse
import xml.etree.ElementTree as ET

from PIL import Image, ImageDraw
import emulator
from emulator import APP, adb, capture, posture, shell, tap, views, wait_for


def picture(route, step, shade=None):
    image = Image.new('RGB', (512, 1024), '#ff00ff')
    pen = ImageDraw.Draw(image)
    pen.rectangle((0, 0, 511, 255), fill='#143fb6')
    pen.rectangle((0, 256, 511, 511), fill='#12ac60')
    if shade is not None:
        pen.rectangle((32, 32, 95, 95), fill=(shade,) * 3)
    x = 40 + step * 18
    pen.ellipse((x, 165, x + 90, 255), fill='#ffdf25')
    buffer = io.BytesIO()
    image.save(buffer, format='JPEG')
    data = buffer.getvalue()
    if route is None:
        return data
    return data[:2] + b'\xff\xef\x00\x10IFRT1:%08X' % route + data[2:]


def recording(button):
    # The one-second timer can keep UIAutomator waiting for accessibility idle.
    x, y, right, bottom = map(int, re.findall(r'\d+', button.get('bounds')))
    tint = emulator.screenshot().crop((x, y, right, bottom)).convert('RGB')
    pixels = tint.get_flattened_data() if hasattr(tint, 'get_flattened_data') else tint.getdata()
    return sum(r > 160 and g < 75 and b < 100 for r, g, b in pixels) > tint.width * tint.height / 3


def saved():
    return set(shell('ls /sdcard/Movies/iFruit/*.mp4 2>/dev/null || true').splitlines())


def decode(path, label, *, phases=()):
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(os.environ.get('IFRUIT_SCREENSHOTS', tmp)) / (label + '.mp4')
        out.parent.mkdir(parents=True, exist_ok=True)
        adb('pull', path, str(out))
        metadata = json.loads(subprocess.check_output([
            'ffprobe', '-v', 'error', '-show_streams', '-show_packets', '-of', 'json', out]))
        stream, = metadata['streams']
        assert (stream['codec_name'], stream['width'], stream['height']) == ('h264', 512, 512)
        stamps = [float(p['pts_time']) for p in metadata['packets']]
        assert stamps[0] == 0 and stamps[-1] >= 1.0 and all(b > a for a, b in zip(stamps, stamps[1:])), stamps
        if label in ('manual', 'delayed-stop', 'route-change', 'background'):
            # A long previous interval must not turn into a frozen last frame.
            final = float(metadata['packets'][-1]['duration_time'])
            assert abs(final - 1 / 30) < .001, (label, final)
        if label in ('manual', 'route-change'):
            # Missed draws may skip ticks, but arrival jitter must not shift the host timeline.
            gaps = [b - a for a, b in zip(stamps[1:], stamps[2:])]
            assert len(gaps) >= 10
            assert all(abs(gap - round(gap / .08) * .08) < .001 for gap in gaps), gaps
        frames = subprocess.check_output(['ffmpeg', '-v', 'error', '-xerror', '-i', out,
                                          '-vf', 'scale=32:32', '-enc_time_base', 'demux', '-fps_mode', 'passthrough',
                                          '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'])
        size = 32 * 32 * 3
        assert len(frames) == len(stamps) * size
        seen = set()
        segments = []
        for pos in range(0, len(frames), size):
            frame = Image.frombytes('RGB', (32, 32), frames[pos:pos+size])
            r, g, b = frame.getpixel((15, 2))
            assert b > 140 and r < 60, 'not the viewfinder'
            r, g, b = frame.getpixel((15, 30))
            assert g > 125 and r < 60, 'lower panel or wrong orientation'
            # A flat yellow marker has many equally bright pixels. Compression
            # noise can move the brightest pixel even in a still picture.
            yellow = [x for x in range(32) if frame.getpixel((x, 13))[0] > 160]
            assert yellow, ('missing marker', pos // size)
            marker = (yellow[0] + yellow[-1]) // 2
            seen.add(marker)
            if phases:
                rgb = frame.getpixel((4, 4))
                matches = [n for n in phases if all(abs(c - n) < 18 for c in rgb)]
                assert len(matches) == 1, (pos // size, rgb)
                phase, = matches
                if not segments or segments[-1][0] != phase:
                    segments.append((phase, set()))
                segments[-1][1].add(marker)
        if phases:
            assert tuple(n for n, _ in segments) == phases, 'missing or reordered window transition'
            assert all(len(points) >= 3 for _, points in segments), 'frozen phase'
            print('Marker positions per phase', [len(points) for _, points in segments])
        assert len(seen) >= 3, 'frozen clip'
        print(label, len(stamps), 'frames,', stamps[-1], 'seconds,', len(seen), 'marker positions')
        return stamps


def check_timing(text, samples):
    # ffprobe and the Android extractor can round a timestamp differently.
    spans = re.findall(r'(\d+) frames over ([0-9.]+) seconds', text)
    assert any(int(count) == len(samples) and abs(float(span) - samples[-1]) <= .0051
               for count, span in spans), spans


def check_details(text, stamps):
    assert 'Recording details' in text
    check_timing(text, stamps)
    gaps = [round((b - a) * 1_000_000) for a, b in zip(stamps, stamps[1:])]
    pauses = sum(g > 250_000 for g in gaps)
    if pauses:
        assert int(re.search(r'Intervals over 250 ms · (\d+)', text)[1]) == pauses
        excess = int(re.search(r'Extra time beyond 250 ms · (\d+) ms', text)[1])
        assert abs(excess - sum(max(0, g - 250_000) for g in gaps) / 1000) <= 1
    else:
        assert 'No intervals over 250 ms' in text
    interval = int(re.search(r'Longest frame interval (\d+) ms', text)[1])
    assert abs(interval - max(gaps) / 1000) <= 1
    return max(gaps) / 1_000_000


def check_player(stamps, *, legacy=False, navigate=False):
    """Inspect the completed player's controls against the saved MP4 timeline."""
    require_avd()
    tree = ET.fromstring(dialog())
    ui = {node.get('resource-id', '').split('/')[-1]: node for node in tree.iter('node')}
    # The player moves with the controls. Avoid the yellow moving marker
    # when verifying the blue and green bands of the decoded camera image.
    bounds = tuple(map(int, re.findall(r'\d+', ui['clipVideo'].get('bounds'))))
    player = emulator.screenshot().crop(bounds).convert('RGB').resize((100, 100))
    for y, channel, minimum in [(12, 2, 130), (88, 1, 120)]:
        pixel = player.getpixel((50, y))
        assert pixel[channel] > minimum and pixel[0] < 85, (y, pixel)
    seek = ui['clipSeek']
    assert seek.get('enabled') == 'true' and seek.get('content-desc') == 'Playback position'
    gap, at = max(((round((b - a) * 1e6), a) for a, b in zip(stamps, stamps[1:])),
                  key=lambda row: row[0])
    if legacy or gap <= 250_000:
        assert 'clipGap' not in ui
        return
    button = ui['clipGap']
    assert 'longest frame gap' in button.get('content-desc')
    label = re.fullmatch(r'Review gap at (\d+):(\d+\.\d)', button.get('text'))
    assert label and abs(60 * int(label[1]) + float(label[2]) - at) < .101
    if not navigate:
        return

    def elapsed():
        text = dialog()
        assert 'text="Play"' in text or 'text="PLAY"' in text, text[:250]
        match = re.search(r'text="(\d+):(\d+) / ', text)
        return int(match[1]) * 60 + int(match[2])

    # Use cached button bounds while the clock is updating, so accessibility
    # idle detection cannot delay Pause until the movie is already over.
    replay = next(n for n in tree.iter('node') if n.get('text', '').lower() == 'replay')
    tap(button)
    time.sleep(.46)
    tap(replay)
    target = max(0, at - 1)
    paused = elapsed()
    assert target - 1 < paused <= target + .9, (paused, at)
    capture('gap-paused')
    left, top, right, bottom = map(int, re.findall(r'\d+', seek.get('bounds')))
    # Move far enough to guarantee a different whole-second reading.
    y = (top + bottom) // 2
    shell('input', 'swipe', (left + right) // 2, y, left + (right - left) // 6, y, 350)
    time.sleep(.35)
    capture('scrubbed')
    earlier = elapsed()
    assert earlier < paused and earlier < stamps[-1] / 4, (earlier, paused, stamps[-1])
    choose('play')
    wait_for(lambda: 'replay' in dialog().lower(), 12)
    print(f'Jumped before gap at {at:.3f} s, paused at {paused} s, sought to {earlier} s and resumed')


def free_bytes(path):
    available, unit = map(int, shell('stat', '-f', '-c', "'%a %S'", path).split())
    return available * unit


def dialog():
    return shell('uiautomator dump /data/local/tmp/movie.xml >/dev/null 2>&1 && cat /data/local/tmp/movie.xml 2>/dev/null || true')


def storage_notice(title, expected):
    text = dialog()
    assert title in text and expected in text and 'Free up space' in text, title
    return ET.fromstring(text)


def require_avd():
    # Only the emulator launched by this invocation may be put under pressure.
    if (emulator.NAME not in adb('emu', 'avd', 'name').decode().splitlines()
            or shell('getprop ro.kernel.qemu') != '1' or not emulator.SERIAL.startswith('emulator-')):
        raise RuntimeError('Disposable emulator required')


def choose(label):
    tap(next(n for n in ET.fromstring(dialog()).iter('node') if n.get('text', '').lower() == label))


def install_instrumentation():
    require_avd()
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(['bash', Path(__file__).parent/'clip-store/build.sh', tmp], check=True)
        adb('install', '--no-incremental', Path(tmp)/'test.apk')


def resize_stop_test(f):
    install_instrumentation()
    shell('am force-stop ' + APP)
    shell('am instrument com.gta6.ifruit.cliptest/.ResizeStop')
    wait_for(lambda: 'camRecord' in views(), 18)
    button = views()['camRecord']
    before, original, requests = saved(), media_volume(), volume_requests()
    start = len(f.events)
    shell('input keyevent KEYCODE_VOLUME_DOWN')
    time.sleep(2)
    assert recording(button)
    shell('input keyevent KEYCODE_VOLUME_UP')
    # The test instrumentation queues Volume Down before changing the
    # viewfinder size. It sends that event to the activity after layout.
    time.sleep(1)
    result = shell("logcat -d -s ResizeStop:I | tail -3")
    assert 'After delayed key: Saving video' in result, result
    wait_for(lambda: len(saved() - before) == 1)
    path, = saved() - before
    decode(path, 'resize-stop')
    assert volume_requests() == requests and media_volume() == original
    assert [a.get('route_id') for _, a in f.events[start:] if a.get('action') == 'take'] == [str(f.frame_route)]
    print('Queued stop after viewfinder resize saved one clip with unchanged volume')


def publication_test():
    install_instrumentation()

    def launch(phase=None, external_id=None):
        shell('am force-stop ' + APP)
        if phase:
            extra = '' if external_id is None else f' -e external {int(external_id)}'
            shell(f'am instrument -e mode {phase}{extra} com.gta6.ifruit.cliptest/.ClipTest')
        else:
            shell('am start -W -n ' + APP + '/.MainActivity')
        wait_for(lambda: 'camRecord' in views(), 18)
        return views()

    def record(ui):
        button = ui['camRecord']
        assert 'Record' in button.get('text')
        tap(button)
        time.sleep(2)
        assert recording(button)
        tap(button)

    def recover():
        ui = launch()
        assert ui['camRecord'].get('text') == 'Recover'
        tap(ui['camRecord'])
        choose('save clip')
        wait_for(lambda: 'Record' in views()['camRecord'].get('text'), 15)
        assert views()['camReview'].get('enabled') == 'true'
        assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')

    def pending():
        return shell('ls -a /sdcard/Movies/iFruit | grep pending || true').splitlines()

    print('Testing renamed recording after interrupted publication')
    media = 'content://media/external/video/media'
    before = saved()
    record(launch('rename'))
    wait_for(lambda: 'Holding rename publication' in shell('logcat -d -s ClipTest:I'), 12)
    shell('am force-stop ' + APP)
    path, = saved() - before
    name = Path(path).name
    assert re.fullmatch(r'iFruit-[0-9]+\.mp4', name)
    rows = shell(f'content query --uri {media} --projection _id:_display_name')
    row, = [line for line in rows.splitlines() if '_display_name=' + name in line]
    item = media + '/' + re.search(r'_id=(\d+)', row)[1]
    renamed = '/sdcard/Movies/iFruit/renamed.mp4'
    assert renamed not in saved()
    shell(f'mv {path} {renamed}')
    wait_for(lambda: '_display_name=renamed.mp4' in
             shell(f'content query --uri {item} --projection _display_name'))
    digest = shell('sha256sum', renamed)
    stamps = decode(renamed, 'renamed')
    for action in ('later', 'save new copy'):
        ui = launch()
        assert ui['camRecord'].get('text') == 'Recover'
        tap(ui['camRecord'])
        choose('save clip')
        text = dialog()
        assert 'Recording changed' in text and 'untouched' in text, text[:150]
        assert saved() == before | {renamed} and not pending()
        assert shell('sha256sum', renamed) == digest
        if action == 'later':
            capture('changed')
        choose(action)
        if action == 'later':
            assert views()['camRecord'].get('text') == 'Recover'
    wait_for(lambda: 'Record' in views()['camRecord'].get('text'), 15)
    new, = saved() - before - {renamed}
    assert decode(new, 'new-copy') == stamps
    assert not pending() and shell('sha256sum', renamed) == digest
    ui = launch()
    assert 'Record' in ui['camRecord'].get('text')
    assert ui['camReview'].get('enabled') == 'true'
    tap(ui['camReview'])
    wait_for(lambda: 'replay' in dialog().lower(), 25)
    choose('close')
    print('Renamed video untouched, new copy recovered and replayed after restart')

    # Give Android a video row created by the shell. The test redirects a non-truncating
    # open to it. The recorder itself never needs access to third-party media.
    print('Testing Android scoped storage')
    shell(f'content insert --uri {media} --bind _display_name:s:foreign.mp4 '
          '--bind mime_type:s:video/mp4 --bind relative_path:s:Movies/Sample/')
    rows = shell(f'content query --uri {media} --projection _id:owner_package_name:_display_name')
    row, = [line for line in rows.splitlines() if '_display_name=foreign.mp4' in line]
    assert re.search(r'owner_package_name=(NULL|com\.android\.shell),', row), row
    external_id = int(re.search(r'_id=(\d+)', row)[1])
    before = saved()
    record(launch('external', external_id))
    wait_for(lambda: 'Android refused test video' in shell('logcat -d -s ClipTest:I'), 10)
    print(shell('logcat -d -s ClipTest:I | tail -2'))
    assert saved() == before
    text = dialog()
    assert 'Couldn’t save clip' in text, text[:250]
    choose('try again')
    wait_for(lambda: len(saved() - before) == 1)
    path, = saved() - before
    decode(path, 'external-retry')
    assert not pending()

    for phase in ('after', 'before'):
        print('Testing interruption', phase, 'publication')
        before = saved()
        record(launch(phase))
        wait_for(lambda: 'Holding ' + phase + ' publication' in
                 shell('logcat -d -s ClipTest:I'), 12)
        shell('am force-stop ' + APP)
        if phase == 'after':
            path, = saved() - before
            digest = shell('sha256sum', path)
            assert not pending()
        else:
            assert saved() == before and len(pending()) == 1
        recover()
        if phase == 'after':
            assert saved() == before | {path} and shell('sha256sum', path) == digest
        new, = saved() - before
        decode(new, 'publish-' + phase)

    print('Testing denied publication')
    before = saved()
    originals = {path: shell('sha256sum', path) for path in before}
    record(launch('denied'))
    wait_for(lambda: 'Test denied publication' in shell('logcat -d -s iFruit:W'))
    assert saved() == before and len(pending()) == 1
    text = dialog()
    assert 'Couldn’t save clip' in text and 'Your draft is still on this device' in text
    capture('denied')
    choose('try again')
    wait_for(lambda: 'Clip recovery failed' in shell('logcat -d -s iFruit:W'))
    assert 'Couldn’t save clip' in dialog()
    assert saved() == before and len(pending()) == 1
    choose('later')
    assert views()['camRecord'].get('text') == 'Recover'
    recover()
    path, = saved() - before
    decode(path, 'publish-retry')
    for prior, digest in originals.items():
        assert shell('sha256sum', prior) == digest
    print('Denied publication, denied retry, defer and normal save passed')


def destination_test(buttons):
    # A regular file in place of the output folder forces a real MediaStore failure.
    require_avd()
    target = '/sdcard/Movies/iFruit'
    shell(f'test ! -e {target} && set -C && echo avd-test > {target}')
    record = buttons['camRecord']
    try:
        tap(record)
        time.sleep(1.6)
        assert recording(record)
        tap(record)
        wait_for(lambda: views()['camRecord'].get('text') == 'Recover')
        assert not saved() and views()['camReview'].get('enabled') == 'false'
        capture('unavailable')
        tap(views()['camRecord'])
        choose('save clip')
        wait_for(lambda: views()['camRecord'].get('text') == 'Recover')
        assert not saved()
    finally:
        shell(f'test -f {target} && test "$(cat {target})" = avd-test && rm {target}')
    tap(views()['camRecord'])
    choose('save clip')
    wait_for(lambda: len(saved()) == 1)
    path, = saved()
    decode(path, 'destination-retry')
    assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
    assert views()['camReview'].get('enabled') == 'true'
    print('Blocked destination, failed retry and successful recovery passed')


def interruption_test(f, buttons):
    require_avd()
    record = buttons['camRecord']

    def interrupt():
        before = saved()
        tap(views()['camRecord'])
        time.sleep(3)
        assert recording(record)
        shell('am force-stop ' + APP)
        assert saved() == before
        assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
        shell('am start -W -n ' + APP + '/.MainActivity')
        wait_for(lambda: 'camRecord' in views(), 15)
        ui = views()
        assert ui['camRecord'].get('content-desc') == 'Recover interrupted recording'
        assert ui['camReview'].get('enabled') == 'true'
        assert saved() == before
        tap(ui['camRecord'])
        assert 'Interrupted recording' in dialog()

    before = saved()
    tap(record)
    time.sleep(1.6)
    assert recording(record)
    tap(record)
    wait_for(lambda: len(saved() - before) == 1)
    prior, = saved() - before
    digest = shell('sha256sum', prior)
    baseline = saved()
    interrupt()
    capture('recover')
    choose('later')
    assert saved() == baseline
    button = views()['camRecord']
    assert button.get('text') == 'Recover'
    f.paused = True
    wait_for(lambda: 'standbySetup' in views())
    tap(views()['standbySetup'])
    tap(views()['recoverDraft'])
    choose('save clip')
    wait_for(lambda: len(saved() - baseline) == 1)
    path, = saved() - baseline
    stamps = decode(path, 'recovered')
    assert stamps[-1] >= 2
    assert 'recoverDraft' not in views()
    f.paused = False
    shell('input keyevent BACK')
    wait_for(lambda: 'camRecord' in views())
    tap(views()['camReview'])
    wait_for(lambda: 'replay' in dialog().lower(), 25)
    choose('details')
    assert f'{len(stamps)} frames over' in dialog()
    choose('done')
    choose('close')
    wait_for(lambda: 'camRecord' in views())
    baseline = saved()
    recovered = shell('sha256sum', path)
    interrupt()
    choose('discard')
    choose('keep')
    tap(views()['camRecord'])
    choose('discard')
    choose('discard')
    assert 'Record' in views()['camRecord'].get('text')
    assert saved() == baseline
    tap(record)
    time.sleep(1.6)
    assert recording(record)
    tap(record)
    wait_for(lambda: len(saved() - baseline) == 1)
    new, = saved() - baseline
    decode(new, 'after-discard')
    assert shell('sha256sum', prior) == digest and shell('sha256sum', path) == recovered
    assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
    print('Force-stop, defer, recover, review, cancel discard, discard and record again passed')


def storage_test(buttons):
    require_avd()
    mib = 1024 ** 2
    free = free_bytes('/data/local/tmp')
    if not 256 * mib < free < 8 * 1024 * mib or abs(free - free_bytes('/sdcard')) > 4 * mib:
        raise RuntimeError('Expected a small shared virtual data partition')
    if shutil.disk_usage(tempfile.gettempdir()).free < free + 1024 * mib:
        raise RuntimeError('Not enough workspace for this AVD')
    record = buttons['camRecord']
    before = saved()
    tap(record)
    time.sleep(1.6)
    assert recording(record)
    reserve = shell('mktemp /data/local/tmp/ifruit-capacity.XXXXXXXX')
    if not re.fullmatch(r'/data/local/tmp/ifruit-capacity\.[A-Za-z0-9]{8}', reserve):
        raise RuntimeError('Unexpected reservation path')
    try:
        available = free_bytes('/data/local/tmp')
        if abs(available - free) > 64 * mib:
            raise RuntimeError('Unexpected change to virtual disk usage')
        print('Free before pressure', available, flush=True)
        shell('fallocate', '-l', str(available - 48 * mib), reserve)
        remaining = free_bytes('/sdcard')
        print('Free during pressure', remaining, flush=True)
        assert 20 * mib < remaining < 64 * mib
        wait_for(lambda: not recording(record), 8)
        wait_for(lambda: len(saved() - before) == 1)
        path, = saved() - before
        notice = storage_notice('Recording stopped', 'Saved the clip so far')
        capture('storage-stop')
        tap(next(n for n in notice.iter('node') if n.get('text', '').lower() == 'last clip'))
        wait_for(lambda: 'replay' in dialog().lower(), 25)
        shell('input keyevent BACK')
        wait_for(lambda: 'camRecord' in views())
        decode(path, 'storage-stop')
        baseline = saved()
        digest = shell('sha256sum', path)
        for action in ('button', 'volume'):
            print('Checking denied start via', action)
            assert free_bytes('/sdcard') < 64 * mib
            if action == 'button':
                tap(record)
            else:
                shell('input keyevent KEYCODE_VOLUME_DOWN')
            time.sleep(1.2)
            storage_notice('Storage low', 'No new clip was saved')
            capture('storage-denied-' + action)
            shell('input keyevent BACK')
            wait_for(lambda: 'camRecord' in views())
            assert not recording(record)
            assert saved() == baseline and shell('sha256sum', path) == digest
        tap(views()['camReview'])
        wait_for(lambda: 'replay' in dialog().lower(), 25)
        shell('input keyevent BACK')
        wait_for(lambda: 'camRecord' in views())
        assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
        print('Start denied. No pending files.', flush=True)
    finally:
        shell('rm', '-f', reserve)
    assert free_bytes('/sdcard') > 128 * mib
    assert not recording(record) and saved() == baseline
    tap(record)
    time.sleep(1.6)
    assert recording(record)
    tap(record)
    wait_for(lambda: len(saved() - baseline) == 1)
    recovered, = saved() - baseline
    decode(recovered, 'storage-recovered')
    assert shell('sha256sum', path) == digest
    print('Recovered after freeing space')


def upgrade_test(buttons, apk):
    require_avd()
    before = saved()
    record = buttons['camRecord']
    tap(record)
    time.sleep(1.6)
    assert recording(record)
    tap(record)
    wait_for(lambda: len(saved() - before) == 1)
    path, = saved() - before
    digest = shell('sha256sum', path)
    stamps = decode(path, 'before-update')
    assert views()['camReview'].get('enabled') == 'true'
    shell('am force-stop ' + APP)
    adb('install', '--no-incremental', '-r', apk)
    shell('am start -W -n ' + APP + '/.MainActivity')
    wait_for(lambda: 'camRecord' in views(), 15)
    ui = views()
    assert ui['camReview'].get('enabled') == 'true'
    assert ui['camRecord'].get('content-desc') == 'Record silent game video'
    tap(ui['camReview'])
    wait_for(lambda: 'replay' in dialog().lower(), 25)
    check_player(stamps, legacy=True)
    choose('details')
    assert f'{len(stamps)} frames over' in dialog()
    choose('done')
    choose('close')
    assert shell('sha256sum', path) == digest
    print('Upgrade preserved pairing, Last clip, video bytes and recording details')
    return views()


def media_volume():
    result = shell('cmd media_session volume --stream 3 --get')
    match = re.search(r'volume is (\d+) in range', result)
    assert match, 'could not read media volume'
    return int(match.group(1))


def photo_prompt(f, ui, choice):
    def rect(name):
        return tuple(map(int, re.findall(r'\d+', ui[name].get('bounds'))))

    top = min(rect(name)[1] for name in ('camPhoto', 'camRecord', 'camReview'))
    save, retake = rect('toastSave'), rect('toastRetake')
    assert max(save[3], retake[3]) < top, (save, retake, top)
    assert save[0] < save[2] <= retake[0] < retake[2]
    start = len(f.events)
    tap(ui[choice])
    expected = 'A' if choice == 'toastSave' else 'B'
    wait_for(lambda: any(path == '/api/input' for path, _ in f.events[start:]))
    assert [(a.get('btn'), a.get('route_id')) for path, a in f.events[start:]
            if path == '/api/input'] == [(expected, str(f.frame_route))]
    print(choice, 'above the camera controls and delivered on the current route')


def photo_shortcut(f, button, key='UP', choice=None):
    # A hold must emit just one photo on the displayed route.
    original = media_volume()
    before = saved()
    start = len(f.events)
    shell('input keyevent --longpress KEYCODE_VOLUME_' + key)
    ui = views()
    assert 'toastRetake' in ui
    if choice:
        photo_prompt(f, ui, choice)
    wait_for(lambda: any(a.get('action') == 'take' for _, a in f.events[start:]))
    assert not recording(button)
    assert saved() == before and media_volume() == original
    wait_for(lambda: 'toastRetake' not in views(), timeout=10)
    photos = [(path, a.get('route_id')) for path, a in f.events[start:] if a.get('action') == 'take']
    assert photos == [('/api/camera', str(f.frame_route))], photos
    print('Held Volume', key.title(), 'took one photo on the current route')
    return original


def volume_requests():
    # The first press can open the Android 16 volume panel without moving
    # its slider. Check delivery to AudioService even for that first press.
    return re.findall(r'adjustSuggestedStreamVolume\(.*?dir:ADJUST_(RAISE|LOWER)\b',
                      shell('dumpsys audio'))


def system_volume(f, key):
    require_avd()
    original = media_volume()
    start = len(f.events)
    before = saved()
    expected = original + (1 if key == 'UP' else -1)
    requests = volume_requests()
    direction = 'RAISE' if key == 'UP' else 'LOWER'
    shell('input keyevent KEYCODE_VOLUME_' + key)
    wait_for(lambda: volume_requests() == requests + [direction])
    time.sleep(.5)
    if media_volume() == original:
        shell('input keyevent KEYCODE_VOLUME_' + key)
    wait_for(lambda: media_volume() == expected)
    # Let Android dismiss the system volume panel before the next press.
    time.sleep(3.5)
    assert not any(a.get('action') == 'take' for _, a in f.events[start:])
    assert saved() == before and media_volume() == expected
    print('Volume', key.title(), 'adjusted Android media volume', original, 'to', expected)


def stop_during_prompt(f, button, *, long_press=False):
    start = len(f.events)
    shutter = time.monotonic()
    shell('input keyevent KEYCODE_VOLUME_UP')
    wait_for(lambda: any(a.get('action') == 'take' for _, a in f.events[start:]))

    # UIAutomator waits for idle, which can outlast the prompt while the
    # timer is running. Read the Android 16 view dump instead. Hidden parents
    # can still have visible children, so check the container as well.
    def visible():
        tree = shell('dumpsys activity top')
        boxes = re.findall(r'\{\w+ V\S+ \S+ (\d+),(\d+)-(\d+),(\d+) #\w+ app:id/(\w+)\}', tree)
        shown = {name for x, y, right, bottom, name in boxes if int(x) < int(right) and int(y) < int(bottom)}
        return {'cameraBar', 'captureToast', 'toastSave', 'toastRetake'} <= shown

    assert recording(button), 'shutter interrupted recording'
    wait_for(visible, timeout=3)
    capture('recording-photo')
    shell('input keyevent ' + ('--longpress ' if long_press else '') + 'KEYCODE_VOLUME_DOWN')
    assert time.monotonic() - shutter < 5, 'stop missed the photo prompt window'


def shortcut_test(f, button, photos, video):
    if photos:
        requests = volume_requests()
        photo_shortcut(f, button, choice='toastRetake' if video else 'toastSave')
        assert volume_requests() == requests
    else:
        system_volume(f, 'UP')
    requests = volume_requests()
    if video:
        original = media_volume()
        start = len(f.events)
        before = saved()
        shell('input keyevent --longpress KEYCODE_VOLUME_DOWN')
        time.sleep(2)
        assert recording(button) and media_volume() == original
        if photos:
            stop_during_prompt(f, button, long_press=True)
        else:
            shell('input keyevent --longpress KEYCODE_VOLUME_DOWN')
        wait_for(lambda: len(saved() - before) == 1)
        path, = saved() - before
        decode(path, 'shortcut')
        assert media_volume() == original and saved() - before == {path}
        takes = [a.get('route_id') for _, a in f.events[start:] if a.get('action') == 'take']
        assert takes == ([str(f.frame_route)] if photos else [])
    elif photos:
        photo_shortcut(f, button, 'DOWN')
    else:
        system_volume(f, 'DOWN')
    if video or photos:
        assert volume_requests() == requests
    assert not recording(button)


def finder_test(f, buttons):
    require_avd()

    def rectangle(node):
        return tuple(map(int, re.findall(r'\d+', node.get('bounds'))))

    def check(ui, wide):
        names = ('Exit', 'Light', 'Gyro', 'Guide', 'GyroGear', 'Review', 'ZoomOut', 'ZoomIn',
                 'Photo', 'Record', 'ModePhoto', 'ModeVideo', 'Gallery', 'Selfie')
        seen = {}
        for name in names:
            node = ui['cam' + name]
            assert node.get('content-desc') and node.get('clickable') == 'true', name
            left, top, right, bottom = rectangle(node)
            assert left < right and top < bottom
            for other, (x, y, x2, y2) in seen.items():
                assert x2 <= left or right <= x or y2 <= top or bottom <= y, (name, other)
            seen[name] = (left, top, right, bottom)
        assert (seen['GyroGear'][2] < min(seen['Record'][0], seen['Photo'][0])) == wide

    check(buttons, False)
    capture('finder-photo')
    start = len(f.events)
    tap(buttons['camGuide'])
    tap(buttons['camModeVideo'])
    video = views()
    assert video['camGuide'].get('selected') == video['camModeVideo'].get('selected') == 'true'
    assert rectangle(video['camRecord']) == rectangle(buttons['camPhoto'])
    assert rectangle(video['camPhoto']) == rectangle(buttons['camRecord'])
    assert not recording(video['camRecord']) and not f.events[start:]
    capture('finder-video')
    shell('settings put system accelerometer_rotation 0')
    shell('settings put system user_rotation 1')

    def landscape():
        width, height = emulator.screenshot().size
        return width > height

    wait_for(landscape)
    wide = views()
    check(wide, True)
    assert wide['camModeVideo'].get('selected') == 'true'
    capture('finder-wide')
    tap(wide['camZoomIn'])
    wait_for(lambda: any(a.get('action') == 'zoom_in' for _, a in f.events[start:]))
    before = saved()
    tap(wide['camRecord'])
    time.sleep(1.8)
    assert recording(wide['camRecord'])
    tap(wide['camModePhoto'])  # While busy, neither shutter should move.
    tap(wide['camPhoto'])
    wait_for(lambda: any(a.get('action') == 'take' for _, a in f.events[start:]))
    assert recording(wide['camRecord'])
    capture('finder-record-photo')
    tap(wide['camRecord'])
    wait_for(lambda: len(saved() - before) == 1)
    tap(wide['camModePhoto'])
    assert rectangle(views()['camPhoto']) == rectangle(wide['camRecord'])
    assert all(a.get('route_id') == str(f.frame_route) for _, a in f.events[start:])
    print('Camera modes, shortcuts, guide, landscape, zoom, quick still and stable Stop passed')


def fold_recording_test(f, buttons, frames):
    require_avd()
    before, original, requests = saved(), media_volume(), volume_requests()
    # Read the bounds while the timer is idle. Its one-second accessibility
    # updates can prevent UIAutomator from reaching idle during recording.
    controls = {False: buttons['camRecord']}
    posture(True)
    wait_for(lambda: 'camRecord' in views())
    controls[True] = views()['camRecord']
    assert controls[True].get('bounds') != controls[False].get('bounds')
    cover = posture(False)
    wait_for(lambda: views().get('camRecord', {}).get('bounds') == controls[False].get('bounds'))
    # Change a gray swatch after each window change. Check it in the
    # rendered viewfinder and again in order throughout the saved file.
    phases = (32, 80, 128, 176, 224)

    def show_phase(size, shade):
        frames[:] = [picture(f.frame_route, i, shade) for i in range(len(frames))]
        width, height = size
        # 420 dpi. The live square now sits between the upper tools and
        # lower shutters. Probe the same 64,64 source pixel in each window.
        density = 420 / 160
        side = min(width, height - round(288 * density))
        top = round(86 * density + (height - side - 288 * density) * .33)
        point = ((width - side) // 2 + side // 8, top + side // 8)

        def visible():
            image = emulator.screenshot()
            return image.size == (width, height) and all(abs(c - shade) < 18 for c in image.getpixel(point))

        wait_for(visible)

    show_phase(cover, phases[0])
    start = len(f.events)
    shell('input keyevent KEYCODE_VOLUME_DOWN')
    wait_for(lambda: recording(controls[False]))
    time.sleep(1)
    for index, shade in enumerate(phases[1:], 1):
        opened = index % 2 == 1
        size = posture(opened)
        window = 'inner' if opened else 'cover'
        show_phase(size, shade)
        time.sleep(1)
        capture(f'recording-{index}-{window}')
        assert recording(controls[opened]), 'recording stopped on ' + window
        assert saved() == before
        print('Active recording on', window, index)
    stop_during_prompt(f, controls[False])
    wait_for(lambda: len(saved() - before) == 1)
    path, = saved() - before
    stamps = decode(path, 'fold-recording', phases=phases)
    print('Longest interval (ms)', round(1000 * max(b - a for a, b in zip(stamps, stamps[1:])), 2))
    assert saved() - before == {path} and not recording(controls[False])
    assert volume_requests() == requests and media_volume() == original
    assert [a.get('route_id') for _, a in f.events[start:] if a.get('action') == 'take'] == [str(f.frame_route)]
    print('Recording survived two fold cycles and stopped during the photo prompt')


def exercise(f, port, code, local, apk, *, storage=False, interruption=False, destination=False,
             publication=False, shortcuts=None, resize_stop=False, fold=False, finder=False):
    shell('settings put secure immersive_mode_confirmations confirmed')
    if fold:
        require_avd()
        shell('wm density 420')
        posture(False)
    shell('wm dismiss-keyguard')
    previous = os.environ.get('IFRUIT_UPGRADE_FROM')
    adb('install', '--no-incremental', '-r', previous or apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    link = 'ifruit://pair?host=' + urllib.parse.quote('http://127.0.0.1:' + port, safe='') + '&code=' + code
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    wait_for(lambda: 'connectBtn' in views())
    for _ in range(4):
        ui = views()
        if 'chkVolumeRecord' in ui:
            break
        shell('input swipe 500 1770 500 950 400')
    photos = shortcuts in (None, 'both', 'photos')
    video = shortcuts in (None, 'both', 'video')
    if shortcuts:
        # Both camera shortcuts are opt-in on a fresh installation.
        assert ui['chkVolumeRecord'].get('checked') == ui['chkVolumeShutter'].get('checked') == 'false'
    for name, enabled in [('chkVolumeRecord', video), ('chkVolumeShutter', photos)]:
        if (ui[name].get('checked') == 'true') != enabled:
            tap(ui[name])
            ui = views()
        assert ui[name].get('checked') == str(enabled).lower()
    for _ in range(4):
        ui = views()
        if 'connectBtn' in ui:
            break
        shell('input swipe 500 950 500 1770 400')
    frames = [picture(49, i) for i in range(20)]
    f.camera, f.frame_route, f.image = True, 49, frames[0]
    tap(ui['connectBtn'])
    wait_for(lambda: 'camRecord' in views(), timeout=14)
    done = threading.Event()
    skip = threading.Event()
    delay = threading.Event()
    caught_up = threading.Event()
    hold_tail = threading.Event()
    held = threading.Event()
    release_tail = threading.Event()

    def animate():
        i = 0
        recovering = 0
        while not done.wait(.08):
            if delay.is_set():
                # The fixture keeps sending the last JPEG while the source
                # stalls. Then real pictures spanning the delay catch up.
                delay.clear()
                if done.wait(1.28):
                    break
                recovering = 8
            if hold_tail.is_set():
                hold_tail.clear()
                held.set()
                if not release_tail.wait(4):
                    return
                recovering = 5
            if recovering:
                i += 2  # 240 ms of source time per 80 ms of delivery
                recovering -= 1
                if not recovering:
                    caught_up.set()
            if skip.is_set():
                # Withhold four 80 ms updates, then resume on the original timeline.
                skip.clear()
                i += 4
                if done.wait(.32):
                    break
            frame = frames[i % len(frames)]
            if f.frame_route == 49:
                stamp = b'\xff\xef\x00\x14IFTS1:%012X' % (i * 80_000)
                frame = frame[:20] + stamp + frame[20:]
            f.image = frame
            i += 1

    worker = threading.Thread(target=animate, daemon=True)
    worker.start()

    def leave_camera():
        done.set()
        worker.join(2)
        assert not worker.is_alive()
        # Change the frame first. A different screen must never enter this movie.
        f.image = emulator.HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000032' + emulator.HOME[2:]
        f.frame_route, f.camera = 50, False

    try:
        buttons = views()
        assert buttons['camReview'].get('enabled') == 'false'
        if previous:
            buttons = upgrade_test(buttons, apk)
        if publication:
            return publication_test()
        if resize_stop:
            return resize_stop_test(f)
        if finder:
            return finder_test(f, buttons)
        if fold:
            return fold_recording_test(f, buttons, frames)
        if destination:
            return destination_test(buttons)
        if interruption:
            return interruption_test(f, buttons)
        if storage:
            return storage_test(buttons)
        if shortcuts:
            shortcut_test(f, buttons['camRecord'], photos, video)
            leave_camera()
            wait_for(lambda: 'handle' in views())
            assert 'camRecord' not in views()
            system_volume(f, 'UP')
            system_volume(f, 'DOWN')
            print('Camera shortcuts and return to system volume passed', shortcuts)
            return
        original_volume = photo_shortcut(f, buttons['camRecord'])
        video_start = len(f.events)
        before = saved()
        tap(buttons['camRecord'])
        time.sleep(.7)
        delay.set()
        assert caught_up.wait(5), 'camera burst did not finish'
        time.sleep(.4)
        skip.set()
        time.sleep(1.3)
        capture('recording')
        assert recording(buttons['camRecord'])
        shell('input keyevent --longpress KEYCODE_VOLUME_DOWN')
        wait_for(lambda: len(saved() - before) == 1)
        path, = saved() - before
        stamps = decode(path, 'manual')
        assert not recording(buttons['camRecord'])
        assert saved() - before == {path} and media_volume() == original_volume
        tap(views()['camReview'])
        wait_for(lambda: 'replay' in dialog().lower(), 25)
        check_player(stamps, navigate=True)
        capture('review')
        button = next(n for n in ET.fromstring(dialog()).iter('node') if n.get('text', '').lower() == 'details')
        tap(button)
        text = dialog()
        # Preserve the intentional 400 ms source gap, but do not turn a
        # 1.28 s late burst into a one-second pause in the saved recording.
        assert .39 <= check_details(text, stamps) < 1
        capture('details')
        choose('done')
        choose('close')
        wait_for(lambda: 'camRecord' in views())
        # Freeze the source before Stop, then release previously published
        # pictures only after the Android input command has returned.
        before = saved()
        tap(buttons['camRecord'])
        time.sleep(1.6)
        caught_up.clear()
        hold_tail.set()
        assert held.wait(2)
        time.sleep(.8)
        shell('input keyevent KEYCODE_VOLUME_DOWN')
        release_tail.set()
        assert caught_up.wait(3)
        wait_for(lambda: len(saved() - before) == 1)
        path, = saved() - before
        stamps = decode(path, 'delayed-stop')
        log = shell("logcat -d -s iFruit:I | grep 'Camera clip received=' | tail -1")
        stats = {k: int(v) for k, v in re.findall(r'(\w+)=(-?\d+)', log)}
        assert stats['tailFrames'] >= 2 and stats['overflow'] == 0, stats
        assert stats['stopSpanUs'] + 400_000 <= stats['spanUs'] <= stats['wallUs'], stats
        assert abs(stamps[-1] * 1e6 - stats['spanUs']) <= 1000, stats
        print('Recovered delayed pictures after Stop within the original time window')
        before = saved()
        shell('input keyevent --longpress KEYCODE_VOLUME_DOWN')
        time.sleep(1.4)
        assert recording(buttons['camRecord'])
        leave_camera()
        wait_for(lambda: len(saved() - before) == 1)
        path, = saved() - before
        decode(path, 'route-change')
        assert media_volume() == original_volume
        assert not any(a.get('action') == 'take' for _, a in f.events[video_start:])
        print('Review, volume control, hold suppression and route change passed')

        # The VISE plugin identifies camera frames but retains its legacy input API.
        before = saved()
        wait_for(lambda: 'camRecord' not in views())
        f.frame_route = None
        status = emulator.Fixture.status
        try:
            emulator.Fixture.status = staticmethod(lambda server: dict(status(server), route_id=71))
            f.camera, f.image = True, picture(None, 0)
            wait_for(lambda: 'camRecord' in views())
            buttons = views()
            tap(buttons['camRecord'])
            time.sleep(.5)
            assert not recording(buttons['camRecord']), 'untagged camera was admitted'
            assert saved() == before
            frames = [picture(71, i) for i in range(20)]
            f.image = frames[0]
            done.clear()
            worker = threading.Thread(target=animate, daemon=True)
            worker.start()
            time.sleep(.8)
            shell('input keyevent KEYCODE_VOLUME_DOWN')
            time.sleep(1.6)
            assert recording(buttons['camRecord'])
            shell('input keyevent KEYCODE_HOME')
            wait_for(lambda: len(saved() - before) == 1)
            path, = saved() - before
            decode(path, 'background')
            assert not shell('ls -a /sdcard/Movies/iFruit | grep pending || true')
            print('Camera-only stamps, untagged rejection and background save passed')
        finally:
            emulator.Fixture.status = staticmethod(status)
    finally:
        done.set()
        worker.join(2)


def checked(*args, **options):
    try:
        exercise(*args, **options)
    except Exception:
        # An offline emulator cannot provide diagnostics. Keep the original failure.
        try:
            capture('failure')
            print(shell("logcat -d -s iFruit:I | grep 'Camera clip received=' | tail -5"))
            print(shell("logcat -d -s iFruit:W AndroidRuntime:E | tail -24"))
        except (OSError, subprocess.SubprocessError) as err:
            print('Could not capture emulator diagnostics:', err)
        raise


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--finder', action='store_true', help='check both camera modes and landscape controls')
    mode.add_argument('--fold', action='store_true', help='record through opening and closing a foldable AVD')
    mode.add_argument('--resize-stop', action='store_true', help='deliver a queued volume press after viewfinder resize')
    mode.add_argument('--shortcuts', choices=('off', 'photos', 'video', 'both'),
                      help='check volume key assignments in and outside the game camera')
    mode.add_argument('--interruption', action='store_true', help='force-stop during recording in the disposable emulator')
    mode.add_argument('--publication', action='store_true', help='test denied or interrupted publication in a disposable emulator')
    mode.add_argument('--destination', action='store_true', help='block the output directory in the disposable emulator')
    mode.add_argument('--storage', action='store_true', help='test low space in the disposable emulator')
    args = parser.parse_args()
    if any(vars(args).values()) and os.environ.get('IFRUIT_UPGRADE_FROM'):
        parser.error('Use IFRUIT_UPGRADE_FROM with the normal camera test only')
    emulator.main(lambda *params: checked(*params, **vars(args)),
                  profile='pixel_9_pro_fold' if args.fold else 'pixel_6')
