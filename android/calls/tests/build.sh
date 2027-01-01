#!/usr/bin/env bash
# Build an isolated, test-only instrumentation APK. No device access.
set -euo pipefail
cd "$(dirname "$0")"
sdk=${ANDROID_HOME:-$HOME/Android/sdk}
tools=$sdk/build-tools/${ANDROID_BUILD_TOOLS:-36.0.0}
platform=$sdk/platforms/android-36/android.jar
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/classes" "$work/dex"
cat >"$work/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.gta6.ifruit.calloutputcheck">
    <application android:testOnly="true" android:allowBackup="false" android:label="iFruit call output check"/>
    <instrumentation android:name="com.gta6.ifruit.CallOutputCheck" android:targetPackage="com.gta6.ifruit.calloutputcheck"/>
</manifest>
XML
"$tools/aapt2" link -o "$work/base.apk" -I "$platform" --manifest "$work/AndroidManifest.xml" \
    --min-sdk-version 36 --target-sdk-version 34
javac --release 11 -cp "$platform" -d "$work/classes" CallOutputCheck.java ../../src/com/gta6/ifruit/StoryCallOutput.java
jar cf "$work/test.jar" -C "$work/classes" .
"$tools/d8" --lib "$platform" --min-api 36 --output "$work/dex" "$work/test.jar"
(cd "$work/dex" && zip -q ../base.apk classes.dex)
"$tools/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
keytool -genkeypair -keystore "$work/test.p12" -alias speech -storepass android -keyalg EC \
    -validity 1 -dname "CN=Disposable Call Output Test" </dev/null
"$tools/apksigner" sign --ks "$work/test.p12" --ks-pass pass:android \
    --out "${1:?Supply an absolute output APK path}" "$work/aligned.apk"
