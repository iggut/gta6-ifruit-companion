"""Exercise the signed app's generic phone alerts on a fresh, verified Android 36 AVD.

Run with IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/phone_alert_emulator.py
"""
import os
from pathlib import Path
import shlex
import subprocess
import time
import zipfile

import emulator as e
from emulator import adb, dialog_item, pair_standby, shell, tap, views, wait_for

LISTENER = e.APP + '/.PhoneAlerts$Listener'
SOURCE = e.APP + '.testalerts'
OTHER = SOURCE + '.other'
BT = e.SDK / 'build-tools' / os.environ.get('ANDROID_BUILD_TOOLS', '35.0.0')


def verify_avd():
    if (e.SERIAL != f'emulator-{e.PORT}'
            or e.NAME not in adb('emu', 'avd', 'name').decode().splitlines()
            or shell('getprop ro.kernel.qemu') != '1'):
        raise RuntimeError('A private disposable AVD is required')


def install_senders(out, *, history=False):
    # Build the two senders or a single history probe with a throwaway key.
    verify_avd()
    out.mkdir()
    platform = e.SDK / 'platforms' / ('android-' + os.getenv('ANDROID_PLATFORM', '35')) / 'android.jar'
    java = Path(__file__).resolve().parent / 'phone-alert/AlertPost.java'

    def run(*args):
        subprocess.run(args, cwd=out, check=True, stdin=subprocess.DEVNULL)

    sources = [java.with_name('HistoryProbe.java')] if history else [java]
    run('javac', '--release', '11', '-cp', platform, '-d', '.', *sources)
    run(BT / 'd8', '--lib', platform, '--min-api', '29', '--output', '.',
        *out.glob('com/gta6/ifruit/testalerts/*.class'))
    run('keytool', '-genkeypair', '-alias', 'fixture', '-keystore', 'test.p12', '-storepass',
        'android', '-keyalg', 'EC', '-validity', '1', '-dname', 'CN=Disposable Fixture')
    component = ('<service android:name=".HistoryProbe" android:exported="true" '
                 'android:permission="android.permission.BIND_NOTIFICATION_LISTENER_SERVICE">'
                 '<intent-filter><action android:name="android.service.notification.NotificationListenerService"/>'
                 '</intent-filter></service>' if history else
                 f'<receiver android:name="{SOURCE}.AlertPost" android:exported="true" android:permission="android.permission.DUMP"/>')
    for index, package in enumerate((SOURCE,) if history else (SOURCE, OTHER)):
        (out / 'AndroidManifest.xml').write_text(f'''<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{package}">
  <uses-permission android:name="android.permission.POST_NOTIFICATIONS"/>
  <application android:testOnly="true" android:label="A{index} Alert fixture">
    <activity android:name="android.app.Activity" android:exported="true">
      <intent-filter>
        <action android:name="android.intent.action.MAIN"/>
        <category android:name="android.intent.category.LAUNCHER"/>
      </intent-filter>
    </activity>
    {component}
  </application>
</manifest>''')
        run(BT / 'aapt2', 'link', '-o', 'raw.zip', '-I', platform, '--manifest', 'AndroidManifest.xml',
            '--min-sdk-version', '29', '--target-sdk-version', '35')
        with zipfile.ZipFile(out / 'raw.zip', 'a', zipfile.ZIP_DEFLATED) as archive:
            archive.write(out / 'classes.dex', 'classes.dex')
        run(BT / 'zipalign', '-f', '4', 'raw.zip', 'aligned.zip')
        run(BT / 'apksigner', 'sign', '--ks', 'test.p12', '--ks-pass', 'pass:android',
            '--out', 'sender.apk', 'aligned.zip')
        adb('install', '-t', '--no-incremental', out / 'sender.apk')
        shell('pm grant', package, 'android.permission.POST_NOTIFICATIONS')


def post(package, id_, mode='normal'):
    result = shell('am broadcast --include-stopped-packages -n', package + '/' + SOURCE + '.AlertPost',
                   '--ei id', id_, '--es mode', mode)
    assert 'result=42' in result, result
    key = f'|{package}|{id_}|'
    wait_for(lambda: (key in shell('cmd notification list')) == (mode != 'clear'))


def access(enabled):
    # This is a real Android grant change. Use the system command on this AVD
    # so revoking it during standby does not also trigger Activity.onPause().
    verify_avd()
    shell('cmd notification', 'allow_listener' if enabled else 'disallow_listener',
          shlex.quote(LISTENER))
    wait_for(lambda: ('PhoneAlerts$Listener' in shell('settings get secure enabled_notification_listeners')) == enabled)


