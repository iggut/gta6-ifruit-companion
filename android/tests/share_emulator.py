"""Verify Last stream in the signed app on a new Android 16 AVD, using only a local test grid."""
import json
import os
import subprocess
import tempfile
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

import emulator
from camera_emulator import require_avd
from emulator import APP, ROOT, adb, shell, tap, views, wait_for


class Receiver(emulator.Fixture):
    # No AVC negotiation. The fixture counts decoded JPEG frames without storing pixels.
    def do_GET(self):
        if not self.path.startswith('/internal/android'):
            return super().do_GET()
        if self.headers.get('Authorization') != 'Bearer fixture-0123456789:1234':
            self.server.bad_auth = True
            self.send_error(401)
            return
        if self.command == 'GET':
            self.send_response(200)
            self.send_header('Content-Length', '1')
            self.end_headers()
            self.wfile.write(b'0')
            return
        size = int(self.headers.get('Content-Length', 0))
        if size:
            self.rfile.read(size)
        self.server.events.append((self.path, size))
        self.send_response(204)
        self.end_headers()

    do_POST = do_GET


def nodes():
    xml = adb('exec-out', 'uiautomator', 'dump', '/dev/tty').decode()
    return list(ET.fromstring(xml[xml.index('<?xml'):xml.rindex('>')+1]).iter('node'))


def click(label, package=APP):
    ui = nodes()
    matches = [n for n in ui if n.get('package') == package
               and (n.get('text', '').casefold() == label.casefold() or n.get('resource-id') == label)]
    assert matches, (label, {n.get('package') for n in ui})
    tap(matches[0])
    time.sleep(.55)


def power(connected):
    # These console commands target only the throwaway AVD verified by emulator.main.
    adb('emu', 'power', 'ac', 'on' if connected else 'off')
    adb('emu', 'power', 'status', 'charging' if connected else 'discharging')

    def observed():
        state = shell('dumpsys battery').lower()
        if connected:
            return 'ac powered: true' in state
        return 'powered: true' not in state and 'status: 3' in state

    wait_for(observed)


