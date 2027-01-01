"""Exercise the signed app with a test-only Android speech service on a fresh AVD."""
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import wave
import zipfile

import emulator as e
from emulator import adb, shell, tap, views, wait_for
from phone_alert_emulator import BT, verify_avd

ENGINE = e.APP + '.testvoice'


def install(out):
    verify_avd()
    platform = e.SDK / 'platforms' / ('android-' + os.getenv('ANDROID_PLATFORM', '35')) / 'android.jar'
    src = Path(__file__).resolve().parent / 'gps-voice/FixtureVoice.java'

    def run(*args):
        subprocess.run(args, cwd=out, check=True, stdin=subprocess.DEVNULL)

    run('javac', '--release', '11', '-cp', platform, '-d', '.', src)
    run(BT / 'd8', '--lib', platform, '--min-api', '29', '--output', '.',
        'com/gta6/ifruit/testvoice/FixtureVoice.class')
    run('keytool', '-genkeypair', '-alias', 'fixture', '-keystore', 'test.p12', '-storepass',
        'android', '-keyalg', 'EC', '-validity', '1', '-dname', 'CN=Disposable Fixture')
    (out / 'AndroidManifest.xml').write_text(f'''<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{ENGINE}">
  <application android:testOnly="true" android:label="GPS speech fixture">
    <service android:name=".FixtureVoice" android:exported="true">
      <intent-filter>
        <action android:name="android.intent.action.TTS_SERVICE"/>
        <category android:name="android.intent.category.DEFAULT"/>
      </intent-filter>
    </service>
  </application>
</manifest>''')
    run(BT / 'aapt2', 'link', '-o', 'raw.zip', '-I', platform, '--manifest', 'AndroidManifest.xml',
        '--min-sdk-version', '29', '--target-sdk-version', '35')
    with zipfile.ZipFile(out / 'raw.zip', 'a', zipfile.ZIP_DEFLATED) as archive:
        archive.write(out / 'classes.dex', 'classes.dex')
        phrases = {
            'metric': 'In 100 meters, turn right. Then turn left.',
            'imperial': 'In 325 feet, turn right. Then turn left.',
            'singleMetric': 'In 70 meters, turn right.',
            'singleImperial': 'In 225 feet, turn right.',
            'short': 'Prepare to turn right.',
        }
        for name, phrase in phrases.items():
            run('espeak-ng', '-v', 'en-us', '-w', 'preview.wav', phrase)
            with wave.open(str(out / 'preview.wav'), 'rb') as audio:
                assert audio.getparams()[:3] == (1, 2, 22050)
                archive.writestr('assets/' + name, audio.readframes(audio.getnframes()))
    run(BT / 'zipalign', '-f', '4', 'raw.zip', 'aligned.zip')
    run(BT / 'apksigner', 'sign', '--ks', 'test.p12', '--ks-pass', 'pass:android',
        '--out', 'voice.apk', 'aligned.zip')
    adb('install', '-t', '--no-incremental', out / 'voice.apk')
    shell('settings put secure tts_default_synth', ENGINE)
    shell('setprop log.tag.iFruitGPS DEBUG')


