#!/usr/bin/env bash
# Copy canonical relay files into the PengVIn mod package directory.
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
dst="$repo/pengvin/ifruit-companion/relay"
mkdir -p -- "$dst"
install -m755 "$repo/relay/ifruit-relay.py" "$dst/ifruit-relay.py"
install -m755 "$repo/relay/install-relay.sh" "$dst/install-relay.sh"
echo "Synced relay files into pengvin/ifruit-companion/relay/"
python3 - "$repo" <<'PY'
import pathlib, runpy, sys
root = pathlib.Path(sys.argv[1])
web = runpy.run_path(str(root/'relay/ifruit-relay.py'))['WEB_COMPANION_HTML']
(root/'pengvin/ifruit-companion/native/assets/web.html').write_bytes(web)
PY
