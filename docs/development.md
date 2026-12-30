# Developer guide

[Back to iFruit Companion](../README.md) · [Protocol](#protocol) · [Tests](#verification) · [Source](#source-guide) · [Credits](#credits-and-license)

## How it works

The game renders its own phone UI. The companion streams that native 512×1024 texture as MJPEG and sends touch, button and camera input back to the game. The native relay and Android decoder each keep only the newest complete frame waiting to be sent or decoded. This lets a slow connection catch up without replaying queued video. The phone camera switches to the live viewfinder. The game still controls which apps, messages and mission actions are available.

```text
Android or browser ── HTTP + WebSocket ──► PC relay :8768
                                               ├─ PengVIn user socket
                                               ├─ Vodka ASI in the game process
                                               └─ Legacy Vodka bridge on 127.0.0.1:8769
```

PengVIn starts the native helper through its network-enabled programs API. The title stays isolated and sends frames through a private Unix socket. The Vodka ASI runs the relay inside the game process. The legacy standalone build starts a Windows helper that connects to its loopback server. The game owns the helper’s input pipe and restarts it after failure. Run one game at a time. To share a pairing between ports, use matching credentials as described in the [setup guide](guide.md#pairing).

## Protocol

For a phone mod, start with the [registered app interface](../pengvin/ifruit-companion/sdk/REGISTERED.md), [VISE menu integration](../pengvin/ifruit-companion/VISE.md) or [private layer provider](../pengvin/ifruit-companion/sdk/README.md). These let the active app handle input using its own rules.

For a new client, read the [input and frame matching rules](../pengvin/ifruit-companion/README.md#third-party-phone-apps). When the host advertises `scoped_input`, keep the displayed `route_id` from press through release. With `frame_routes`, wait for a JPEG tagged with that same ID. Cancel any gesture that spans a page change. In `view_only`, send no input. In `back_only`, send only a single scoped Back.

On an interactive VISE menu, HTTP and WebSocket status can include `swipe_pages`. Only a literal `true` for the displayed route indicates [page swipes](../pengvin/ifruit-companion/VISE.md#swiping-between-pages). Use it to label existing LB and RB controls as **Previous** and **Next**. It grants no additional commands. With `tap_select`, show the swipe hint and keep the highlight controls. Drop page labels whenever the flag is absent or the frame and status disagree.

The loopback setup listener accepts same-origin POST requests with `X-iFruit-Setup: 1`. The initial `/install-qr` encodes only the public `/setup` URL. It leaves both tickets untouched. Explicit `/qr` and `/secure-qr` requests issue browser and Android codes respectively. Read `/state` for browser pairing or `/state?android=1` for the secure listener. The latter returns HTTP 503 if Android is unavailable.

Use the desktop relay as the base URL. Authenticate with `Authorization: Bearer <token>:<pin>` or the `X-iFruit-Token` and `X-iFruit-Pin` pair. Legacy query parameters `t` and `pin` can appear in logs.

| Request | Purpose |
| --- | --- |
| `GET /setup` and `GET /iFruitCompanion.apk` | Mobile setup and signed APK. The native relay checks the embedded APK against its pinned SHA-256. |
| `POST /pair` | Redeem a code with `Authorization: Pair <code>`. The reply provides token, PIN and connection port. |
| `GET /api/status` | Read `game_hooked`, `phone_visible`, `stowing`, `frames`, `camera`, `touch`, `ws`, stream settings and capabilities. |
| `GET /stream` | Receive multipart MJPEG. Keep a viewer connected while using the phone. |
| `GET /api/ws` | Upgrade to WebSocket for pushed status, command errors, input, configuration and ping/pong. |
| `POST /api/unlock` | Request a conditional wake when ready and hidden. |
| `POST /api/lock` | Request stow. Watch visibility and the stow flag to confirm completion. |
| `POST /api/input?btn=A&ms=55` | Send A, B, X, Y, LB, RB, UP, DOWN, LEFT or RIGHT. Holds are clamped to 30–180 ms. |
| `POST /api/input?btn=APP_FIRST&route_id=42` | Request an [app-specific action](../pengvin/ifruit-companion/README.md#registered-app-controls). Use the route of the displayed frame and check `app_controls` first. |
| `POST /api/input/seq?keys=RIGHT,A&replace=1` | Queue up to 16 buttons. Use `replace=1` to replace queued input. |
| `POST /api/touch?x=0.5&y=0.5&down=1` | Use normalized image coordinates. Release with `down=0` or cancel with `down=0&cancel=1`. |
| `POST /api/look?dx=1&dy=0` | Send relative camera movement. |
| `POST /api/camera?action=take` | Use `take`, `selfie`, `light`, `zoom_in`, `zoom_out` or `exit`. |
| `POST /api/config?fps=30&quality=80` | Set capture FPS (10–60) and JPEG quality (35–90). |
| `POST /api/resync` | Request a fresh copy of the latest frame. |

An explicit `503 loading` means the command was rejected. Wait for a ready status before requesting wake again. If a connection drops after sending a command, read status before taking another action. Replaying an uncertain POST can inject a second input.

## Verification

Run these from the repository root. The default checks include relay copy consistency, Rust formatting, strict Clippy, shared and Vodka regression tests, relay and browser tests, PengVIn helpers and Android JVM tests.

```sh
./scripts/check.sh
./scripts/check.sh --vodka /path/to/disposable-vodka-checkout
./scripts/check.sh --emulator
IFRUIT_TEST_BUNDLED_APK=1 IFRUIT_SCREENSHOTS=/tmp/ifruit-screens ./scripts/check.sh --emulator
```

The native checks use Go with the race detector. Emulator tests require `zbarimg` to decode a real QR. They run through a loopback instance of the native relay and verify that displaying the link alone does not redeem it.

Before packaging, review the [open release checklist](release-checklist.md) for outstanding PengVIn feedback.

After packaging on Linux x86-64, run `python3 scripts/test-native.py --packaged` with `zbarimg` and JDK 17 installed. This exercises the release relay on loopback, checks its APK against the release file, decodes all three QR images and verifies the download URL, pairing countdowns, the Android certificate fingerprint, code replacement and single-use pairing. It runs the [Android delivery test](../android/tests/transport/DeliveryTest.java) against the packaged relay with separate delays in the game fixture and the phone polling loop.

Run `python3 scripts/test-setup.py` with Chromium, ChromeDriver and `zbarimg` to exercise the [packaged setup pages](setup-41.md) with a temporary browser profile. It checks keyboard access, copying and replacement of an Android code while the private link is visible. The signed [sharing fixture](../android/tests/share_emulator.py) compares the desktop link with the QR and enters it in Android Setup.

Add `--expiry` to the Chromium check to leave a browser ticket pending while the secure QR expires. After 61 seconds the test checks that the page hides the QR and clears the link, the pinned Android endpoint refuses it and the original browser ticket still works after the Android QR is replaced.

Use the [unified release workflow](releasing.md) to sign, build, test and publish all platforms together. For local builds with the pinned APK, run `./scripts/package.sh`. See the [Vodka build guide](../vodka/asi/README.md) for the Windows toolchain.

The optional Vodka check stages the patch and cross-compiles with `cargo-xwin`. The default emulator run rebuilds the APK and installs it on a temporary Android 16 device. With `IFRUIT_TEST_BUNDLED_APK=1`, it installs the signed APK downloaded from the QR setup page instead. Both runs check the downloaded bytes and use Android’s browser intent to open the pairing link. Set `KEYSTORE` for an existing signing key. The [Android test guide](../android/README.md#tests) lists the required SDK packages. Captures use the test pairing.

For live testing, use a disposable save copy. Connect during loading, watch readiness, request wake at its first eligible transition and decode the stream. Stow, reopen and repeat through pause and resume. Verify that losing focus, disconnecting or stowing does not inject an extra Up.

### Replay PengVIn phone mods

The default tests can run without third-party mods. Use this option for release qualification with trusted local inputs. Paths may be absolute or relative to the directory where you start the check.

```sh
IFRUIT_VISE_TEST_MODS=/path/to/test-mods \
IFRUIT_VICENET_CATALOG=/path/to/pengvin-community-mods \
IFRUIT_LUAU=/path/to/luau \
./scripts/check.sh --mod-replays
```

Use a copy of the [supported VISE scripts](../pengvin/ifruit-companion/VISE.md#compatibility-checks) in their original `<mod>/scripts` directories. Include VISE, ViceGarage, its Boats and Pics add-ons, Help Me, The Contractor, Palmshift, Flatbed Bros, Grand Land Lord, FruitBridge, VI-Stance, Real Garages VI, VISE Trailer and ViceHustling. The catalog must contain the [three pinned ViceNet revisions](../pengvin/ifruit-companion/sdk/README.md) for 2.2.3, 2.2.40 and 2.3.2. A shallow checkout may lack one revision. The tests read local Git objects without updating the checkout. Use a Luau interpreter that executes scripts.

The mod checks also run the [VISE phone protocol replay](../pengvin/ifruit-companion/tests/test-vise-protocol.sh). To check the SDK and Palmshift message timer without installing the game or any mods, run the replay alone from the repository root. It uses a simulated clock and a test contact. Verify the preview, keyboard focus and sound separately on a handset.

```sh
LUAU=/path/to/luau bash pengvin/ifruit-companion/tests/test-vise-protocol.sh
```

The normal Rust and Python suites exercise the two stock ViceNet notice writers and all three patched versions when the inputs are set. The additional VISE stage runs four tests listed as ignored in the normal Rust pass. Look for all four to pass in that stage. The December 29 build 67 check passed on copies of 243 script files with their contents unchanged. These replays cover input, script adaptation and fallback. They do not start a game or contact ViceNet.

### Side-by-side Android checks

To check the [private link workflow](desktop-pairing.md#fold7-over-router-wi-fi) without replacing an existing Android installation, build a separate local test APK. Use a new filename outside the release folder.

```sh
python3 scripts/handset_preview.py /path/to/new-preview.apk
```

The [builder](../scripts/handset_preview.py) uses the Android SDK and JDK selected for the normal Android build. It works in a temporary directory, ignores `KEYSTORE`, generates a disposable key and never installs anything. It verifies the pinned app's release signer and version. Before writing the output it compares the compiled manifests, allowing the separate package ID and expanded component names, and compares every app entry outside the manifest and signing metadata. If those checks fail, confirm that the pinned APK matches the source and build tools.

Use only a test device where `com.gta6.ifruit.preview` is absent. Remove only the preview created for that test. The preview uses its own preferences and signing identity. Verify in-place upgrades separately on a disposable emulator with the [actual signed APK](camera-signed.md).

## Source guide

| Directory | Contents |
| --- | --- |
| [android](../android/) | Java app, layouts, build script, JVM and emulator tests |
| [pengvin/ifruit-companion](../pengvin/ifruit-companion/) | Native mod, shared server, WebSocket handling, touch and input queue |
| [vodka](../vodka/) | VISE plugin, standalone adapter, capture bridge, build scripts and launcher examples |
| [Native relay](../pengvin/ifruit-companion/native/) | Go helper, desktop QR, mobile setup and bundled APK |
| [relay](../relay/) | Optional Python relay, web client, installer and tests |
| [scripts](../scripts/) | Unified checks and relay copy synchronization |

## Credits and license

- The Vodka phone-capture bridge in [`vodka/standalone/phone_companion.rs`](../vodka/standalone/phone_companion.rs) is adapted from [FruitBowl’s original capture bridge](https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs) by [lethaltoast](https://github.com/lethaltoast). Earlier Vodka releases also used FruitBowl’s iFruit Companion ASI with VISE. FruitBowl credits [hadobedo’s FruitBasket](https://github.com/hadobedo/FruitBasket) as the original PS5 project it ported.
- This repository’s original code is licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](../LICENSE)). FruitBowl’s source repository does not publish a license for its capture bridge.
- Positional phone touch (`pengvin/ifruit-companion/src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- The native helper uses [go-qrcode](https://github.com/skip2/go-qrcode) by Tom Harwood ([MIT license](../pengvin/ifruit-companion/native/LICENSE.go-qrcode)).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (GPL-3.0-or-later).
- The legacy third-person ASI source is in `vodka/ifruit-thirdperson/`.