def exercise(f, port, code, local, apk):
    with tempfile.TemporaryDirectory() as folder:
        install(Path(folder))
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    e.pair_standby(f, local, apk)
    e.push_json(f, dict(e.Fixture.status(f), t='status'))
    wait_for(lambda: 'standbySetup' in views())
    end = threading.Event()
    paused = threading.Event()
    read_only = threading.Event()
    pause_status = threading.Event()
    junction = (0, 0)
    following = "left"
    pin_pos = [140, 140]

    def drive():
        revision = 0
        index = len(f.events)
        while not end.wait(.15):
            ahead, road_after = junction
            if ahead:
                f.drive = dict(vehicle=True, distance=min(200, road_after+ahead), bearing=45, vehicle_mps=10,
                               road_m=road_after+ahead, turn='right', turn_m=ahead, then=following, then_m=40)
            if not pause_status.is_set():
                e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))
            for path, command in f.events[index:]:
                index += 1
                if not paused.is_set() and (path, command) == ('/api/ws', {'t': 'gps', 'action': 'map', 'world': True}):
                    revision += 1
                    reply = dict(t='gps', ttl_ms=1500, revision=revision, heading=0,
                                 origin='sim-1', offset=[0, 0],
                                 route=[[0, 0], [0, ahead], [40, ahead]], pin=pin_pos, places=[])
                    if read_only.is_set():
                        reply['read_only'] = True
                    e.push_json(f, reply)

    def log():
        return shell("logcat -d -v brief -s iFruitGPS:D FixtureVoice:I")

    worker = threading.Thread(target=drive, daemon=True)
    worker.start()
    try:
        wait_for(lambda: 'standbyNavPill' in views())
        tap(views()['standbyGps'])
        wait_for(lambda: 'gpsFollow' in views())
        ui = views()
        assert ui['gpsFollow'].get('content-desc') == 'Route overview'
        assert ui['gpsVoice'].get('checked') == 'false'
        tap(ui['gpsVoice'])
        wait_for(lambda: 'done path=bundled' in log())
        assert views()['gpsVoice'].get('checked') == 'true'
        junction = (100, 430)
        wait_for(lambda: 'done path=system' in log(), timeout=12)
        # A later right turn has a different remaining route beyond the junction.
        # Drop only the GPS fixes during speech, while vehicle status stays live.
        junction = (100, 350)
        wait_for(lambda: log().count('start path=system') == 2)
        paused.set()
        wait_for(lambda: 'stale path=system' in log())
        ui = views()
        assert ui['gpsHeading'].get('text') == 'GPS interrupted'
        assert ui['gpsVoice'].get('enabled') == 'false' and ui['gpsVoice'].get('checked') == 'true'
        assert 'gpsClear' not in ui and 'gpsFollow' not in ui and 'gpsSpeed' not in ui
        paused.clear()
        # Stale fixes hide Clear and Follow. Both become usable on the
        # recovered route without requiring the driver to re-enable voice.
        wait_for(lambda: 'gpsClear' in views())
        ui = views()
        assert ui['gpsClear'].get('enabled') == 'true'
        assert ui['gpsVoice'].get('checked') == 'true' and 'gpsFollow' in ui
        time.sleep(1)
        assert log().count('start path=system') == 2, 'Replayed preview after GPS recovery'
        # A live, read-only frame still carries turn guidance. It cancels a
        # pending edit, blocks new edits and leaves the voice preference intact.
        before = len(f.events)
        tap(ui['gpsClear'])
        wait_for(lambda: 'gpsConfirm' in views())
        read_only.set()
        wait_for(lambda: 'gpsConfirm' not in views())
        ui = views()
        assert 'Turn right' in ui['gpsHeading'].get('text') and 'gpsFollow' in ui and 'gpsClear' not in ui
        assert ui['gpsVoice'].get('enabled') == 'true' and ui['gpsVoice'].get('checked') == 'true'
        tap(ui['gpsCanvas'])
        assert 'gpsConfirm' not in views()
        assert not [c for p, c in f.events[before:] if p == '/api/ws' and isinstance(c, dict)
                    and c.get('t') == 'gps' and c.get('action') != 'map']
        read_only.clear()
        wait_for(lambda: 'gpsClear' in views())
        print('Read-only live GPS retained guidance, cancelled editing and recovered automatically')
        # Change only the second instruction while the first is being spoken.
        junction = (100, 325)
        wait_for(lambda: log().count('start path=system') == 3)
        following = "right"
        wait_for(lambda: log().count('stale path=system') == 2)
        time.sleep(1)
        assert log().count('start path=system') == 3, 'Repeated the first turn after a replan'
        following = "left"
        # At 10 m/s the urgent threshold is 30 m. Leave four seconds,
        # then two, for the next two previews.
        junction = (70, 300)
        wait_for(lambda: log().count('done path=system') == 2)
        junction = (50, 250)
        wait_for(lambda: log().count('done path=system') == 3)
        junction = (15, 250)
        wait_for(lambda: 'done path=bundled cue="Turn right now."' in log())
        time.sleep(1)
        events = log()
        assert events.count('preview ') == events.count('start path=system') == 5
        assert events.count('done path=system') == 3
        for text in ('preview single', 'preview short', 'urgent error',
                     'fallback path=system', 'start path=bundled cue="Turn right now."'):
            assert events.count(text) == 1, text
        assert events.count('stale path=system') == 2
        assert 'unexpected phrase' not in events
        # Oscillate across 35 m while the bundled arrival clip is playing.
        arrival = 'path=bundled cue="You have arrived."'
        junction = (8, 26)
        wait_for(lambda: 'start ' + arrival in log())
        junction = (8, 28)
        time.sleep(.7)
        junction = (8, 26)
        wait_for(lambda: 'done ' + arrival in log())
        time.sleep(.7)
        events = log()
        assert events.count('start ' + arrival) == 1
        assert events.count('start path=bundled cue="Turn right now."') == 1
        print('Arrival survived distance jitter without repeated speech')
        # Directly replace the pin while parked at arrival before fresh status arrives.
        pause_status.set()
        pin_pos = [400, 140]
        time.sleep(1.5)
        events = log()
        assert events.count('start ' + arrival) == 1, 'False arrival on stale drive reading after pin replacement'
        junction = (100, 300)
        pause_status.clear()
        time.sleep(0.8)
        events = log()
        assert events.count('start ' + arrival) == 1, 'False arrival after status resumed far from new pin'
        junction = (8, 26)
        wait_for(lambda: log().count('done ' + arrival) == 2, timeout=12)
        events = log()
        assert events.count('start ' + arrival) == 2
        assert events.count('done ' + arrival) == 2
        assert events.count('start path=bundled cue="Turn right now."') == 1
        print('Direct pin replacement cleared stale drive reading and reset arrival without clearing the pin')
        print('Two-turn speech, stale cancellation, quiet recovery and single urgent fallback passed')
    finally:
        end.set()
        worker.join(3)
        print(log())


if __name__ == '__main__':
    if not __debug__ or os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
        raise SystemExit('Run with assertions and IFRUIT_TEST_BUNDLED_APK=1')
    e.main(exercise)
