#!/usr/bin/env bash
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
output=${1:-"$repo/dist"}
mkdir -p -- "$output"
output=$(cd -- "$output" && pwd -P)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT

cd -- "$repo"
for file in LICENSE README.md relay/ifruit-relay.py relay/README.md relay/ifruit-companion.service.example vodka/README.md vodka/NOTES.md \
    vodka/vodka-phone-{companion,input}.patch vodka/launch/run-vicelauncher.cmd vodka/standalone/*.rs \
    pengvin/ifruit-companion/native/{go.mod,go.sum,LICENSE.go-qrcode,*.go,assets/*} \
    pengvin/ifruit-companion/src/{managed,server,input_queue,phone_touch,ws}.rs; do
    install -Dm644 "$file" "$stage/$file"
done
for file in relay/install-relay.sh vodka/build.sh vodka/launch/Play-Vodka.sh; do
    install -Dm755 "$file" "$stage/$file"
done

asset=ifruit-companion-vodka-standalone.zip
(cd -- "$stage" && zip -q -r "$asset" LICENSE README.md relay vodka pengvin)
mv -- "$stage/$asset" "$output/$asset"
printf '%s\n' "$output/$asset"
