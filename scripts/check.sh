#!/usr/bin/env bash
# Unified check entrypoint for PengVIn, Vodka, host relay, and Android JVM tests.
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
vodka_src="${VODKA_SRC:-}"
emulator=false
python="${PYTHON:-python3}"
while (( $# > 0 )); do
    case "$1" in
        --emulator)
            emulator=true
            shift
            ;;
        --vodka)
            if (( $# < 2 )); then
                echo "Usage: $0 [--emulator] [--vodka <vodka-checkout>]" >&2
                exit 2
            fi
            vodka_src="$2"
            shift 2
            ;;
        *)
            echo "Usage: $0 [--emulator] [--vodka <vodka-checkout>]" >&2
            exit 2
            ;;
    esac
done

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

echo "==> Testing Vodka wake readiness"
(
    temp=$(mktemp -d)
    trap 'rm -f -- "$temp/wake"; rmdir -- "$temp"' EXIT
    rustc --edition 2024 -D warnings --test vodka/standalone/wake.rs -o "$temp/wake"
    "$temp/wake"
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

if [[ "$emulator" == true ]]; then
    echo "==> Building Android APK and exercising a disposable emulator"
    if [[ ${IFRUIT_TEST_BUNDLED_APK:-0} != 1 ]]; then ./android/build.sh; fi
    "$python" android/tests/emulator.py
fi

if [[ -n "$vodka_src" ]]; then
    echo "==> Checking Vodka patch and cross-compile ($vodka_src)"
    "$repo/vodka/build.sh" --check "$vodka_src"
fi

echo "All checks passed."
