"""Exercise the signed handset app through the native relay in a fresh Android 36 AVD."""
import cmath
from pathlib import Path
import tempfile
from phone_alert_emulator import SOURCE, install_senders, verify_avd
import math
import re
import time
import urllib.parse
import xml.etree.ElementTree as ET

import emulator
from emulator import APP, HOME, adb, push_json, shell, tap, views, wait_for


def ids():
    return {line.split('|')[2] for line in shell('cmd notification list').splitlines()
            if line.startswith(f'0|{APP}|')}


def message_count():
    return sum(line.startswith(f'0|{APP}|803|') for line in shell('cmd notification list').splitlines())


def locked():
    return re.search(r'(?m)^\s*showing=true$', shell('dumpsys window policy')) is not None


def power():
    return shell('dumpsys power | grep "^  mWakefulness="').split('=')[-1]


def ringing():
    return APP + '/.IncomingCallActivity' in shell(
        'dumpsys activity activities | grep topResumedActivity || true')


def probe(event):
    return event in shell('logcat -d -v brief -s HistoryProbe:I')


def background(f):
    def push(**kwargs):
        push_json(f, dict(t='status', ok=True, game_hooked=True, phone_visible=False,
                          viewer=False, ws=True, batch_input=True, standby_notices=True, **kwargs))

    def call(number, name):
        push(game_call=dict(id=number, name=name, remaining_ms=9000))

    f.visible = False
    push()
    for number in range(1, 4):
        shell('input keyevent 223')
        wait_for(lambda: power() == 'Asleep' and locked())
        if number == 2:
            push(game_message=dict(id=10, name='Sender', kind='sms', body='Still here',
                                   remaining_ms=6000))
            wait_for(lambda: message_count() == 1)
            push(game_messages=[dict(id=11, name='Sender', kind='sms', body='Another reply', remaining_ms=6000),
                                dict(id=12, name='Other', kind='sms', body='Hello', remaining_ms=6000)])
            wait_for(lambda: message_count() == 2)
            wait_for(lambda: probe('ordered pair') and probe('separate contact'))
            time.sleep(1.5)
            assert message_count() == 2, 'Expected one private card per sender'
        assert power() == 'Asleep' and locked()
        assert ('803' in ids()) == (number >= 2)
        call(number, 'iFruit')
        wait_for(lambda: '802' in ids())
        try:
            wait_for(lambda: power() == 'Awake' and locked() and ringing(), timeout=4)
        except AssertionError:
            raise AssertionError(f'Call {number}: power={power()}, locked={locked()}, '
                                 f'resumed={ringing()}, notifications={ids()}') from None
        # In the title the caller's name and image can arrive after the sound.
        time.sleep(2.2)
        call(number, 'Story caller')
        time.sleep(.5)
        xml = shell('uiautomator dump /data/local/tmp/call.xml >/dev/null && cat /data/local/tmp/call.xml')
        texts = {n.get('text') for n in ET.fromstring(xml).iter('node') if n.get('package') == APP}
        assert {'Story caller', 'Silence'} <= texts, texts
        push()
        wait_for(lambda: not ringing() and '802' not in ids() and '801' in ids())
        assert locked() and ('803' in ids()) == (number >= 2)
        print(f'Locked call {number} woke, updated and closed with notifications {sorted(ids())}', flush=True)
        time.sleep(1)

    push(game_message=dict(id=13, name='Sender', kind='sms', body='Dismiss fixture', remaining_ms=6000))
    wait_for(lambda: probe('dismissed') and message_count() == 1)
    push(game_messages=[dict(id=14, name='Sender', kind='sms', body='Fresh start', remaining_ms=6000),
                        dict(id=15, name='Other', kind='sms', body='Uninterrupted', remaining_ms=6000)])
    wait_for(lambda: probe('clean restart') and probe('other preserved') and message_count() == 2)
    print('Private message ordering, independent dismissal and fresh sender history passed')


def setup_control(name, *, up=False, max_swipes=3):
    # Setup scrolls. UIAutomator only returns controls within the viewport.
    for attempt in range(max_swipes + 1):
        ui = views()
        if name in ui:
            return ui[name]
        if attempt < max_swipes:
            shell('input swipe 540 920 540 1620 500' if up else 'input swipe 540 1620 540 920 500')
    raise AssertionError(f'Missing {name} in setup, visible controls {sorted(ui)}')


