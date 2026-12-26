<div align="center">

<img src="docs/images/banner.png" alt="iFruit Companion for PengVIn and Vodka" width="100%" />

# iFruit Companion

**Use your Android phone as the in-game iFruit.** Read messages, scroll feeds and open mod menus from your handset. The Camera app switches to a live viewfinder.

[Install](#installation) · [Screenshots](#screenshots) · [Controls](#controls) · [Troubleshooting](#troubleshooting) · [Protocol](#protocol) · [Tests](#verification) · [Releases](https://github.com/iggut/gta6-ifruit-companion/releases)

</div>

## Downloads

PengVIn, stock Vodka, Android and the relay now share [one release version](VERSION). Choose the file for your platform from the [latest release](https://github.com/iggut/gta6-ifruit-companion/releases/latest).

| Platform | Download | Installation |
| --- | --- | --- |
| PengVIn | [Linux x86-64 mod](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) | Update in the launcher’s mod browser or extract into the mods folder and enable network access. |
| Stock Vodka | [VISE plugin](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) | Install with your mod manager or copy the ASI into VISE’s plugins directory. [Setup and migration](vodka/asi/INSTALL.md) |
| Android | [Signed APK](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/iFruitCompanion.apk) | Install over the existing app to retain your pairing. Both desktop packages include this APK. |

## Scan once to get started

For PengVIn phone apps and complete News, BuckMe and Snapmatic pages, enable the [optional renderer helper](#pengvin) once after installing the mod.

To keep the desktop in third person, connect before taking out the in-game phone. On PengVIn builds that switch to first person automatically, use the updated [renderer helper](pengvin/ifruit-companion/README.md#pengvin-renderer-patch) and leave **Keep 3rd-person camera on phone** enabled. If you already opened the phone, stow it and wake it from Android.

**Upgrading from v0.3.0** — If the old Python relay is running, it can block port 8768 and prevent the QR setup page from opening. Close the game and run `systemctl --user disable --now ifruit-companion.service` before starting the bundled relay. To keep a manual service instead, run `./relay/install-relay.sh --address <PC_IP>` with your PC’s private IPv4 address in place of `<PC_IP>` and set `IFRUIT_AUTO_RELAY=0` before launch.

1. Install and enable the PengVIn mod or the Vodka ASI. Start the game.
2. On the PC, use the setup page that opens on first launch. You can also open [http://127.0.0.1:18767](http://127.0.0.1:18767/) while the game is running. Confirm that the displayed address is on your trusted LAN or Tailscale network.
3. Scan the QR with your phone’s camera. If needed, tap **Download Android APK**. The signed app comes directly from your PC, even offline. Android may ask you to allow installs from your browser and confirm installation.
4. Return to the same browser tab, tap **Open & pair**, check the PC address and tap **Pair this phone**. If the app was already installed, go straight to this step. To skip the APK, tap **Use the web companion** instead.
5. Bring the game back into focus. On later launches open the paired app. The relay starts with the game and stops when it exits.

Each QR lasts five minutes and can be redeemed once. **New pairing code** revokes the previous code. Scanning and downloading do not consume it. Use a new QR for each phone or browser. HTTP is unencrypted, so keep the setup page private and use a network you trust. The app keeps the previous pairing until the new connection succeeds.

| Component | Requirements |
| --- | --- |
| Android | Android 10 or newer. [Bundled signed APK](pengvin/ifruit-companion/native/assets/iFruitCompanion.apk) |
| PengVIn | Linux x86-64, Screens and programs ABI 1.4+, ABI 1.6 for VISE pages, mod network permission |
| Vodka | **v0.9.0-rc.2**, retail Series X **1.0.2.1**, Windows x64 or Proton |
| Managed relay | Embedded in each desktop build. No Python, system service or separate installer needed for normal use |

The older standalone Vodka capture bridge builds on [lethaltoast’s FruitBowl](https://github.com/lethaltoast/FruitBowl). See [credits and licensing](#credits--license).

## Screenshots

<table>
<tr>
<td width="33%"><img src="docs/images/android-setup.png" alt="Android asking for confirmation of the desktop address from the QR code" /></td>
<td width="33%"><img src="docs/images/android-home.png" alt="iFruit home screen with soft extensions of the wallpaper at both edges" /></td>
<td width="33%"><img src="docs/images/android-controls.png" alt="Control sheet with game buttons, Stow and stream presets" /></td>
</tr>
<tr>
<td><b>Confirm pairing</b><br/>Check the desktop address before saving.</td>
<td><b>Tall display</b><br/>The full image keeps its original proportions.</td>
<td><b>Controls</b><br/>Open the lower handle for buttons and presets.</td>
</tr>
</table>

These are captures of the Android 0.4.0 app with the display fixes included in 0.4.1 on an Android 16 emulator. The test server uses dummy credentials and recorded in-game JPEGs. The loopback address shown in Setup belongs to the test.

<table>
<tr>
<td width="78%"><img src="docs/images/vodka-standalone.png" alt="Vodka running in third person with the character holding the phone" /></td>
<td width="22%"><img src="docs/images/vodka-stream.jpg" alt="Native phone home screen streamed from the same Vodka session" /></td>
</tr>
<tr>
<td><b>Vodka standalone</b><br/>Desktop view just after waking at a stationary spawn.</td>
<td><b>Relay output</b><br/>512×1024 JPEG</td>
</tr>
</table>

## How it works

The game renders its own phone UI. The companion streams that native 512×1024 texture as MJPEG and sends touch, button and camera input back to the game. The native relay and Android decoder each keep only the newest complete frame waiting to be sent or decoded. This lets a slow connection catch up without replaying queued video. The phone camera switches to the live viewfinder. The game still controls which apps, messages and mission actions are available.

```text
Android or browser ── HTTP + WebSocket ──► PC relay :8768
                                              ├─► PengVIn user socket
                                              └─► Vodka 127.0.0.1:8769
```

PengVIn starts the native helper through its network-enabled programs API. The title stays isolated and sends frames through a private Unix socket. The Vodka ASI runs the relay inside the game process. The legacy standalone build starts a Windows helper that connects to its loopback server. The game owns the helper’s input pipe and restarts it after failure. Run one game at a time. To share a pairing between ports, use matching credentials as described below.

### Third-party apps on PengVIn

Version 0.6.0 can show apps that paint through PengVIn’s phone API with the optional [renderer helper](pengvin/ifruit-companion/README.md#pengvin-renderer-patch). The companion observes the finished picture after mods paint. When PengVIn identifies the active app, directional controls, Select and Back go to that app. No app name or icon list is needed.

With the updated helper, tap an icon or the settings gear inside an upright PengVIn folder. Registered apps can also [accept taps on their own buttons](pengvin/ifruit-companion/sdk/REGISTERED.md). Each tap belongs to the displayed page. When a page changes, lift your finger and tap again.

On Android, open the controls sheet for the app's extra buttons, wheel and rotation controls. Apps that support turning can follow your handset while you use them. Turning a registered app from Android keeps the game’s home screen in its original orientation. The [available actions](pengvin/ifruit-companion/README.md#registered-app-controls) depend on the app and the installed renderer helper.

On supported VISE versions you can open **Apps**, tap **ViceGarage** or **The Contractor**, and use the menu right on the stream. Tap a row, swipe to scroll and use Android Back or a two-finger tap to go back. The mod still presents its own confirmations. No renderer patch is required for these menus.

Palmshift, VI-Stance, Trailer Hoes, TRAP and the FruitBridge launcher also support direct touch on the [tested versions](pengvin/ifruit-companion/README.md#third-party-phone-apps). In Sunshine, swipe to move the highlight and tap to select it. Check the highlighted option before tapping.

PandaMart and Pandakea show their pages with the renderer helper. For touch controls, the [optional local builder](pengvin/ifruit-companion/sdk/README.md#pandamart-and-pandakea) creates a separate PandaMart 7.0.1 build from the community catalog. Tap a listing to browse, and use Select to confirm purchases.

On the upright PengVIn home screen, swipe up to reveal the next row or down to go back. You can also use the arrows below the grid. Tap an icon to open it.

For PengVIn phone apps that provide directional controls, swipe to move the highlight and tap anywhere to select it. The controls sheet shows the actions available on the current screen. Wake works in the driver’s seat when the game gives the phone control of D-pad Up.

Other apps that attach a separate image to the handset can [opt in to touch](pengvin/ifruit-companion/VISE.md). The companion shows **View only** when it cannot identify a safe input path. Use the app’s in-game controls in that case. The covered home grid stays disabled until the app closes. See [supported versions and limits](pengvin/ifruit-companion/README.md#third-party-phone-apps).

## Installation

Choose one integration. Prebuilt packages already include the native helper, QR encoder, web client and signed APK. Source builds require Go 1.23+ in addition to Rust. The first build fetches the pinned Go dependency.

### PengVIn

In **Mods → Browse**, search for **iFruit Companion**. Check the listed version, install, enable and start the game. No custom source URL is required for a version in the community catalog. For manual installation, extract the matching Linux x86-64 tarball into the mods directory. Replace the packaged `mod.toml` too, since it declares `network = true` for the helper.

For the current source build, set `MODS` to the mods directory used by your launcher and close the game first.

```sh
MODS="/path/to/pengvin/mods"
mod=pengvin/ifruit-companion
cargo build --release --locked --manifest-path "$mod/Cargo.toml"
mkdir -p "$MODS/ifruit-companion"
cp "$mod/target/release/libpengvin_ifruit_companion.so" "$mod/mod.toml" \
   "$mod/README.md" "$mod/icon.svg" "$mod/renderer.py" \
   "$mod/pengvin-0.3.1-phone.patch" "$mod/pengvin-post-paint.patch" "$MODS/ifruit-companion/"
```

Enable the mod and start the game once. The mod creates `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` and listens on `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock`. The game can keep its network isolation.

**For third-party phone painting on compatible PengVIn 0.3.2 builds and complete BuckMe, News and Snapmatic pages**, enable the mod and run the bundled [renderer helper](pengvin/ifruit-companion/README.md#pengvin-renderer-patch) once. This requires the Linux launcher layout, Python 3.11+, systemd user services and PengVIn’s build tools. The v0.4.1 package includes `renderer.py`.

```sh
python3 "${XDG_DATA_HOME:-$HOME/.local/share}/PengVIn/mods/ifruit-companion/renderer.py" install
```

The helper watches for launcher updates and builds a separate patched copy when the source is compatible. Restart the launcher after the build finishes. A running game keeps using the executable it started with.

**Before removing the mod**, if you installed the renderer helper, run `python3 renderer.py uninstall` from the installed mod folder while the script is still there.

Keep pairing credentials private. On PengVIn with access to `/dev/uinput`, anyone with those credentials can control the virtual mouse while the game window has focus and the phone camera is active.

### Stock Vodka

Follow the [single ASI installation guide](vodka/asi/INSTALL.md). The VISE plugin needs the VISE host, its native map for retail 1.0.2.1 and the runner's SDL3 gamepad backend. Use only one companion at a time.

### Vodka standalone (legacy source kit)

Use a dedicated Vodka checkout at `1066fa2b1815` with Rust and `cargo-xwin`. The build script modifies that checkout and prints the path of the built executable.

```sh
./vodka/build.sh /path/to/vodka
```

1. Close the game. Copy the output into the launcher’s `app` directory as `vodka-ifruit.exe`, alongside the original `vodka.exe`.
2. Back up the launcher batch file and use [run-vicelauncher.cmd](vodka/launch/run-vicelauncher.cmd). Set `VODKA_IFRUIT=0` to launch the stock executable.
3. Move legacy `ifruit-companion.asi` and `ifruit-thirdperson.asi` out of the active plugins directory. The standalone executable includes capture, touch, third-person support and the server.
4. Launch once to create `%LOCALAPPDATA%\larp\ifruit_companion.json`. Under Proton, look in the active prefix’s `drive_c/users/steamuser/AppData/Local/larp/` directory.

The [Vodka guide](vodka/README.md) covers launcher options, frame rate and building a standalone source kit. The kit contains source and build scripts. Supply your own compatible game and runtime.

### Network and relay lifecycle

The helper selects a private IPv4 address, preferring a recognized running relay or the default LAN route. Choose another private interface in the desktop dropdown when multiple adapters are available. Changing it restarts the helper and invalidates pending codes. To pin an interface at launch, set `IFRUIT_ADDRESS` to a private LAN or Tailscale IPv4 address. The helper refuses wildcard and public addresses. Restrict firewall access to trusted devices.

The desktop page on port **18767** is loopback-only. It generates a random 128-bit code and places it in the phone URL fragment. Only the code is passed to the app, along with the address. The relay exchanges it for the token and PIN in a single POST response. Treat the QR like a password until it expires. Open the desktop URL at any time while the game is running to pair another device. Set `IFRUIT_NO_BROWSER=1` to suppress automatic browser launch.

If a matching standalone relay already serves port **8768**, the game leaves it running. Setup uses another available private port and Android saves the regular relay port. If your firewall blocks the additional port, use manual pairing or stop your standalone service before starting the game. A different service on the requested port is never replaced.

### Optional manual relay

Set `IFRUIT_AUTO_RELAY=0` before launch when managing the relay yourself. The following commands are for the optional Python compatibility service. Its terminal QR links contain reusable credentials and differ from the managed one-time QR.

Replace the example IP with the desktop’s Tailscale or trusted LAN address. Keep this address reachable from the phone.

```sh
PC_IP=192.168.1.20
./relay/install-relay.sh --address "$PC_IP"
systemctl --user status ifruit-companion
```

The installer updates the Linux user service. Updating the game mod alone leaves the installed relay unchanged. For a foreground session, including on Windows, use Python instead of the service.

```sh
python3 relay/ifruit-relay.py --address 192.168.1.20 --port 8768 --vodka-port 8769
```

If you change `LARP_PHONE_PORT`, set `--vodka-port` to match. To share a pairing, close both games, back up the config files, then copy only the `token` and `pin` values from one to the other. Keep both private. See [relay setup](relay/README.md) for socket overrides and QR pairing.

### Android

Install the signed APK above, or build from source with JDK 17, Android SDK platform 35 and build-tools 35.0.0. Set `ANDROID_HOME` if the SDK lives outside `~/Android/sdk`. For updates, sign with the same keystore as the installed APK.

```sh
./android/build.sh
adb install -r android/iFruitCompanion.apk
```

For manual pairing, open **Setup**, enter the relay URL (for example `http://192.168.1.20:8768`), the token and the four-digit PIN. Check the host and tap **Save and connect**. Pairing links and ADB extras prefill this form. A failed connection preserves the last working pairing.

The app sends credentials in headers by default. **Legacy FruitBowl only** enables query authentication for older servers and disables WebSocket. HTTP traffic is unencrypted. Keep the relay on a trusted private network and keep secrets out of screenshots and logs. See the [Android guide](android/README.md).

### Browser

Choose **Use the web companion** on the scanned page or enter your credentials at the relay URL. The web companion stores credentials in this browser. Browser image and WebSocket requests can include credentials in URLs. Use a private device and keep logs private.

## Wake during cutscenes

Leave Android open on **Waiting for the game…**. PengVIn waits for the loading screen and fade to finish, the previous phone task to end and the character to have permission to use the phone. If your save starts in a scripted idle pose, resume normal play to leave the pose. The app wakes automatically when the game allows it. You can keep the same pairing.

In Vodka, the game can draw the world and show a character while a script still owns D-pad Up. The companion checks the active phone binding every input update. It waits as long as the script owns Up and can wake at a stationary spawn as soon as the game returns the button to the phone. No movement or fixed countdown is required.

See [how Vodka checks phone input](vodka/README.md#waking-during-a-cutscene) for the exact conditions. If a cutscene ends and the phone stays hidden, check game focus, overlays and whether the current mission allows phone use.

## Controls

| Action | On the phone |
| --- | --- |
| Wake | Open the companion or tap standby. Keep the desktop game focused. |
| Touch | Tap or drag inside the picture. Starting a gesture in a margin sends no game input. |
| Controller navigation | When direct touch is unavailable, swipe to move and hold for **X**. Setup can invert vertical swipes. |
| PengVIn phone apps | Swipe to navigate, tap to select and use Back when the app has scoped controls. In **View only**, use the mod’s in-game controls. |
| Back | Tap with two fingers, use Android Back or press **Back** in the control sheet. |
| Buttons and presets | Open the lower handle for **Select**, **X**, **Y**, **LB**, **RB**, stream presets and **Setup**. |
| Camera | Drag or use gyro to aim, pinch to zoom, then use **Photo**, **Selfie**, **Light** or **Exit**. |
| Stow | Tap **Stow** to back out of the current app and put the phone away. Closing the phone in the game leaves it closed. |

On tall displays the app samples the top and bottom of each page independently and softens the colours toward the edges. On unfolded displays the extra space is at the sides. A stalled stream cancels an active gesture and suspends camera controls until fresh frames arrive. The capture cap can be 60 FPS even when the game redraws the phone less often.

<table>
<tr>
<td width="34%"><img src="docs/images/android-waiting.png" alt="Standby showing Waiting for the game" /></td>
<td width="66%"><img src="docs/images/android-wide.png" alt="The app on a wide emulator display with dark side margins" /></td>
</tr>
<tr>
<td><b>Waiting for the game</b><br/>Leave the app open during loading.</td>
<td><b>Wide display</b><br/>The image stays centered and touch coordinates follow the visible rectangle.</td>
</tr>
</table>

## Troubleshooting

| Symptom | Check |
| --- | --- |
| No QR appears | After successful pairing, the browser stays closed on later launches with the same address and credentials. To pair again, open [desktop setup](http://127.0.0.1:18767/) on the PC while the game runs and request a new code. If the page is unavailable, check network permission and port 18767. |
| Reconnecting during loading | Leave the app open and bring the game into focus. Android waits for both the game and the video connection before requesting a wake. If upgrading from the original v0.4.0 release, install the [updated APK](pengvin/ifruit-companion/native/assets/iFruitCompanion.apk) over the existing app to keep your pairing. |
| Code expired or used | Press **New pairing code**, rescan, and select either the app or browser. Each code pairs one client. |
| Android opened the app without pairing | Return to the original browser tab after installation and tap **Open & pair**. |
| The browser opens but status is offline | Start one supported game, enable its integration and confirm its socket or loopback port. |
| The phone cannot reach the relay | Check the desktop’s private address, port 8768 and firewall. A phone’s own loopback address only works with explicit forwarding. |
| HTTP 401 | Check both credentials against the running port. Keep leading zeroes in the PIN. |
| HTTP 503 with `loading` | Wait for the game to accept phone input. A rejected wake queues no button press. |
| HTTP 503 with `unfocused` | Return focus to the game and close the desktop overlay. |
| The picture stops | Check the game and network before reconnecting. An accepted wake alone does not confirm video. |
| Empty BuckMe, News or Snapmatic pages on PengVIn | Check the [renderer helper log](pengvin/ifruit-companion/README.md#pengvin-renderer-patch) and restart the launcher after activation. If a patch fails, the launcher keeps its stock version. |
| Camera unavailable on PengVIn | Check write access to `/dev/uinput` for aim, shutter and zoom. |
| Duplicate controls after upgrading Vodka | Disable older phone plugins and scripts. For the VISE plugin, launch stock `vodka.exe`. |

Some mission-specific WhatUp reply combinations still need testing. For a bug report, include the port, title and app versions, the phone screen or game state, and steps to reproduce. Remove addresses, pairing links, tokens and PINs.

## Protocol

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
| `POST /api/input?btn=APP_FIRST&route_id=42` | Request an [app-specific action](pengvin/ifruit-companion/README.md#registered-app-controls). Use the route of the displayed frame and check `app_controls` first. |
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

Before packaging, review the [open release checklist](docs/release-checklist.md) for outstanding PengVIn feedback.

Use the [unified release workflow](docs/releasing.md) to sign, build, test and publish all platforms together. For local builds with the pinned APK, run `./scripts/package.sh`. See the [Vodka build guide](vodka/asi/README.md) for the Windows toolchain.

The optional Vodka check stages the patch and cross-compiles with `cargo-xwin`. The default emulator run rebuilds the APK and installs it on a temporary Android 16 device. With `IFRUIT_TEST_BUNDLED_APK=1`, it installs the signed APK downloaded from the QR setup page instead. Both runs check the downloaded bytes and use Android’s browser intent to open the pairing link. Set `KEYSTORE` for an existing signing key. The [Android test guide](android/README.md#tests) lists the required SDK packages. Captures use the test pairing.

For live testing, use a disposable save copy. Connect during loading, watch readiness, request wake at its first eligible transition and decode the stream. Stow, reopen and repeat through pause and resume. Verify that losing focus, disconnecting or stowing does not inject an extra Up.

## Source guide

| Directory | Contents |
| --- | --- |
| [android](android/) | Java app, layouts, build script, JVM and emulator tests |
| [pengvin/ifruit-companion](pengvin/ifruit-companion/) | Native mod, shared server, WebSocket handling, touch and input queue |
| [vodka](vodka/) | Standalone adapter, capture bridge, patch, build scripts and launcher examples |
| [Native relay](pengvin/ifruit-companion/native/) | Go helper, desktop QR, mobile setup and bundled APK |
| [relay](relay/) | Optional Python relay, web client, installer and tests |
| [scripts](scripts/) | Unified checks and relay copy synchronization |

## Credits & License

- QR encoding uses [go-qrcode](https://github.com/skip2/go-qrcode) by Tom Harwood under the [MIT license](pengvin/ifruit-companion/native/LICENSE.go-qrcode).

- The Vodka phone-capture bridge in [`vodka/standalone/phone_companion.rs`](vodka/standalone/phone_companion.rs) is adapted from [FruitBowl’s original capture bridge](https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs) by [lethaltoast](https://github.com/lethaltoast). Earlier Vodka releases also used FruitBowl’s iFruit Companion ASI with VISE. FruitBowl credits [hadobedo’s FruitBasket](https://github.com/hadobedo/FruitBasket) as the original PS5 project it ported.
- This repository’s original code is licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)). FruitBowl’s source repository does not publish a license for its capture bridge.
- Positional phone touch (`pengvin/ifruit-companion/src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- The native helper uses [go-qrcode](https://github.com/skip2/go-qrcode) by Tom Harwood ([MIT license](pengvin/ifruit-companion/native/LICENSE.go-qrcode)).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (GPL-3.0-or-later).
- The legacy third-person ASI source is in `vodka/ifruit-thirdperson/`.
