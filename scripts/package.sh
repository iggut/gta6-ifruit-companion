#!/usr/bin/env bash
# Build a consistent offline bundle from the signed APK pinned in the source tree.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -f docs/release-checklist.md ]] && grep -q '^- \[ \]' docs/release-checklist.md; then
    printf '%s\n' 'Open release items in docs/release-checklist.md' >&2
    grep '^- \[ \]' docs/release-checklist.md >&2
fi
pengvin_only=false
if [[ ${1:-} == --pengvin-only ]]; then
    pengvin_only=true
    shift
fi
version=$(cat VERSION)
code=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' android/AndroidManifest.xml)
out=${1:-dist/v$version}
mkdir -p "$out"
out=$(realpath "$out")
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mod=pengvin/ifruit-companion
native=$mod/native
apk=$native/assets/iFruitCompanion.apk
(cd "$native/assets" && sha256sum -c apk.sha256)
tools=${ANDROID_HOME:-$HOME/Android/sdk}/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}
"$tools/apksigner" verify --print-certs "$apk" | grep -F 'certificate SHA-256 digest: 69a1472f376500cfb5fb07f348113f6ad399c661c0b0286f3130bc28bd28c9d9'
"$tools/aapt2" dump badging "$apk" | grep -F "package: name='com.gta6.ifruit' versionCode='$code' versionName='$version'"
"$tools/zipalign" -c 4 "$apk"
cp "$apk" "$out/"
dest="$stage/ifruit-companion"
mkdir -p "$dest/relay" "$dest/tests" "$dest/sdk"
cp "$mod"/sdk/{README.md,ifruit_phone.rs,REGISTERED.md,ifruit_app.rs,build_pandamart.py,pandamart-7.0.1.patch,LICENSE-PandaMart-MIT.txt} "$dest/sdk/"
cp "$mod"/sdk/{build_sunshine.py,real-garages-vi-0.17.2.patch,LICENSE-Real-Garages-VI-MIT.txt} "$dest/sdk/"
cp "$mod"/sdk/{build_vicenet.py,vicenet-2.2.3.patch,LICENSE-ViceNet-MIT.txt} "$dest/sdk/"
target=$(realpath -m "${CARGO_TARGET_DIR:-$mod/target}")
(
    # Apply the same mappings to dependencies and to the cdylib. Cargo's
    # encoded form keeps each mapping intact even in a path with spaces.
    flags=${CARGO_ENCODED_RUSTFLAGS-${RUSTFLAGS:-}}
    if [[ ! -v CARGO_ENCODED_RUSTFLAGS ]]; then
        flags=${flags// /$'\x1f'}
    fi
    for mapping in "$HOME=/builder" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$PWD=/ifruit" "$target=/target"; do
        flags+=${flags:+$'\x1f'}"--remap-path-prefix=$mapping"
    done
    cd "$mod"
    CARGO_ENCODED_RUSTFLAGS="$flags" cargo build --locked --release --target-dir "$target"
)
cp "$mod"/{LICENSE,README.md,VISE.md,icon.svg,mod.toml,renderer.py,native/LICENSE.go-qrcode} "$dest/"
cp "$target/release/libpengvin_ifruit_companion.so" "$dest/"
cp "$mod"/{pengvin-0.3.1-phone.patch,pengvin-post-paint.patch,pengvin-phone-view.patch} "$dest/"
cp "$mod"/tests/{e2e,test_e2e}.py "$dest/tests/"
cp "$mod"/relay/{ifruit-relay.py,install-relay.sh} "$dest/relay/"
tar --sort=name --owner=0 --group=0 --numeric-owner -C "$stage" -czf "$out/ifruit-companion-pengvin-linux-x86_64.tar.gz" ifruit-companion
if [[ $pengvin_only == true ]]; then
    cd "$out"
    sha256sum iFruitCompanion.apk ifruit-companion-pengvin-linux-x86_64.tar.gz > SHA256SUMS.txt
    sha256sum -c SHA256SUMS.txt
    exit 0
fi
install -m755 relay/ifruit-relay.py "$out/ifruit-relay.py"
# Create a fresh archive so removed files cannot linger across packaging runs.
zip -q "$stage/ifruit-companion-relay.zip" LICENSE relay/{ifruit-relay.py,install-relay.sh,README.md,ifruit-companion.service.example}
mv "$stage/ifruit-companion-relay.zip" "$out/"
./vodka/package.sh "$out"
RUSTUP_TOOLCHAIN=1.98.1 IFRUIT_OUTPUT="$out" ./vodka/asi/package.sh
(
    cd "$native"
    for os in linux windows; do
        name=ifruit-relay-$os-x86_64
        if [[ $os == windows ]]; then name+=.exe; fi
        GOOS=$os GOARCH=amd64 CGO_ENABLED=0 go build -mod=readonly -buildvcs=false -trimpath -ldflags='-s -w' -o "$out/$name" .
    done
)
install -m644 "$native/LICENSE.go-qrcode" "$out/"
(
    cd "$out"
    sha256sum iFruitCompanion.apk ifruit-companion-pengvin-linux-x86_64.tar.gz \
        ifruit-companion-vodka-standalone.zip ifruit-companion-vodka-vise.zip ifruit-relay-linux-x86_64 \
        ifruit-relay-windows-x86_64.exe LICENSE.go-qrcode \
        ifruit-relay.py ifruit-companion-relay.zip > SHA256SUMS.txt
    sha256sum -c SHA256SUMS.txt
)
