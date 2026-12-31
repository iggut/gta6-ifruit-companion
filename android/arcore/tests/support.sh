#!/usr/bin/env bash
# Run after assembleDebug assembleDebugAndroidTest. Never replace an installed preview.
set -euo pipefail
cd "$(dirname "$0")/../build/outputs/apk"
serial=${1:?Supply a test handset serial}
app=com.gta6.ifruit.arpreview
device() { adb -s "$serial" "$@"; }
device get-state | grep -qx device
existing=$(device shell pm list packages -u "$app")
if [[ -n "$existing" ]]; then
    echo "Preview or test package already present. Leaving it untouched." >&2
    exit 1
fi
preview=false
test_apk=false
cleanup() {
    local failed=0
    if "$test_apk"; then device uninstall "$app.test" || failed=1; fi
    if "$preview"; then device uninstall "$app" || failed=1; fi
    if (( failed )); then exit 1; fi
}
trap cleanup EXIT
device install -t --no-incremental debug/CompanionArPreview-debug.apk
preview=true
device install -t --no-incremental androidTest/debug/CompanionArPreview-debug-androidTest.apk
test_apk=true
result=$(device shell am instrument -w "$app.test/com.gta6.ifruit.ArSupportCheck")
printf '%s\n' "$result"
grep -q '^INSTRUMENTATION_CODE: -1' <<<"$result"
grep -q '^INSTRUMENTATION_RESULT: availability=SUPPORTED_INSTALLED' <<<"$result"
