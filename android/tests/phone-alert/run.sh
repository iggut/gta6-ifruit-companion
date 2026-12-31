#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
javac --release 11 -d "$out" src/com/gta6/ifruit/PhoneAlertPolicy.java tests/phone-alert/PhoneAlertPolicyTest.java
java -ea -cp "$out" com.gta6.ifruit.PhoneAlertPolicyTest
python3 - <<'PY'
from xml.etree.ElementTree import parse
ns = '{http://schemas.android.com/apk/res/android}'
root = parse('AndroidManifest.xml')
listener, = [s for s in root.findall('application/service') if s.get(ns+'name') == '.PhoneAlerts$Listener']
assert listener.get(ns+'permission') == 'android.permission.BIND_NOTIFICATION_LISTENER_SERVICE'
assert listener.get(ns+'enabled') == listener.get(ns+'exported') == 'false'
assert [a.get(ns+'name') for a in listener.findall('intent-filter/action')] == ['android.service.notification.NotificationListenerService']
for p in root.findall('uses-permission'):
    assert p.get(ns+'name') not in ['android.permission.BIND_NOTIFICATION_LISTENER_SERVICE', 'android.permission.QUERY_ALL_PACKAGES']
print('Optional Android listener disabled by default')
PY
