#!/usr/bin/env bash
# Build the standalone companion into the supported Vodka source release.
set -euo pipefail

check_only=0
if (( $# >= 1 )) && [[ $1 == --check ]]; then
    check_only=1
    shift
fi
if (( $# < 1 || $# > 2 )); then
    echo "Usage: $0 [--check] <Vodka v0.9.0-rc.2 checkout> [cargo target directory]" >&2
    exit 2
fi
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
source_dir=$(cd -- "$1" && pwd -P)
target_dir=${2:-"$source_dir/target-ifruit"}
base=$(git -C "$source_dir" rev-parse HEAD)
if [[ $base != 1066fa2b1815* ]]; then
    echo "Build from Vodka v0.9.0-rc.2 (1066fa2b1815)." >&2
    exit 1
fi
# Check host tools before changing a source checkout. Vodka builds HLSL even
# for cargo check. Resolve a relative DXC path before entering the checkout.
for tool in go cargo cargo-xwin; do
    if ! command -v "$tool" >/dev/null; then
        echo "Missing $tool. See vodka/README.md for build prerequisites." >&2
        exit 1
    fi
done
compiler=$(type -P -- "${DXC:-dxc}" || true)
if [[ ! -x "$compiler" || -d "$compiler" ]] || ! "$compiler" --version >/dev/null 2>&1; then
    echo "Cannot run the DirectX Shader Compiler. Set DXC to the host dxc executable or add it to PATH." >&2
    exit 1
fi
export DXC="$(cd -- "$(dirname -- "$compiler")" && pwd -P)/$(basename -- "$compiler")"
mkdir -p -- "$target_dir"
target_dir=$(cd -- "$target_dir" && pwd -P)
# Separate patches let existing source installations upgrade in place.
patches=()
for patch in "$repo"/vodka/vodka-phone-{companion,input,gallery}.patch; do
    if ! git -C "$source_dir" apply --reverse --check "$patch" 2>/dev/null; then
        patches+=("$patch")
    fi
done
if (( ${#patches[@]} )); then
    git -C "$source_dir" apply --check "${patches[@]}"
    git -C "$source_dir" apply "${patches[@]}"
fi
install -m644 "$repo/vodka/standalone/phone_companion.rs" "$source_dir/crates/larp-gpu/src/phone_companion.rs"
stage="$source_dir/crates/larp-hle/src/ifruit"
mkdir -p -- "$stage"
install -m644 "$repo/vodka/asi/src/gallery.rs" "$stage/gallery.rs"
for file in camera.rs host.rs reverse.rs runtime.rs view.rs wake.rs; do
    install -m644 "$repo/vodka/standalone/$file" "$stage/$file"
done
(cd "$repo/pengvin/ifruit-companion/native" &&
    CGO_ENABLED=0 GOOS=windows GOARCH=amd64 go build -mod=readonly -buildvcs=false -trimpath -ldflags="-s -w" -o "$stage/ifruit-relay.exe" .)
install -Dm644 "$repo/pengvin/ifruit-companion/src/vise/standby.rs" "$stage/vise/standby.rs"
for file in managed.rs server.rs notice.rs camera_motion.rs handset.rs handset_observer.rs gps.rs cues.rs input_queue.rs phone_touch.rs ws.rs; do
    install -m644 "$repo/pengvin/ifruit-companion/src/$file" "$stage/$file"
done
cd -- "$source_dir"
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C target-cpu=x86-64-v3"
export CARGO_TARGET_DIR="$target_dir"
if (( check_only )); then
    cargo xwin check --release --locked --target x86_64-pc-windows-msvc --bin vodka
else
    cargo xwin build --release --locked --target x86_64-pc-windows-msvc --bin vodka
    printf '%s\n' "$target_dir/x86_64-pc-windows-msvc/release/vodka.exe"
fi
