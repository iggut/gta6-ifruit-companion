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
# Exercise the production restore and publish loops without pairing or
# requesting access to any other app's notifications.
python3 - "$src/HandsetService.java" "$work/MessageCards.java" <<'PYTHON'
from pathlib import Path
import sys
service = Path(sys.argv[1]).read_text()
template = Path('MessageCards.java').read_text()
# Keep the app's visibility and update flags. The fixture has no launcher.
start = service.index('return new Notification.Builder(this, channel)')
builder = service[start:service.index(';', start) + 1]
builder = builder.replace('R.drawable.ic_handset', 'android.R.drawable.ic_dialog_info')
template = template.replace('// INSERT_CARD', builder.replace('.setContentIntent(open)', ''))
for key, start, end in [
    ('RESTORE', 'MessageHistory history = new MessageHistory(', 'boolean vibrate = false;'),
    ('PUBLISH', 'for (MessageHistory.Conversation c : history.cards())', 'if (vibrate &&'),
]:
    i = service.index(start)
    template = template.replace('// INSERT_' + key, service[i:service.index(end, i)].rstrip())
Path(sys.argv[2]).write_text(template)
PYTHON
cat >"$work/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.gta6.ifruit.messagecheck">
    <uses-permission android:name="android.permission.POST_NOTIFICATIONS"/>
    <application android:testOnly="true" android:allowBackup="false" android:label="iFruit message check"/>
    <instrumentation android:name="com.gta6.ifruit.MessageCards" android:targetPackage="com.gta6.ifruit.messagecheck"/>
</manifest>
XML
"$tools/aapt2" link -o "$work/base.apk" -I "$platform" --manifest "$work/AndroidManifest.xml" \
    --min-sdk-version 33 --target-sdk-version 34
javac --release 11 -cp "$platform" -d "$work/classes" "$work/MessageCards.java" "$src"/MessageHistory.java
jar cf "$work/test.jar" -C "$work/classes" .
"$tools/d8" --lib "$platform" --min-api 33 --output "$work/dex" "$work/test.jar"
(cd "$work/dex" && zip -q ../base.apk classes.dex)
"$tools/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
keytool -genkeypair -keystore "$work/test.p12" -alias speech -storepass android -keyalg EC \
    -validity 1 -dname "CN=Disposable Message Test" </dev/null
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass pass:android \
    --out "${1:?Supply an absolute output APK path}" "$work/aligned.apk"