def motion(f):
    # Goldfish's fused game rotation vector consumes the uncalibrated gyroscope.
    assert b'gyroscope-uncalibrated: enabled' in adb('emu', 'sensor', 'status')

    def spin(speed):
        assert b'OK' in adb('emu', 'sensor', 'set', 'gyroscope-uncalibrated', f'0:{speed}:0')

    class TimedEvents(list):
        def __init__(self):
            super().__init__()
            self.looks = []

        def append(self, event):
            if event[0] == '/api/look':
                self.looks.append((time.monotonic(), float(event[1]['dx'])))
            super().append(event)

    def measure(rate, intervals, period, pan=0):
        time.sleep(.8)
        previous = f.events
        captured = TimedEvents()
        f.events = captured
        start = time.monotonic()
        try:
            try:
                for i in range(intervals):
                    spin(pan + (rate if i % 2 == 0 else -rate))
                    time.sleep(max(0, start + (i + 1) * period - time.monotonic()))
            finally:
                spin(0)
            time.sleep(.8)
        finally:
            f.events = previous
        events = [a for path, a in captured if path == '/api/look']
        if pan:
            # Estimate the 8 Hz speed component at the receiver, including
            # batching. Two seconds cancel the 2/T Fourier amplitude factor.
            band = [dx * cmath.exp(-2j * math.pi * 8 * (t - start))
                    for t, dx in captured.looks if .5 <= t - start < 2.5]
            assert len(band) >= 25, len(band)
            print(f'Pan {pan:+.1f} rad/s, received 8 Hz amplitude {abs(sum(band)) / 1800:.4f} rad/s'
                  f' across {len(band)} commands', flush=True)
        assert events and all(a.get('route_id') == '49' for a in events), events[:3]
        dx = [float(a['dx']) for a in events]
        return sum(dx), sum(map(abs, dx))

    def camera():
        f.visible = f.camera = True
        f.frame_route = 49
        f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000031' + HOME[2:]
        wait_for(lambda: 'camGyro' in views())
        assert 'Game Rotation Vector Sensor' in shell('dumpsys sensorservice')
        time.sleep(1)
        f.events.clear()
        time.sleep(.6)
        assert not any(path == '/api/look' for path, _ in f.events)
        # Opposite sustained pans. Base mapping is 1800 counts per radian.
        for speed in [.3, -.3]:
            actual, _ = measure(speed, 1, .72)
            expected = -speed * .72 * 1800
            assert abs(actual / expected - 1) < .15, (actual, expected)
            print(f'Pan {actual:.1f} counts, expected {expected:.1f}', flush=True)
        # Total travel, not net drift. Use both polarities to reduce timing bias.
        travel = sum(measure(speed, 24, 1 / 16)[1] for speed in [.18, -.18])
        for pan in [.5, -.5]:
            actual, _ = measure(.15, 48, 1 / 16, pan)
            expected = -pan * 3 * 1800
            assert abs(actual / expected - 1) < .15, (actual, expected)
        f.camera = f.visible = False
        f.frame_route = None
        f.image = HOME
        wait_for(lambda: 'standbySetup' in views())
        f.events.clear()
        try:
            spin(.3)
            time.sleep(.5)
        finally:
            spin(0)
        assert not any(path == '/api/look' for path, _ in f.events)
        return travel

    smooth = camera()
    tap(views()['standbySetup'])
    smooth_toggle = setup_control('chkSmooth')
    assert smooth_toggle.get('checked') == 'true'
    tap(smooth_toggle)
    f.visible = True
    tap(setup_control('connectBtn', up=True))
    raw = camera()
    print(f'8 Hz total movement with stabilization {smooth:.1f}, without {raw:.1f}', flush=True)
    assert 0 < smooth < .65 * raw, (smooth, raw)


def exercise(f, port, code, local, apk):
    # emulator.main has already checked the new AVD identity. No external device is used.
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    adb('install', '--no-incremental', '-r', apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    shell(f'pm grant {APP} android.permission.POST_NOTIFICATIONS')
    shell(f'cmd appops set {APP} USE_FULL_SCREEN_INTENT deny')
    link = 'ifruit://pair?host=' + urllib.parse.quote('http://127.0.0.1:' + port, safe='') + '&code=' + code
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    time.sleep(1)
    tap(views()['connectBtn'])
    wait_for(lambda: len(f.polls) >= 3)
    motion(f)
    tap(views()['standbySetup'])
    assert setup_control('chkSmooth').get('checked') == 'false'
    handset = setup_control('chkHandset', up=True)
    assert handset.get('checked') == 'false'
    tap(handset)
    denied = views()
    assert 'btnCallScreen' in denied
    assert 'can ring without waking' in denied['handsetHint'].get('text')
    # Simulate returning from system settings after granting special access.
    shell('input keyevent KEYCODE_HOME')
    shell(f'cmd appops set {APP} USE_FULL_SCREEN_INTENT allow')
    shell('am', 'start', '-W', '-n', APP + '/.MainActivity')
    setup_control('handsetHint')
    granted = views()
    assert granted['chkHandset'].get('checked') == 'true'
    assert 'btnCallScreen' not in granted
    assert 'Full-screen access is on' in granted['handsetHint'].get('text')
    tap(setup_control('connectBtn', up=True))
    wait_for(lambda: '801' in ids() and f.upgrades > 0)
    shell('locksettings set-disabled false')
    verify_avd()
    with tempfile.TemporaryDirectory() as tmp:
        install_senders(Path(tmp) / 'probe', history=True)
    listener = SOURCE + '/.HistoryProbe'
    shell('cmd notification allow_listener', listener)
    try:
        wait_for(lambda: probe('ready'))
        background(f)
    finally:
        shell('cmd notification disallow_listener', listener)


if __name__ == '__main__':
    emulator.main(exercise)
