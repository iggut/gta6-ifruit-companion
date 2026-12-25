# iFruit Companion for stock Vodka

For installation and upgrading, see [INSTALL.md](INSTALL.md). This is the Windows x64 plugin for stock Vodka. The Android client, relay and PengVIn mod share the version in [VERSION](../../VERSION).

## Build from a Linux checkout

Use Bash, curl, tar, sha256sum, Python 3.11+, MinGW-w64 with GCC/G++ and recent D3D12 headers, Go 1.23+ with cgo, and Rust with the Windows GNU target. The tested toolchain used GCC 16.2, Go 1.27.5 and Rust 1.98.1. Start in the project root.

```bash
rustup target add --toolchain 1.98.1 x86_64-pc-windows-gnu
RUSTUP_TOOLCHAIN=1.98.1 ./vodka/asi/package.sh
(cd "dist/v$(cat VERSION)" && sha256sum -c SHA256SUMS-vodka.txt)
```

The build fetches pinned MinHook, VISE SDK and SDL archives and verifies their checksums. It uses the repository's signed APK and shared web assets. It requires no Vodka source, game files, signing key or Android SDK. The ASI lands in `vodka/asi/target/`. The ZIP in `dist/v<version>/` contains a single installable file plus installation and license documents. The adjacent aVIary entry records the ZIP digest and size. Run the package command after any source or install guide changes.

## How the plugin works

- VISE calls [plugin.cpp](plugin.cpp) on the game thread. It checks the runner name and retail profile, uses the host's verified natives for loading and fade state, and sends the shared input queue through an SDL3 virtual controller. [The title adapter](src/title.rs) checks the control table under the game's lock. A script owning D-pad Up blocks wake.
- [The D3D12 adapter](gpu.cpp) observes portrait render target transitions and the viewfinder's presentation transition. Three readback buffers use GPU fences. A worker encodes the latest completed frame and drops redundant images. The game thread never waits for an encoder.
- The ASI reuses the standalone view, wake and camera modules, the shared positional touch implementation and the existing HTTP and WebSocket server. It checks title instruction prefixes before installing hooks. The build adjusts MinHook's decoder guard for the first instruction beyond a completed trampoline. All copied instructions must decode successfully.
- The Go relay links as a C archive. Startup and shutdown are paired with the server session. Shutdown closes hijacked connections too. The DLL remains mapped until process exit because of the Go runtime. Restart the game to change plugins.
- During loading the Android app waits on the video connection with a 3.5-second read timeout. For clients that explicitly request multipart MJPEG, the relay sends a blank line each second until the first JPEG. This keeps wake tied to a connected viewer. After the first frame the normal stream timeout still detects a stall.

## Verification

```bash
./scripts/check.sh
cargo +1.98.1 clippy --manifest-path vodka/asi/Cargo.toml --target x86_64-pc-windows-gnu --release --locked -- -D warnings
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/emulator.py
```

Use the [Android test prerequisites](../../android/README.md#tests). The emulator suite uses fixtures. To exercise the actual ASI, install the packaged ZIP in a disposable Vodka profile with a **copy** of a save. The test takes a photo, changes the pairing marker and operates the in-game phone. Use a save with Camera and Gallery in the standard positions and enough photos to scroll. Keep the game focused. Set `IFRUIT_ADDRESS=127.0.0.1`, `IFRUIT_NO_BROWSER=1` and optionally `LARP_PHONE_FPS=37` for both the runner and test. Use default ports. With Pillow, zbarimg and Node 22+ installed, start this after desktop setup starts listening, ideally during loading.

```bash
python3 vodka/asi/tests/live.py
```

The test checks QR redemption and replay rejection, APK bytes, readiness, authenticated status pushes, 512×1024 JPEGs, camera requests, Gallery image changes, multi-level stow, wake, reconnect and controller input. Check the desktop visually for the camera perspective and inspect the resulting photo. Physical gyro tracking needs a phone.

### Cold-start wake on a paired phone

Use the normal private network address and a copied save. Start with the game closed and the paired app stopped. Launch the game and open the app during loading. Keep the game focused. Leave the phone untouched until the live picture appears.

1. Check that the phone shows the waiting screen. Sample authenticated `/api/status` during loading. After `viewer` first turns true it should stay true, including across several 3.5-second timeout intervals. The preamble must leave `frames` at zero.
2. Confirm the app displays the same live screen as the character's phone. A spawn can already have the phone out. Record that separately from a hidden phone opening when `game_hooked` becomes true. For a hidden phone, verify the transition to `phone_visible` and an advancing frame count without tapping or issuing an unlock request from the test harness.
3. Stow the phone, exit the game and check that its listeners close. Repeat from a fresh game process with different app launch times. Also background the app during loading and check that `viewer` clears until the app returns.

## Manager checks and release

See [the release checklist](RELEASE.md) for the local validation steps and submission order.
