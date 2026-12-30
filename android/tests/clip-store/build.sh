#!/usr/bin/env bash
# Build only in the camera test's private temporary folder. Sign to match the target app.
set -euo pipefail
umask 077
out=$(realpath -e "${1:?pass the temporary build folder}")
cd "$(dirname "$0")"
key=${KEYSTORE:-../../debug.keystore}
test -f "$key" || { echo "Set KEYSTORE to the key used to build the APK" >&2; exit 1; }
sdk=${ANDROID_HOME:-$HOME/Android/sdk}
bt=$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}
platform=$sdk/platforms/android-${ANDROID_PLATFORM:-35}/android.jar
mkdir "$out/classes" "$out/dex"
"$bt/aapt2" link -o "$out/test.zip" -I "$platform" --manifest AndroidManifest.xml \
    --min-sdk-version 29 --target-sdk-version 34
javac --release 11 -cp "$platform" -d "$out/classes" ClipTest.java ResizeStop.java
jar cf "$out/test.jar" -C "$out/classes" .
"$bt/d8" --release --lib "$platform" --min-api 29 --output "$out/dex" "$out/test.jar"
(cd "$out/dex" && zip -q "$out/test.zip" classes.dex)
"$bt/zipalign" -f 4 "$out/test.zip" "$out/aligned.zip"
"$bt/apksigner" sign --ks "$key" --ks-pass pass:android --key-pass pass:android \
    --out "$out/test.apk" "$out/aligned.zip"
