# iFruit Companion for Windows Runners (VISE & Standalone)

For installation and upgrading, see [INSTALL.md](INSTALL.md). This single dual-mode Windows x64 DLL supports stock Vodka, Bogdy (`victory-amd.exe`), and [experimental Suspect Native](INSTALL.md#suspect-native) either as a **VISE plugin** (`plugins/ifruit-companion.asi`) or **standalone without VISE** (`version.dll` proxy forwarding all 17 exports to `System32\version.dll`). See the [runner matrix](../../docs/compatibility.md) for test coverage. The Android client, relay and PengVIn mod share the version in [VERSION](../../VERSION).

## Build from a Linux checkout

Use Bash, curl, tar, sha256sum, Python 3.11+, a native C++20 compiler, MinGW-w64 with GCC/G++ and recent D3D12 headers, Go 1.23+ with cgo, and Rust with the Windows GNU target. The tested toolchain used GCC 16.2, Go 1.27.5 and Rust 1.98.1. Start in the project root.

```bash
rustup target add --toolchain 1.98.1 x86_64-pc-windows-gnu
RUSTUP_TOOLCHAIN=1.98.1 ./vodka/asi/package.sh
(cd "dist/v$(cat VERSION)" && sha256sum -c SHA256SUMS-vodka.txt)
```

The build fetches pinned MinHook, VISE SDK and SDL archives and verifies their checksums. It uses the repository's signed APK and shared web assets. It requires no Vodka source, game files, signing key or Android SDK. The ASI lands in `vodka/asi/target/`. The ZIP in `dist/v<version>/` contains a single plugin, an optional Python installer, installation and license documents. The adjacent aVIary entry records the ZIP digest and size. Run the package command after any source or install guide changes.

## How the plugin works

- VISE calls [plugin.cpp](plugin.cpp) on the game thread. It logs the host name, validates the VISE API and retail image, uses the host's verified natives for loading and fade state, and sends the shared input queue through an SDL3 virtual controller. [The title adapter](src/title.rs) checks the control table under the game's lock. A script owning D-pad Up blocks wake.
- [Phone events](phone_events.hpp) subscribe to `vise.phone.notify`, `ifruit:notice_v1`, `vise.phone.call_started` and `vise.phone.call_ended` as a group. Missing event support disables only these banners. The [shared parser](../../pengvin/ifruit-companion/src/notice.rs) accepts bounded UTF-8 JSON and keeps the current banner in memory. It uses a local sequence number. The ASI ignores `vise.phone.sms_received` because that topic also includes silent texts and duplicates visible ones.
- [The D3D12 adapter](gpu.cpp) observes portrait render target transitions and the viewfinder's presentation transition. Three readback buffers use GPU fences. A worker skips exact RGBA repeats unless the quality changes or a client requests a refresh. After 1.2 seconds of repeats the game phone samples at up to 20 FPS. Input or new pixels restore the requested rate. The viewfinder and VISE app draws keep their existing schedules.
- The [Android tile](android_tile.hpp) registers through the native VISE GameUI table. [FruitBridge’s LarpCity experiment](https://github.com/f-taj/FruitBridge/blob/4564e277fa6fdce81829040b83947ecef35fdd32/windows/scripts/fruitbridge.luau#L1314-L1345) demonstrated a separate render target on the handset. The script tick binds a private 512×1056 target. The [D3D12 renderer](phone_gpu.inl) verifies the setup artwork on that resource, tags it for the current opening and updates it before sampling. It keeps upload buffers mapped, prefers the last submitted slot when its fence permits reuse and selects the latest revision just before queue submission. See [timing measurements](../../docs/adaptive-video.md). The `picture_rgba` path handles initial draws and fallback. It needs no Luau helper. The [Rust adapter](src/android_tile.rs) disables capture before the first draw and waits out old readbacks after closing. Back, a call screen, a changed handset or loss of focus ends sharing. If another app has taken the target, the plugin leaves the new binding alone.
- The ASI reuses the standalone view, wake and camera modules, the shared positional touch implementation and the existing HTTP and WebSocket server. It checks title instruction prefixes before installing hooks. The build adjusts MinHook's decoder guard for the first instruction beyond a completed trampoline. All copied instructions must decode successfully.
- The Go relay links as a C archive. Startup and shutdown are paired with the server session. Shutdown closes hijacked connections too. The DLL remains mapped until process exit because of the Go runtime. Restart the game to change plugins.
- During loading the Android app waits on the video connection with a 3.5-second read timeout. For clients that explicitly request multipart MJPEG, the relay sends a blank line each second until the first JPEG. This keeps wake tied to a connected viewer. After the first frame the normal stream timeout still detects a stall.

## Contacts and calls

Tap a letter to jump to a contact, then tap a name to open its actions. When Android shows **Use game controls**, use the game keyboard or controller to end the call. The phone stops sending touch input during the call and discards any queued selection from Contacts. Supported PhoneComms mods can still offer their own Answer or Hang Up controls on standby.

## Verification

Run `python3 vodka/asi/tests/installer.py` for a temporary-folder upgrade, rollback, interruption and conflict check. For a separate loopback relay, set `IFRUIT_TEST_DESKTOP_PORT` and `IFRUIT_TEST_PHONE_PORT` for the live test. Confirm both listeners belong to the disposable test instance first.

The packaging script runs the host tests after fetching the pinned VISE headers and before creating the ZIP. They cover frame pacing, exit detection, [Apps and Palmshift](../../docs/phone-mods.md#apps-and-palmshift-on-stock-vodka), event subscriptions and the Android tile lifecycle. To repeat them with the downloaded SDK, run the first command below.

```bash
RUSTUP_TOOLCHAIN=1.98.1 ./vodka/asi/tests/run.sh
./scripts/check.sh
cargo +1.98.1 clippy --manifest-path vodka/asi/Cargo.toml --target x86_64-pc-windows-gnu --release --locked -- -D warnings
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/emulator.py
```

Use the [Android test prerequisites](../../android/README.md#tests). The emulator suite uses fixtures. To exercise the actual ASI, install the packaged ZIP in a disposable Vodka profile with a **copy** of a save. The test takes a photo, changes the pairing marker and operates the in-game phone. Use a save with Camera and Gallery in the standard positions and enough photos to scroll. Keep the game focused. Set `IFRUIT_ADDRESS=127.0.0.1`, `IFRUIT_NO_BROWSER=1` and optionally `LARP_PHONE_FPS=37` for both the runner and test. Use default ports. With Pillow, zbarimg and Node 22+ installed, start this after desktop setup starts listening, ideally during loading.

```bash
python3 vodka/asi/tests/live.py
```

The test checks QR redemption and replay rejection, APK bytes, readiness, authenticated status pushes, 512×1024 JPEGs, camera requests, Gallery image changes, multi-level stow, wake, reconnect and controller input. Check the desktop visually for the camera perspective and inspect the resulting photo. Physical gyro tracking needs a phone.

For a small gallery that cannot scroll, explicitly set `IFRUIT_TEST_SMALL_GALLERY=1`. The test still checks that a thumbnail appears and reports the skipped scroll. Start on foot. A vehicle or a reminder can change what a tap opens.

To exercise the in-game QR separately, keep the **loopback-only test profile** active. Open the Android tile and press Select again. Pipe a PNG screenshot of that private display into `python3 vodka/asi/tests/pair_tile.py` within one minute. Use the same `IFRUIT_TEST_PHONE_PORT` as above. The test consumes the code, validates the pinned certificate, checks replay rejection and reads authenticated tile status. Keep the image private and discard it immediately.

### Cold-start wake on a paired phone

Use the normal private network address and a copied save. Start with the game closed and the paired app stopped. Launch the game and open the app during loading. Keep the game focused. Leave the phone untouched until the live picture appears.

1. Check that the phone shows the waiting screen. Sample authenticated `/api/status` during loading. After `viewer` first turns true it should stay true, including across several 3.5-second timeout intervals. The preamble must leave `frames` at zero.
2. Confirm the app displays the same live screen as the character's phone. A spawn can already have the phone out. Record that separately from a hidden phone opening when `game_hooked` becomes true. For a hidden phone, verify the transition to `phone_visible` and an advancing frame count without tapping or issuing an unlock request from the test harness.
3. Stow the phone, exit the game and check that its listeners close. Repeat from a fresh game process with different app launch times. Also background the app during loading and check that `viewer` clears until the app returns.

## Manager checks and release

See [the release checklist](RELEASE.md) for the local validation steps and submission order.
