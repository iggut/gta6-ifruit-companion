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
mkdir -p "$dest/relay" "$dest/tests" "$dest/sdk" "$dest/phonekit"
cp phonekit/{adapter.py,controls.luau,touch.js} "$dest/phonekit/"
cp docs/phone-kit.md "$dest/phonekit/README.md"
cp "$mod"/sdk/{README.md,ifruit_phone.rs,REGISTERED.md,ifruit_app.rs,build_pandamart.py,pandamart-common.patch,pandamart-7.0.1.patch,pandamart-8.0.0.patch,LICENSE-PandaMart-MIT.txt} "$dest/sdk/"
cp "$mod"/sdk/{build_phone_maps.py,phone_maps.rs,phone-maps-0.3.2.patch} "$dest/sdk/"
cp "$mod"/sdk/{build_garage_lens.py,garage-lens-0.6.0.patch,LICENSE-Garage-Lens-MIT.txt} "$dest/sdk/"
cp "$mod"/sdk/{build_sunshine.py,real-garages-vi-0.17.2.patch,real-garages-vi-0.20.0.patch,real-garages-vi-0.23.1.patch,LICENSE-Real-Garages-VI-MIT.txt} "$dest/sdk/"
cp "$mod"/sdk/{build_vicenet.py,vicenet-2.2.3.patch,vicenet-2.2.40.patch,LICENSE-ViceNet-MIT.txt} "$dest/sdk/"
target=$(realpath -m "${CARGO_TARGET_DIR:-$mod/target}")
(
    source scripts/rust-paths.sh
    ifruit_remap_build_paths "$PWD" "$target"
    cd "$mod"
    cargo build --locked --release --target-dir "$target"
)
cp "$mod"/{LICENSE,LICENSE.OpenH264,README.md,VISE.md,icon.svg,mod.toml,renderer.py,install.py,native/LICENSE.go-qrcode} "$dest/"
cp -R "$mod/images" "$dest/"
cp "$target/release/libpengvin_ifruit_companion.so" "$dest/"
cp "$mod"/{pengvin-0.3.1-phone.patch,pengvin-post-paint.patch,pengvin-phone-view.patch,pengvin-camera-readback.patch} "$dest/"
cp "$mod"/tests/{e2e,test_e2e}.py "$dest/tests/"
cp "$mod"/relay/{ifruit-relay.py,install-relay.sh} "$dest/relay/"
(cd "$dest" && find . -type f -printf '%P\0' | LC_ALL=C sort -z | xargs -0 sha256sum) >"$stage/files.sha256"
mv "$stage/files.sha256" "$dest/"
# A repeated package must not change the catalog hash just because the
# staging directory was created at a different time or with a different umask.
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 --mode='u+rwX,go+rX,go-w' \
    -C "$stage" -czf "$out/ifruit-companion-pengvin-linux-x86_64.tar.gz" ifruit-companion
if [[ $pengvin_only == true ]]; then
    cd "$out"
    sha256sum iFruitCompanion.apk ifruit-companion-pengvin-linux-x86_64.tar.gz > SHA256SUMS.txt
    sha256sum -c SHA256SUMS.txt
    exit 0
fi
install -m755 relay/ifruit-relay.py "$out/ifruit-relay.py"
# Create a fresh archive so removed files cannot linger across packaging runs.
(
    export TZ=UTC
    files=(LICENSE relay/{ifruit-relay.py,install-relay.sh,README.md,ifruit-companion.service.example})
    mkdir "$stage/relay"
    for file in "${files[@]}"; do
        mode=644
        [[ $file == relay/*.py || $file == relay/*.sh ]] && mode=755
        install -m"$mode" "$file" "$stage/$file"
    done
    cd "$stage"
    touch -d @315532800 "${files[@]}"
    zip -q -X ifruit-companion-relay.zip "${files[@]}"
)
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
