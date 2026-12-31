#!/usr/bin/env bash
# Build an isolated, test-only instrumentation APK. No device access.
set -euo pipefail
cd "$(dirname "$0")"
sdk=${ANDROID_HOME:-$HOME/Android/sdk}
tools=$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}
platform=$sdk/platforms/android-${ANDROID_PLATFORM:-35}/android.jar
src=../../src/com/gta6/ifruit
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/classes" "$work/dex"
# Use the same local English voice selection as the app without starting a player.
python3 - "$src/GpsVoice.java" "$work/HandsetSpeech.java" <<'PY'
from pathlib import Path
import sys
voice = Path(sys.argv[1]).read_text()
start = voice.index('            Voice chosen = null;')
end = voice.index('            if (chosen == null', start)
template = Path('HandsetSpeech.java').read_text()
Path(sys.argv[2]).write_text(template.replace('            // INSERT_GPS_VOICE_SELECTION', voice[start:end]))
PY
cat >"$work/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.gta6.ifruit.speechcheck">
    <queries><intent><action android:name="android.intent.action.TTS_SERVICE"/></intent></queries>
    <application android:testOnly="true" android:allowBackup="false" android:label="iFruit speech check"/>
    <instrumentation android:name="com.gta6.ifruit.HandsetSpeech" android:targetPackage="com.gta6.ifruit.speechcheck"/>
</manifest>
XML
"$tools/aapt2" link -o "$work/base.apk" -I "$platform" --manifest "$work/AndroidManifest.xml" \
    --min-sdk-version 29 --target-sdk-version 34
javac --release 11 -cp "$platform" -d "$work/classes" "$work/HandsetSpeech.java" "$src"/{GpsPlan,Handset}.java
jar cf "$work/test.jar" -C "$work/classes" .
"$tools/d8" --lib "$platform" --min-api 29 --output "$work/dex" "$work/test.jar"
(cd "$work/dex" && zip -q ../base.apk classes.dex)
"$tools/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
keytool -genkeypair -keystore "$work/test.p12" -alias speech -storepass android -keyalg EC \
    -validity 1 -dname "CN=Disposable Speech Test" </dev/null
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass pass:android \
    --out "${1:?Supply an absolute output APK path}" "$work/aligned.apk"
