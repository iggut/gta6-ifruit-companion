#!/usr/bin/env bash
# Run after build.sh fetches and verifies the pinned VISE SDK.
set -euo pipefail
cd "$(dirname "$0")"/../target
mkdir -p tests
rustc --edition 2024 --test ../src/pacing.rs -o tests/pacing
./tests/pacing
rustc --edition 2024 --test ../src/exit.rs -o tests/exit
./tests/exit
rustc --edition 2024 -D warnings --test ../src/display.rs -o tests/display
./tests/display
c++ -std=c++20 -Wall -Wextra -Werror -I VISE-*/sdk/include -I VISE-*/core/include \
   ../tests/android_tile.cpp -o tests/android_tile
python3 -c 'from pathlib import Path; import zlib; Path("tests/setup.rgba").write_bytes(zlib.decompress(Path("../../../pengvin/ifruit-companion/src/android_setup.z").read_bytes()))'
./tests/android_tile
c++ -std=c++20 -Wall -Wextra -Werror -I VISE-*/sdk/include \
   ../tests/phone_events.cpp -o tests/phone_events
./tests/phone_events
c++ -std=c++20 -Wall -Wextra -Werror ../tests/standalone_host.cpp -o tests/standalone_host
./tests/standalone_host