def paste_link(value):
    """Exercise Android Paste without putting the value in shell arguments."""
    require_avd()
    package = 'com.gta6.ifruit.testgrid'
    subprocess.run([emulator.ADB, '-s', emulator.SERIAL, 'shell', '-T',
                    f"run-as {package} sh -c 'mkdir -p files && cat > files/paste'"],
                   input=value.encode(), check=True, timeout=10)
    shell('am start -W -n ' + package + '/.PasteActivity')
    wait_for(lambda: 'hostInput' in views())
    tap(views()['hostInput'])
    time.sleep(.5)
    shell('input keycombination 113 29')  # Ctrl+A
    shell('input keyevent KEYCODE_PASTE')
    ui = views()
    assert ui['hostInput'].get('text') == value, 'Paste did not preserve the full input'
    assert ui['connectBtn'].get('text') == 'Review pairing link'
    tap(ui['connectBtn'])


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    with tempfile.TemporaryDirectory() as tmp:
        grid = Path(tmp) / 'grid'
        subprocess.run(['bash', ROOT / 'android/tests/share-grid/build.sh', grid, '--emulator-paste'], check=True)
        adb('install', '-t', '--no-incremental', grid / 'ShareGrid.apk')
    previous = os.getenv('IFRUIT_UPGRADE_FROM')
    adb('install', '--no-incremental', '-r', previous or apk)
    shell('pm grant', APP, 'android.permission.POST_NOTIFICATIONS')
    request = urllib.request.Request(local + '/secure-qr', method='POST',
                                     headers={'Origin': local, 'X-iFruit-Setup': '1'})
    with urllib.request.urlopen(request, timeout=5) as res:
        link = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=res.read()).decode().strip()
    target = urllib.parse.urlsplit(urllib.parse.parse_qs(urllib.parse.urlsplit(link).query)['host'][0])
    assert target.scheme == 'https' and target.hostname == '127.0.0.1'
    endpoint = 'tcp:' + str(target.port)
    adb('reverse', endpoint, endpoint)
    shell('am start -W -n com.gta6.ifruit.testgrid/.GridActivity')
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    tap(views()['connectBtn'])
    wait_for(lambda: len(f.polls) >= 3, timeout=18)
    print('Secure pairing confirmed')
    if previous:
        # Leave the original QR-launched task in Android's history. A force-stop
        # removes it and hides stale pairing prompts on the next normal launch.
        shell('am start -W -n com.gta6.ifruit.testgrid/.GridActivity')
        shell('am start -W -n ' + APP + '/.MainActivity')
        wait_for(lambda: 'handle' in views(), timeout=15)
        adb('install', '--no-incremental', '-r', apk)
        f.polls.clear()
        shell('am start -W -n com.gta6.ifruit.testgrid/.GridActivity')
        shell('am start -W -n ' + APP + '/.MainActivity')
        wait_for(lambda: len(f.polls) >= 3, timeout=18)
        assert not f.bad_auth and 'connectBtn' not in views(), 'stale pairing after upgrade'
        print('Secure connection resumed after upgrade')
    # Put the real TileService at the front on this new AVD. Quick Settings is
    # rendered by System UI, independently of the app and its notification.
    require_avd()
    component = APP + '/.StopShareTile'
    shell('cmd statusbar add-tile', component)
    wait_for(lambda: 'custom(' + component + ')' in shell('settings get secure sysui_qs_tiles'))
    for briefly_plugged in (True, False):
        power(False)
        report = capture(f, briefly_plugged)
        assert 'JPEG over TLS' in report and 'Whole phone battery' in report, report
        battery = report.split('Whole phone battery\n', 1)[1].splitlines()[0]
        assert 'mAh' not in battery and 'mWh' not in battery, report
        if briefly_plugged:
            assert 'external power' in battery, report
            print('Last stream excluded power connected only during capture')
        else:
            assert 'one minute' in battery or 'reading unavailable' in battery, report
            print('Second grant replaced the previous powered report', battery)
        click('android:id/button1')
    assert not f.bad_auth
    # Reproduce a phone restoring the original QR launch after package replacement.
    # The emulator sometimes drops that task during install, so exercise the
    # observed CLEAR_TASK sequence explicitly as well. Do not redeem the old code.
    shell('am', 'start', '-W', '-f', '0x10008000', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    assert views()['connectBtn'].get('text') == 'Pair this phone'
    shell('am start -W -n com.gta6.ifruit.testgrid/.GridActivity')
    f.polls.clear()
    shell('am start -W -n ' + APP + '/.MainActivity')
    wait_for(lambda: len(f.polls) >= 3, timeout=18)
    assert 'connectBtn' not in views() and not f.bad_auth
    print('Normal launch retired the restored proposal and reconnected')
    # A new explicit request must still open confirmation on a paired device.
    with urllib.request.urlopen(request, timeout=5) as res:
        pixels = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=res.read()).decode().strip()
        identifier = res.getheader('X-iFruit-Ticket')
    reveal = urllib.request.Request(local + '/android-link', method='POST', headers={
        'Origin': local, 'X-iFruit-Setup': '1', 'X-iFruit-Ticket': identifier})
    with urllib.request.urlopen(reveal, timeout=5) as res:
        fresh = res.read().decode()
    assert fresh == pixels and fresh != link
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + fresh + "'")
    assert views()['connectBtn'].get('text') == 'Pair this phone'
    shell('am start -W -n com.gta6.ifruit.testgrid/.GridActivity')
    shell('am start -W -n ' + APP + '/.MainActivity')
    assert views()['connectBtn'].get('text') == 'Pair this phone'
    print('Fresh pairing link still asks for confirmation across normal launches')

    # Use the private link from desktop setup instead of scanning.
    # Use the prefilled form so stale credentials would break the test.
    def accepted():
        with urllib.request.urlopen(local + '/state?android=1', timeout=5) as state:
            return json.load(state)['paired']

    tap(views()['manualSetup'])
    assert views()['hostInput'].get('text') == target.geturl()
    for value in ('ifruit://pair?host=invalid', fresh):
        paste_link(value)
        ui = views()
        assert not accepted()
        if value != fresh:
            assert 'Incomplete pairing link' in ui['setupMsg'].get('text')
    assert ui['hostInput'].get('text') == target.geturl()
    assert 'tokenInput' not in ui and 'pinInput' not in ui
    assert 'Encrypted Android' in ui['setupMsg'].get('text')
    assert ui['connectBtn'].get('text') == 'Pair this phone'
    f.polls.clear()
    tap(ui['connectBtn'])
    wait_for(lambda: accepted() and len(f.polls) >= 3, timeout=18)
    assert not f.bad_auth and 'connectBtn' not in views()
    print('Pasted link rejected malformed input, required review and resumed authenticated polling')


