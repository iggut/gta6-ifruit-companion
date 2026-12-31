#!/usr/bin/env bash
# Run only on an explicitly selected Android test device.
set -euo pipefail
cd "$(dirname "$0")"
serial=${1:?Pass an adb test device serial}
package=com.gta6.ifruit.messagecheck
device() { adb -s "$serial" "$@"; }
device get-state | grep -qx device
existing=$(device shell pm list packages "$package")
if [[ -n "$existing" ]]; then
    echo "Test package already installed. Leaving it untouched." >&2
    exit 1
fi
work=$(mktemp -d)
installed=false
cleanup() {
    rm -rf -- "$work"
    if "$installed"; then
        device uninstall "$package"
        remaining=$(device shell pm list packages "$package")
        test -z "$remaining"
    fi
}
trap cleanup EXIT
bash build.sh "$work/test.apk"
device install -t "$work/test.apk"
installed=true
device shell pm grant "$package" android.permission.POST_NOTIFICATIONS
device shell am instrument -w "$package/com.gta6.ifruit.MessageCards" | tee "$work/result"
grep -q '^INSTRUMENTATION_CODE: -1' "$work/result"
grep -q '^INSTRUMENTATION_RESULT: history=.*passed' "$work/result"
