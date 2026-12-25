#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
(cd ../../pengvin/ifruit-companion/native/assets && sha256sum -c apk.sha256)
./build.sh
python3 package.py
