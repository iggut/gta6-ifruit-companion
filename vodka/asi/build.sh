#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p target
fetch() {
    local name=$1 ref=$2 hash=$3 file="target/${1#*/}.tgz"
    if [[ ! -f $file ]]; then
        curl --fail --silent --show-error --location "https://codeload.github.com/$name/tar.gz/$ref" -o "$file"
    fi
    echo "$hash  $file" | sha256sum -c -
    if [[ ! -d target/${name#*/}-$ref ]]; then tar xzf "$file" -C target; fi
}
fetch TsudaKageyu/minhook c3fcafdc10146beb5919319d0683e44e3c30d537 31757833475be039c16359d4e276e718db6ba2ba61a6b870053a112106015822
fetch letilav0/VISE c02c360977d76d03b67ebdbef724b7a802b98caa 237696bb6a30168031e187ca399937a8584f7b33fe503c26edf74278075cb276
fetch libsdl-org/SDL release-3.2.20 f0d9ea12f9e41a17995fec29cfb8dbfe28df75282493b489d3a2a91f30e74fa7
cc=x86_64-w64-mingw32-gcc
cxx=x86_64-w64-mingw32-g++
out=$PWD/target
(cd ../../pengvin/ifruit-companion/native
 CGO_ENABLED=1 GOOS=windows GOARCH=amd64 CC="$cc" go build -mod=readonly -trimpath -buildvcs=false -tags ifruit_asi -buildmode=c-archive -o "$out/relay.a" .)
cargo build --locked --release --target x86_64-pc-windows-gnu
(cd target
 # MinHook 1.3.4 disassembles one instruction *past* the copied
 # prologue. An AVX instruction there is never relocated and HDE64
 # cannot decode it. Keep rejecting every error in relocated bytes.
 sed 's/if (hs.flags \& F_ERROR)/if (oldPos < sizeof(JMP_REL) \&\& (hs.flags \& F_ERROR))/' minhook-*/src/trampoline.c > trampoline.c
 "$cc" -O2 -I minhook-*/src -c minhook-*/src/{hook,buffer,hde/hde64}.c trampoline.c
 "$cxx" -DIFRUIT_VERSION=\"$(cat ../../../VERSION)\" -std=c++20 -O2 -Wall -I minhook-*/include -I VISE-*/sdk/include -I SDL-*/include -c ../plugin.cpp ../gpu.cpp
 "$cxx" -o ifruit-companion.asi -shared -static -s -Wl,--no-insert-timestamp plugin.o gpu.o hook.o buffer.o trampoline.o hde64.o x86_64-pc-windows-gnu/release/libifruit_asi.a relay.a -ld3d12 -ldxguid -lws2_32 -luserenv -lbcrypt -lntdll -lsynchronization
)
