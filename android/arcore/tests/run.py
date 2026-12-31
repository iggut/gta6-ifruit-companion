"""Run the optional tracker against a controlled AR frame pump and Android UI queue, on Linux."""
import os
from pathlib import Path
import re
import subprocess
import tempfile

tests = Path(__file__).resolve().parent
android = tests.parents[1]
base = android / 'src/com/gta6/ifruit'
preview = tests.parent / 'src/debug/java/com/gta6/ifruit'
sdk = Path(os.environ.get('ANDROID_HOME', Path.home() / 'Android/sdk'))
jar = sdk / 'platforms' / ('android-' + os.environ.get('ANDROID_PLATFORM', '35')) / 'android.jar'

with tempfile.TemporaryDirectory() as temporary:
    out = Path(temporary)
    # Redirect only SDK imports in scratch copies. Compile production tracker logic
    # unchanged. A real assembleDebug is still required to verify Android SDK APIs.
    for src in (base / 'CameraTracking.java', preview / 'ArApplication.java'):
        code = re.sub(r'^import (?:android|com\.google\.ar\.core)\.[\w.]*?(\w+);$',
                      r'import com.gta6.ifruit.ArTrackingTest.\1;', src.read_text(), flags=re.M)
        (out / src.name).write_text(code)

    # Exercise the exact camera callback used by MainActivity, including pitch lock,
    # gain, control ownership and the sign conversion from metres to look counts.
    activity = (base / 'MainActivity.java').read_text()
    callback = activity.split('new CameraTools(this, prefs, screen, cameraBar, ', 1)[1].split('});', 1)[0] + '}'
    constants = re.findall(r'private static final float GYRO_(?:PX_PER_RAD|GAIN_DEFAULT) = [^;]+;', activity)
    (out / 'CameraBridge.java').write_text('''package com.gta6.ifruit;
final class CameraBridge extends ArTrackingTest.Route {
    %s
    float gyroGain = GYRO_GAIN_DEFAULT;
    CameraTracking.Pan callback() { return %s; }
}
''' % ('\n    '.join(constants), callback))

    files = [base / (name + '.java') for name in (
        'CameraMotion', 'Handset', 'CompanionClient', 'HttpWire', 'PhoneSession',
        'PhonePrompt', 'PhoneSound', 'WsClient', 'GpsPlan')]
    subprocess.run(['javac', '--release', '11', '-cp', jar, '-d', out, *out.glob('*.java'), *files,
                    preview / 'ArMotion.java', tests / 'ArMotionTest.java', tests / 'ArTrackingTest.java',
                    android / 'tests/CameraMotionTest.java'], check=True)
    for test in ['ArMotionTest', 'CameraMotionTest', 'ArTrackingTest']:
        subprocess.run(['java', '-ea', '-cp', os.pathsep.join((str(out), str(jar))), 'com.gta6.ifruit.' + test],
                       check=True, timeout=20)
