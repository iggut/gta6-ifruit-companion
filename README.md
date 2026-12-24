<div align="center">

<img src="docs/images/banner.png" alt="iFruit Companion for PengVIn and Vodka" width="100%" />

# iFruit Companion

**Use your Android phone as the in-game iFruit.** Read messages, scroll feeds and take photos while the desktop camera stays in third person.

[Install](#installation) · [Screenshots](#screenshots) · [Controls](#controls) · [Troubleshooting](#troubleshooting) · [Protocol](#protocol) · [Tests](#verification) · [Releases](https://github.com/iggut/gta6-ifruit-companion/releases)

</div>

## Current build

Download [v0.3.1](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.3.1) and choose one desktop integration. Both desktop packages include the same relay.

| Component | Supported version | Download |
| --- | --- | --- |
| Android | App **0.3.1** (code 6), Android 10 or later | [Signed APK](https://github.com/iggut/gta6-ifruit-companion/releases/download/v0.3.1/iFruitCompanion.apk) |
| PengVIn | Mod **0.3.1**, Linux x86-64, Screens ABI 1.4+ | [Prebuilt mod](https://github.com/iggut/gta6-ifruit-companion/releases/download/v0.3.1/ifruit-companion-pengvin-linux-x86_64.tar.gz) |
| Vodka | **v0.9.0-rc.2**, retail Series X **1.0.2.1** | [Standalone source kit](https://github.com/iggut/gta6-ifruit-companion/releases/download/v0.3.1/ifruit-companion-vodka-standalone.zip) |
| Host relay | Python 3 on the desktop | [Relay and Linux installer](https://github.com/iggut/gta6-ifruit-companion/releases/download/v0.3.1/ifruit-companion-relay.zip) |

Verify your downloads with [SHA256SUMS.txt](https://github.com/iggut/gta6-ifruit-companion/releases/download/v0.3.1/SHA256SUMS.txt). The [mod catalog](catalog.json) pins the PengVIn archive by size and SHA-256. See the [review and verification notes](docs/companion-review.md).

The Vodka capture bridge builds on [lethaltoast’s FruitBowl](https://github.com/lethaltoast/FruitBowl). See [credits and licensing](#credits--license).

## Screenshots

<table>
<tr>
<td width="33%"><img src="docs/images/android-setup.png" alt="Android setup with a local test address and masked credentials" /></td>
<td width="33%"><img src="docs/images/android-home.png" alt="The iFruit home screen centered between cyan and coral ribbons" /></td>
<td width="33%"><img src="docs/images/android-controls.png" alt="Control sheet with game buttons, Stow and stream presets" /></td>
</tr>
<tr>
<td><b>Confirm pairing</b><br/>Check the desktop address before saving.</td>
<td><b>Tall display</b><br/>The full image keeps its original proportions.</td>
<td><b>Controls</b><br/>Open the lower handle for buttons and presets.</td>
</tr>
</table>

These are captures of the signed Android 0.3.1 app on an Android 16 emulator. The test server uses dummy credentials and recorded in-game JPEGs. The loopback address shown in Setup belongs to the test.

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

The game renders its own phone UI. The companion streams that native 512×1024 texture as MJPEG and sends touch, button and camera input back to the game. The phone camera switches to the live viewfinder. The game still controls which apps, messages and mission actions are available.

```text
Android or browser ── HTTP + WebSocket ──► PC relay :8768
                                              ├─► PengVIn user socket
                                              └─► Vodka 127.0.0.1:8769
```

The relay tries PengVIn’s private Unix socket first and falls back to Vodka. Run one game at a time. You can keep one pairing across both ports.

## Installation

Choose **one desktop integration**, start the relay, then pair a client. Run shell commands from the repository root or the extracted package directory. If you already run the relay, rerun its installer to update it.

### PengVIn

For the published build, add [this repository](https://github.com/iggut/gta6-ifruit-companion) under **PengVIn Launcher → Mods → Browse → Sources**, install **iFruit Companion**, and enable it. Alternatively, extract the release archive `ifruit-companion-pengvin-linux-x86_64.tar.gz` into your mods directory.

For the current source build, set `MODS` to the mods directory used by your launcher and close the game first.

```sh
MODS="/path/to/pengvin/mods"
mod=pengvin/ifruit-companion
cargo build --release --locked --manifest-path "$mod/Cargo.toml"
mkdir -p "$MODS/ifruit-companion"
cp "$mod/target/release/libpengvin_ifruit_companion.so" "$mod/mod.toml" \
   "$mod/README.md" "$mod/icon.svg" "$MODS/ifruit-companion/"
```

Enable the mod and start the game once. The mod creates `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` and listens on `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock`. The game can keep its network isolation.

**PengVIn 0.3.1** needs the [renderer patch](pengvin/ifruit-companion/README.md#pengvin-031-renderer-patch) for BuckMe, News articles and Snapmatic comments. Stock builds can capture the background before those pages finish drawing. See the [mod guide](pengvin/ifruit-companion/README.md) for live settings, Gallery and camera permissions.

### Vodka standalone

Use a dedicated Vodka checkout at `1066fa2b1815` with Rust and `cargo-xwin`. The build script modifies that checkout and prints the path of the built executable.

```sh
./vodka/build.sh /path/to/vodka
```

1. Close the game. Copy the output into the launcher’s `app` directory as `vodka-ifruit.exe`, alongside the original `vodka.exe`.
2. Back up the launcher batch file and use [run-vicelauncher.cmd](vodka/launch/run-vicelauncher.cmd). Set `VODKA_IFRUIT=0` to launch the stock executable.
3. Move legacy `ifruit-companion.asi` and `ifruit-thirdperson.asi` out of the active plugins directory. The standalone executable includes capture, touch, third-person support and the server.
4. Launch once to create `%LOCALAPPDATA%\larp\ifruit_companion.json`. Under Proton, look in the active prefix’s `drive_c/users/steamuser/AppData/Local/larp/` directory.

The [Vodka guide](vodka/README.md) covers launcher options, frame rate and building a standalone source kit. The kit contains source and build scripts. Supply your own compatible game and runtime.

### Host relay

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

Open **Setup**, enter the relay URL (for example `http://192.168.1.20:8768`), the token and the four-digit PIN. Check the host and tap **Save and connect**. Pairing links and ADB extras prefill this form. A failed connection preserves the last working pairing.

The app sends credentials in headers by default. **Legacy FruitBowl only** enables query authentication for older servers and disables WebSocket. HTTP traffic is unencrypted. Keep the relay on a trusted private network and keep secrets out of screenshots and logs. See the [Android guide](android/README.md).

### Browser

Open the relay URL in a mobile browser and enter the same pairing details. The relay serves the web interface even before a game starts. The optional `--show-qr` flag prints pairing links in the terminal. Treat QR codes as credentials. Browser image and WebSocket requests can include credentials in URLs.

## Wake during cutscenes

Leave Android open on **Waiting for the game…**. In standalone Vodka, the game can draw the world and show a character while a script still owns D-pad Up. The companion checks the active phone binding every input update. It waits as long as the script owns Up and can wake at a stationary spawn as soon as the game returns the button to the phone. No movement or fixed countdown is required.

See [how Vodka checks phone input](vodka/README.md#waking-during-a-cutscene) for the exact conditions. If a cutscene ends and the phone stays hidden, check game focus, overlays and whether the current mission allows phone use.

## Controls

| Action | On the phone |
| --- | --- |
| Wake | Open the companion or tap standby. Keep the desktop game focused. |
| Touch | Tap or drag inside the picture. Starting a gesture in a margin sends no game input. |
| Controller navigation | When direct touch is unavailable, swipe to move and hold for **X**. Setup can invert vertical swipes. |
| Back | Tap with two fingers, use Android Back or press **Back** in the control sheet. |
| Buttons and presets | Open the lower handle for **Select**, **X**, **Y**, **LB**, **RB**, stream presets and **Setup**. |
| Camera | Drag or use gyro to aim, pinch to zoom, then use **Photo**, **Selfie**, **Light** or **Exit**. |
| Stow | Tap **Stow** to back out of the current app and put the phone away. Closing the phone in the game leaves it closed. |

On tall displays the ribbons fill the unused rows. On unfolded displays the extra space is at the sides. A stalled stream cancels an active gesture and suspends camera controls until fresh frames arrive. The capture cap can be 60 FPS even when the game redraws the phone less often.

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
| The browser opens but status is offline | Start one supported game, enable its integration and confirm its socket or loopback port. |
| The phone cannot reach the relay | Check the desktop’s private address, port 8768 and firewall. A phone’s own loopback address only works with explicit forwarding. |
| HTTP 401 | Check both credentials against the running port. Keep leading zeroes in the PIN. |
| HTTP 503 with `loading` | Wait for the game to accept phone input. A rejected wake queues no button press. |
| HTTP 503 with `unfocused` | Return focus to the game and close the desktop overlay. |
| The picture stops | Check the game and network before reconnecting. An accepted wake alone does not confirm video. |
| Blank article or comments on PengVIn | Check the renderer patch for the exact runtime version. |
| Camera unavailable on PengVIn | Check write access to `/dev/uinput` for aim, shutter and zoom. |
| Duplicate controls after upgrading Vodka | Check for legacy phone ASIs and make sure the launcher runs the standalone executable. |

Some mission-specific WhatUp reply combinations still need testing. For a bug report, include the port, title and app versions, the phone screen or game state, and steps to reproduce. Remove addresses, pairing links, tokens and PINs.

## Protocol

Use the desktop relay as the base URL. Authenticate with `Authorization: Bearer <token>:<pin>` or the `X-iFruit-Token` and `X-iFruit-Pin` pair. Legacy query parameters `t` and `pin` can appear in logs.

| Request | Purpose |
| --- | --- |
| `GET /api/status` | Read `game_hooked`, `phone_visible`, `stowing`, `frames`, `camera`, `touch`, `ws`, stream settings and capabilities. |
| `GET /stream` | Receive multipart MJPEG. Keep a viewer connected while using the phone. |
| `GET /api/ws` | Upgrade to WebSocket for pushed status, command errors, input, configuration and ping/pong. |
| `POST /api/unlock` | Request a conditional wake when ready and hidden. |
| `POST /api/lock` | Request stow. Watch visibility and the stow flag to confirm completion. |
| `POST /api/input?btn=A&ms=55` | Send A, B, X, Y, LB, RB, UP, DOWN, LEFT or RIGHT. Holds are clamped to 30–180 ms. |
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
IFRUIT_SCREENSHOTS=/tmp/ifruit-screens ./scripts/check.sh --emulator
```

The optional Vodka check stages the patch and cross-compiles with `cargo-xwin`. The emulator option rebuilds the APK and installs it on a temporary Android 16 device. Set `KEYSTORE` for an existing signing key. The [Android test guide](android/README.md#tests) lists the required SDK packages. Captures use the test pairing.

For live testing, use a disposable save copy. Connect during loading, watch readiness, request wake at its first eligible transition and decode the stream. Stow, reopen and repeat through pause and resume. Verify that losing focus, disconnecting or stowing does not inject an extra Up.

## Source guide

| Directory | Contents |
| --- | --- |
| [android](android/) | Java app, layouts, build script, JVM and emulator tests |
| [pengvin/ifruit-companion](pengvin/ifruit-companion/) | Native mod, shared server, WebSocket handling, touch and input queue |
| [vodka](vodka/) | Standalone adapter, capture bridge, patch, build scripts and launcher examples |
| [relay](relay/) | Desktop relay, web client, installer and tests |
| [scripts](scripts/) | Unified checks and relay copy synchronization |

## Credits & License

- The Vodka phone-capture bridge in [`vodka/standalone/phone_companion.rs`](vodka/standalone/phone_companion.rs) is adapted from [FruitBowl’s original capture bridge](https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs) by [lethaltoast](https://github.com/lethaltoast). Earlier Vodka releases also used FruitBowl’s iFruit Companion ASI with VISE. FruitBowl credits [hadobedo’s FruitBasket](https://github.com/hadobedo/FruitBasket) as the original PS5 project it ported.
- This repository’s original code is licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)). FruitBowl’s source repository does not publish a license for its capture bridge.
- Positional phone touch (`pengvin/ifruit-companion/src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (GPL-3.0-or-later).
- The legacy third-person ASI source is in `vodka/ifruit-thirdperson/`.
