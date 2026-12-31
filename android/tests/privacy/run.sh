#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
javac --release 11 -d "$out" src/com/gta6/ifruit/SharePrivacy.java tests/privacy/PrivacyTest.java
java -ea -cp "$out" com.gta6.ifruit.PrivacyTest
python3 - <<'PY'
from xml.etree.ElementTree import parse
ns = '{http://schemas.android.com/apk/res/android}'
root = parse('AndroidManifest.xml')
service, = [s for s in root.findall('application/service') if s.get(ns+'name') == '.StopShareTile']
assert service.get(ns+'permission') == 'android.permission.BIND_QUICK_SETTINGS_TILE'
assert service.get(ns+'exported') == 'true'
actions = [a.get(ns+'name') for a in service.findall('intent-filter/action')]
assert actions == ['android.service.quicksettings.action.QS_TILE']
assert all(p.get(ns+'name') != 'android.permission.BIND_QUICK_SETTINGS_TILE' for p in root.findall('uses-permission'))
print("Android system tile binding verified")
PY
