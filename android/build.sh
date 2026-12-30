#!/usr/bin/env bash
# Builds iFruitCompanion.apk with the Android SDK build tools only (no Gradle).
set -euo pipefail
cd "$(dirname "$0")"

SDK=${ANDROID_HOME:-$HOME/Android/sdk}
BUILD_TOOLS_VER=${ANDROID_BUILD_TOOLS:-35.0.0}
PLATFORM_VER=${ANDROID_PLATFORM:-35}
BT="$SDK/build-tools/$BUILD_TOOLS_VER"
PLATFORM="$SDK/platforms/android-$PLATFORM_VER/android.jar"
OUT=build
KS="${KEYSTORE:-$PWD/debug.keystore}"

if ! command -v javac >/dev/null 2>&1; then
    echo "Error: javac not found. Install JDK 17+ and set JAVA_HOME." >&2
    exit 1
fi
if [[ ! -d "$BT" ]]; then
    echo "Error: Android build-tools $BUILD_TOOLS_VER not found at $BT." >&2
    echo "Set ANDROID_HOME and/or ANDROID_BUILD_TOOLS to match your SDK installation." >&2
    exit 1
fi
if [[ ! -f "$PLATFORM" ]]; then
    echo "Error: Android platform android-$PLATFORM_VER not found at $PLATFORM." >&2
    echo "Set ANDROID_HOME and/or ANDROID_PLATFORM to match your SDK installation." >&2
    exit 1
fi

rm -rf "$OUT"
mkdir -p "$OUT/gen" "$OUT/classes" "$OUT/dex"

# 1. resources
"$BT/aapt2" compile --dir res -o "$OUT/res.zip"
"$BT/aapt2" link -o "$OUT/base.apk" -I "$PLATFORM" --manifest AndroidManifest.xml \
    --java "$OUT/gen" --min-sdk-version 29 --target-sdk-version 34 "$OUT/res.zip"

# 2. java -> classes
mapfile -t SRCS < <(find src "$OUT/gen" -name '*.java')
javac --release 11 -classpath "$PLATFORM" -d "$OUT/classes" "${SRCS[@]}"

# 3. classes -> dex
jar cf "$OUT/classes.jar" -C "$OUT/classes" .
"$BT/d8" --release --lib "$PLATFORM" --min-api 29 --output "$OUT/dex" "$OUT/classes.jar"
# Info-ZIP includes the DEX file times in the signed APK.
if [[ -n ${SOURCE_DATE_EPOCH:-} ]]; then
    touch -d "@$SOURCE_DATE_EPOCH" "$OUT/dex/classes.dex"
fi
(cd "$OUT/dex" && zip -q ../base.apk classes.dex)

# 4. align + sign
"$BT/zipalign" -f 4 "$OUT/base.apk" "$OUT/aligned.apk"
if [[ ! -f "$KS" ]]; then
    keytool -genkeypair -keystore "$KS" -alias androiddebugkey \
        -storepass android -keypass android -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android --key-pass pass:android \
    --out iFruitCompanion.apk "$OUT/aligned.apk"

echo "Built $PWD/iFruitCompanion.apk"
"$BT/aapt2" dump badging iFruitCompanion.apk | sed -n "1,4p"
