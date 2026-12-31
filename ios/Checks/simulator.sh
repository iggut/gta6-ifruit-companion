#!/usr/bin/env bash
# Only the simulator, without a signing team or a physical device.
set -euo pipefail
cd "$(dirname "$0")/.."
xcodegen generate --spec project.yml
device=$(xcrun simctl list devices available --json | python3 -c '
import json, sys
devices = json.load(sys.stdin)["devices"]
phones = [(tuple(map(int, runtime.split(".iOS-")[1].split("-"))), d["udid"])
          for runtime, entries in devices.items() if ".iOS-" in runtime
          for d in entries if d["name"].startswith("iPhone") and d["isAvailable"]]
if not phones or max(phones)[0] < (17,):
    sys.exit("Install an iOS 17 or newer iPhone simulator in Xcode")
print(max(phones)[1])
')
xcodebuild test -project iFruitCompanion.xcodeproj -scheme iFruitCompanion \
    -destination "platform=iOS Simulator,id=$device" -parallel-testing-enabled NO \
    -derivedDataPath "$PWD/DerivedData" -quiet