def exercise(f, port, code, local, apk):
    verify_avd()
    subprocess.run([BT / 'apksigner', 'verify', apk], check=True)
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    install_senders(apk.parent / 'senders')
    pair_standby(f, local, apk)
    assert 'PhoneAlerts$Listener' not in shell('settings get secure enabled_notification_listeners')

    def status(offer):
        e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_alert=offer))

    status(False)
    wait_for(lambda: 'standbySetup' in views())
    assert 'standbyAlerts' not in views()
    status(True)
    wait_for(lambda: 'standbyAlerts' in views())
    # A late status can withdraw the Alerts offer between aiming at GPS and tapping.
    before = views()
    status(False)
    wait_for(lambda: 'standbyAlerts' not in views())
    after = views()
    for name in ('standbyGallery', 'standbyGps', 'standbySetup'):
        old, new = before[name].get('bounds'), after[name].get('bounds')
        assert old == new, (name, old, new)
    tap(before['standbyGps'])
    wait_for(lambda: 'gpsMap' in views())
    shell('input keyevent BACK')
    wait_for(lambda: 'standbyGps' in views())
    status(True)
    wait_for(lambda: 'standbyAlerts' in views())
    print('GPS opened at its original position while Alerts was hidden.', flush=True)
    print('Signed APK paired through pinned relay. Standby offer controls visibility.', flush=True)

    def standby(previous):
        wait_for(lambda: f.upgrades > previous, timeout=15)
        status(True)
        wait_for(lambda: 'standbyAlerts' in views())
        assert views()['standbyAlerts'].get('text') == 'Alerts'

    def select():
        tap(views()['standbyAlerts'])
        dialog_item('Choose app')
        dialog_item('A0 Alert fixture\n' + SOURCE)
        assert views()['standbyAlerts'].get('text') == 'Stop'

    tap(views()['standbyAlerts'])
    dialog_item('Android settings')
    wait_for(lambda: 'com.android.settings' in shell('dumpsys window | grep mCurrentFocus'))
    assert 'PhoneAlerts$Listener' not in shell('settings get secure enabled_notification_listeners')
    access(True)
    previous = f.upgrades
    shell('input keyevent BACK')
    standby(previous)
    print('Explicit settings prompt and isolated Android listener grant passed', flush=True)
    first = len(f.events)

    def expect(count):
        time.sleep(.65)
        assert f.events[first:] == [('/api/ws', {'t': 'phone_alert'})] * count, 'Unexpected upstream commands'

    post(SOURCE, 10)
    expect(0)
    post(SOURCE, 10, 'clear')
    select()
    print('Explicit in-app source selected', flush=True)
    post(OTHER, 11)
    expect(0)
    for idx, mode in enumerate(('old', 'ongoing', 'group'), 12):
        post(SOURCE, idx, mode)
        expect(0)
        post(SOURCE, idx, 'clear')
    status(False)
    assert views()['standbyAlerts'].get('text') == 'Stop'
    post(SOURCE, 15)
    expect(0)
    post(SOURCE, 15, 'clear')
    status(True)

    # Run these negative checks before the first send. A cooldown must not hide
    # a retained source on listener revocation, Android re-grant or app resume.
    access(False)
    wait_for(lambda: views()['standbyAlerts'].get('text') == 'Alerts')
    post(SOURCE, 16)
    expect(0)
    access(True)
    post(SOURCE, 17)
    expect(0)
    post(SOURCE, 17, 'clear')
    print('Access revocation cleared the choice. An OS re-grant alone stayed silent.', flush=True)
    select()
    previous = f.upgrades
    shell('input keyevent HOME')
    wait_for(lambda: f.ws_connection in f.ws_closed)
    shell('am start -W -n', e.APP + '/.MainActivity')
    standby(previous)
    post(SOURCE, 18)
    expect(0)
    post(SOURCE, 18, 'clear')
    print('Leaving Companion cleared the choice even while Android access remained', flush=True)

    select()
    post(SOURCE, 20)
    wait_for(lambda: len(f.events) > first)
    expect(1)
    print('Only selected app produced a fixed, content-free signal', flush=True)
    post(SOURCE, 21)
    expect(1)
    tap(views()['standbyAlerts'])
    assert views()['standbyAlerts'].get('text') == 'Alerts'
    access(False)
    assert not f.bad_auth
    expect(1)
    print('Immediate duplicate suppressed, Stop and final listener revocation passed', flush=True)


if __name__ == '__main__':
    if not __debug__ or os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
        raise SystemExit('Run with assertions and IFRUIT_TEST_BUNDLED_APK=1')
    e.main(exercise)
