#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
script=$(mktemp --suffix=.luau)
trap 'unlink "$script"' EXIT
sed '/^-- SCRIPT$/r ifruit_phone_alerts.luau' replay.luau >"$script"
"${IFRUIT_LUAU:-luau}" "$script"
