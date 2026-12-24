#!/usr/bin/env bash
# Unified check entrypoint for PengVIn, Vodka, host relay, and Android JVM tests.
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
vodka_src="${VODKA_SRC:-}"
while (( $# > 0 )); do
    case "$1" in
        --vodka)
            if (( $# < 2 )); then
                echo "Usage: $0 [--vodka <vodka-checkout>]" >&2
                exit 2
            fi
            vodka_src="$2"
            shift 2
            ;;
        *)
            echo "Usage: $0 [--vodka <vodka-checkout>]" >&2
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

echo "==> Checking PengVIn formatting"
cargo fmt --manifest-path pengvin/ifruit-companion/Cargo.toml -p pengvin-ifruit-companion --check

echo "==> Running PengVIn unit tests (-D warnings)"
RUSTFLAGS="-D warnings" cargo test --manifest-path pengvin/ifruit-companion/Cargo.toml

echo "==> Running relay unit tests"
python3 -m unittest discover -s relay -p 'test_*.py'

if ! command -v javac >/dev/null 2>&1 && [[ -d /home/iggut/.local/jdk-17 ]]; then
    export JAVA_HOME=/home/iggut/.local/jdk-17
fi

echo "==> Running Android JVM tests"
bash android/tests/run.sh

if [[ -n "$vodka_src" ]]; then
    echo "==> Checking Vodka patch and cross-compile ($vodka_src)"
    patch="$repo/vodka/vodka-phone-companion.patch"
    if ! git -C "$vodka_src" apply --reverse --check "$patch" 2>/dev/null; then
        git -C "$vodka_src" apply --check "$patch"
    fi
    "$repo/vodka/build.sh" --check "$vodka_src"
fi

echo "All checks passed."