def privacy_tile(f):
    require_avd()
    def notice():
        return f'|{APP}|805|' in shell('cmd notification list')
    def projecting():
        return APP in shell('dumpsys media_projection')
    def tile():
        ui = [n for n in nodes() if n.get('package') == 'com.android.systemui']
        matches = [n for n in ui if n.get('content-desc') == 'Stop iFruit screen sharing'
                   and n.get('enabled') == 'true']
        assert matches, [(n.get('text'), n.get('content-desc')) for n in ui if 'sharing' in str(n.attrib)
                         or 'iFruit' in str(n.attrib)]
        return matches[0]

    assert projecting() and notice()
    shell('cmd statusbar expand-settings')
    time.sleep(1.1)
    button = tile()
    # Opening the shade must not count as the stop action.
    stop = ('/internal/android/stop', 0)
    assert stop not in f.events and projecting()
    tap(button)
    wait_for(lambda: stop in f.events)
    wait_for(lambda: not projecting() and not notice())
    stopped_at = f.events.index(stop)
    # System UI can expose an unavailable tile as enabled for accessibility.
    # Verify the idle label, then tap it and check the real projection and relay.
    idle = [n for n in nodes() if n.get('package') == 'com.android.systemui'
            and n.get('content-desc') == 'iFruit is not sharing']
    assert len(idle) == 1, 'Privacy tile did not return to its idle state'
    tap(idle[0])
    time.sleep(1)
    assert not projecting() and not notice()
    assert not any(path == '/internal/android/frame' for path, _ in f.events[stopped_at + 1:])
    shell('cmd statusbar collapse')
    print('Quick Settings stopped capture, removed the sharing notification and ended frame delivery')


def capture(f, briefly_plugged):
    f.events.clear()
    f.visible = False
    wait_for(lambda: 'standbyShare' in views(), timeout=15)
    tap(views()['standbyShare'])
    click('android:id/button1')
    assert any(n.get('text') == 'Share one app' for n in nodes())
    click('Next', 'com.android.systemui')
    time.sleep(1)
    click('iFruit test grid', 'com.android.systemui')
    wait_for(lambda: f.events.count(('/internal/android/frame', 512 * 1024 * 4)) >= 4, timeout=15)
    if briefly_plugged:
        power(True)
        time.sleep(2)
        power(False)
        time.sleep(1)
    else:
        privacy_tile(f)
    shell('am start -W -n ' + APP + '/.MainActivity')
    wait_for(lambda: ('/internal/android/stop', 0) in f.events)
    f.visible = False
    wait_for(lambda: 'standbyShare' in views(), timeout=15)
    tap(views()['standbyShare'])
    click('android:id/button3')
    report, = [n.get('text') for n in nodes() if n.get('text', '').startswith('Last picture')]
    return report


if __name__ == '__main__':
    os.environ['IFRUIT_TEST_BUNDLED_APK'] = '1'
    emulator.main(exercise, handler=Receiver)
