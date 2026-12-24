#!/usr/bin/env bash
# Copy canonical relay files into the PengVIn mod package directory.
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
dst="$repo/pengvin/ifruit-companion/relay"
mkdir -p -- "$dst"
install -m755 "$repo/relay/ifruit-relay.py" "$dst/ifruit-relay.py"
install -m755 "$repo/relay/install-relay.sh" "$dst/install-relay.sh"
echo "Synced relay files into pengvin/ifruit-companion/relay/"
