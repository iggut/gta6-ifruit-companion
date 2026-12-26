#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
src=../src/com/gta6/ifruit
sdk=${ANDROID_HOME:-$HOME/Android/sdk}/platforms/android-${ANDROID_PLATFORM:-35}/android.jar
javac --release 11 -cp "$sdk" -d "$out" "$src"/{TouchController,PhoneViewport,EdgeFill,GridDetector,Config,CompanionClient,HttpWire,NoticeState,PhonePrompt,PhoneSound,WsClient,PhoneSession}.java ./*.java
for test in *Test.java; do
    java -cp "$out:$sdk" "com.gta6.ifruit.${test%.java}"
done
./transport/run.sh
