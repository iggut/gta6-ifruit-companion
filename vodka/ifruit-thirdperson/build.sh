#!/usr/bin/env bash
set -euo pipefail
dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
out="$dir/ifruit-thirdperson.asi"
x86_64-w64-mingw32-g++ -std=c++20 -O2 -Wall -Wextra -shared \
    -static -static-libgcc -static-libstdc++ \
    -Wl,--subsystem,windows -Wl,--kill-at \
    "$dir/src/ifruit_thirdperson.cpp" \
    -lpsapi \
    -o "$out"
ls -lh "$out"
