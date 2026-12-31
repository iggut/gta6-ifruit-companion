#!/usr/bin/env bash
# Unified check entrypoint for PengVIn, Vodka, host relay, and Android JVM tests.
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
vodka_src="${VODKA_SRC:-}"
emulator=false
mod_replays=false
python="${PYTHON:-python3}"
while (( $# > 0 )); do
    case "$1" in
        --mod-replays)
            mod_replays=true
            shift
            ;;
        --emulator)
            emulator=true
            shift
            ;;
        --vodka)
            if (( $# < 2 )); then
                echo "Usage: $0 [--mod-replays] [--emulator] [--vodka <vodka-checkout>]" >&2
                exit 2
            fi
            vodka_src="$2"
            shift 2
            ;;
        *)
            echo "Usage: $0 [--mod-replays] [--emulator] [--vodka <vodka-checkout>]" >&2
            exit 2
            ;;
    esac
done

if [[ "$mod_replays" == true ]]; then
    # Cargo runs in the crate directory. Resolve caller-relative paths once.
    for name in IFRUIT_VISE_TEST_MODS IFRUIT_VICENET_CATALOG IFRUIT_LUAU; do
        path=${!name:-}
        if [[ $name == IFRUIT_LUAU ]]; then
            if [[ ! -f $path || ! -x $path ]]; then
                echo "Set IFRUIT_LUAU to the Luau interpreter executable." >&2
                exit 2
            fi
        elif [[ ! -d $path ]]; then
            echo "Set $name to a local directory. See docs/development.md." >&2
            exit 2
        fi
        path=$(realpath -e -- "$path")
        export "$name=$path"
    done
    # A successful exit alone would let a compiler or no-op stand in for Luau.
    (
        probe=$(mktemp --suffix=.luau)
        trap 'rm -f -- "$probe"' EXIT
        echo 'local n: number = 6; print(n * 7)' > "$probe"
        if ! answer=$("$IFRUIT_LUAU" "$probe") || [[ $answer != 42 ]]; then
            echo "IFRUIT_LUAU could not execute the Luau check." >&2
            exit 2
        fi
    )
fi

cd -- "$repo"

echo "==> Checking relay copy sync"
for file in ifruit-relay.py install-relay.sh; do
    if ! cmp -s "relay/$file" "pengvin/ifruit-companion/relay/$file"; then
        echo "Error: pengvin/ifruit-companion/relay/$file differs from relay/$file. Run ./scripts/sync-relay.sh." >&2
        exit 1
    fi
done

echo "==> Checking native relay, web client and bundled APK"
"$python" - <<'PYTHON'
from pathlib import Path
import runpy
web = runpy.run_path('relay/ifruit-relay.py')['WEB_COMPANION_HTML']
if Path('pengvin/ifruit-companion/native/assets/web.html').read_bytes() != web:
    raise SystemExit('Bundled web client is stale. Run ./scripts/sync-relay.sh.')
PYTHON
(
    cd pengvin/ifruit-companion/native
    (cd assets && sha256sum -c apk.sha256)
    test -z "$(gofmt -l .)"
    go vet ./...
    go test -race -timeout 45s ./...
)
"$python" scripts/test-native.py
echo "==> Checking PengVIn formatting"
cargo fmt --manifest-path pengvin/ifruit-companion/Cargo.toml -p pengvin-ifruit-companion --check

echo "==> Checking PengVIn Clippy lints (-D warnings)"
cargo clippy --locked --manifest-path pengvin/ifruit-companion/Cargo.toml -p pengvin-ifruit-companion --all-targets -- -D warnings

echo "==> Running PengVIn unit tests (-D warnings)"
RUSTFLAGS="-D warnings" cargo test --manifest-path pengvin/ifruit-companion/Cargo.toml

if [[ "$mod_replays" == true ]]; then
    # The normal suites also consume these fixtures for all three ViceNet versions
    # and the generated notice writers. Only the installed VISE cases are ignored.
    echo "==> Checking the VISE phone protocol with Luau"
    LUAU="$IFRUIT_LUAU" bash pengvin/ifruit-companion/tests/test-vise-protocol.sh
    bash phone-alerts/test.sh
    echo "==> Replaying VISE phone mods with Luau"
    RUSTFLAGS="-D warnings" cargo test --offline --locked --manifest-path pengvin/ifruit-companion/Cargo.toml \
        vise:: -- --ignored --nocapture
fi

if [[ -n "${IFRUIT_KIT_SOURCE:-}" ]]; then
    echo "==> Checking the optional phone-kit runtime, browser and local transports"
    "${IFRUIT_KIT_PYTHON:-$python}" -m unittest discover -s phonekit -p 'test_*.py'
fi

echo "==> Checking direct taps in registered PengVIn apps"
targets=pengvin/ifruit-companion/tests/phone-targets/Cargo.toml
cargo fmt --manifest-path "$targets" --check
cargo clippy --locked --manifest-path "$targets" --all-targets -- -D warnings
cargo test --locked --manifest-path "$targets"

echo "==> Testing the isolated PengVIn call fixture"
calls=pengvin/ifruit-companion/tests/phone-calls/Cargo.toml
cargo fmt --manifest-path "$calls" --check
cargo clippy --locked --manifest-path "$calls" --all-targets -- -D warnings
cargo test --locked --manifest-path "$calls"

echo "==> Checking the PengVIn installer"
"$python" pengvin/ifruit-companion/tests/test_installer.py

echo "==> Checking the VISE installer"
"$python" vodka/asi/tests/installer.py
"$python" vodka/asi/tests/gallery_exporter.py

echo "==> Checking the Vodka launch environment"
bash vodka/launch/test-presentation.sh

echo "==> Testing Vodka wake readiness and camera response"
(
    temp=$(mktemp -d)
    trap 'rm -f -- "$temp/wake" "$temp/exit" "$temp/display" "$temp/canvas_input" "$temp/camera_motion"; rmdir -- "$temp"' EXIT
    rustc --edition 2024 -D warnings --test vodka/standalone/wake.rs -o "$temp/wake"
    "$temp/wake"
    rustc --edition 2024 -D warnings --test vodka/asi/src/exit.rs -o "$temp/exit"
    "$temp/exit"
    rustc --edition 2024 -D warnings --test vodka/asi/src/display.rs -o "$temp/display"
    "$temp/display"
    rustc --edition 2024 -D warnings --test vodka/asi/src/canvas_input.rs -o "$temp/canvas_input"
    "$temp/canvas_input"
    rustc --edition 2024 -D warnings --test pengvin/ifruit-companion/src/camera_motion.rs -o "$temp/camera_motion"
    "$temp/camera_motion"
)

echo "==> Running relay unit tests"
"$python" -m unittest discover -s relay -p 'test_*.py'

echo "==> Running web client and PengVIn helper tests"
node --test relay/test_web.cjs
"$python" -m unittest discover -s pengvin/ifruit-companion/tests -p 'test_*.py'

if ! command -v javac >/dev/null 2>&1 && [[ -d /home/iggut/.local/jdk-17 ]]; then
    export JAVA_HOME=/home/iggut/.local/jdk-17
fi

echo "==> Running Android JVM tests"
bash android/tests/run.sh
bash android/tests/phone-alert/run.sh
bash android/tests/privacy/run.sh
(
    cd android/arcore
    classes=$(mktemp -d)
    trap 'rm -rf -- "$classes"' EXIT
    javac --release 11 -d "$classes" src/debug/java/com/gta6/ifruit/ArMotion.java tests/ArMotionTest.java
    java -cp "$classes" com.gta6.ifruit.ArMotionTest
)

if [[ "$emulator" == true ]]; then
    echo "==> Building Android APK and exercising a disposable emulator"
    if [[ ${IFRUIT_TEST_BUNDLED_APK:-0} != 1 ]]; then ./android/build.sh; fi
    "$python" android/tests/test_live_camera.py
    "$python" android/tests/emulator.py
fi

if [[ -n "$vodka_src" ]]; then
    echo "==> Checking Vodka patch and cross-compile ($vodka_src)"
    "$repo/vodka/build.sh" --check "$vodka_src"
fi

echo "All checks passed."
