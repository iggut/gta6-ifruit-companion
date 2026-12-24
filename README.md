<div align="center">

<img src="docs/images/banner.png" alt="iFruit Companion — GTA VI live Android phone companion for PengVIn and Vodka" width="100%" />

# iFruit Companion

Use a real **Android phone** as GTA VI's live in-game **iFruit phone** on both **PengVIn** (Linux native) and **Vodka** (standalone) — with crisp 3rd-person camera mode, pro touch & swipe controls, low-latency streaming, and safe multi-level stow.

[![Release](https://img.shields.io/github/v/release/iggut/gta6-ifruit-companion?label=release&color=34d399&style=flat-square)](https://github.com/iggut/gta6-ifruit-companion/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0--or--later-38bdf8?style=flat-square)](LICENSE)
[![PengVIn](https://img.shields.io/badge/PengVIn-native%20mod%20v0.3.0-4ade80?style=flat-square)](#quickstart--pengvin)
[![Vodka](https://img.shields.io/badge/Vodka-Standalone-7dd3fc?style=flat-square)](#quickstart--vodka-standalone)
[![Android](https://img.shields.io/badge/Android-APK%20v0.3.1-a7f3d0?style=flat-square)](#quickstart--android-companion-app)
[![Contributions Welcome](https://img.shields.io/badge/contributions-welcome!-f472b6?style=flat-square)](#help-make-it-better)

[Screenshots](#screenshots) &middot; [Current State](#current-state) &middot; [Help Make It Better](#help-make-it-better) &middot; [Install](#quickstart--pengvin) &middot; [Downloads](https://github.com/iggut/gta6-ifruit-companion/releases/latest)

</div>

**Vodka upstream credit:** The Vodka phone-capture bridge is adapted from [FruitBowl’s iFruit Companion](https://github.com/lethaltoast/FruitBowl) by [lethaltoast](https://github.com/lethaltoast). See [Credits & License](#credits--license) for the original source.

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screenshot-pengvin-3p.png" alt="PengVIn 3rd-person phone camera" width="100%" /><br/>
      <sub><b>PengVIn (Linux)</b> &mdash; Unblurred 3rd-person camera, 60 FPS capture cap via Screens ABI, clean 302 ms stow</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screenshot-vodka-3p.png" alt="Vodka 3rd-person phone camera and live Photos stream" width="100%" /><br/>
      <sub><b>Vodka (earlier release)</b> &mdash; <code>ifruit-thirdperson.asi</code> 3P mode, 21–24 FPS Photos stream, zero-crouch stow</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/images/screenshot-android-controls.png" alt="Android companion app controls and live screens" width="100%" /><br/>
      <sub><b>Android Companion App</b> &mdash; Full-screen phone view, pull-up controls, standby wake screen, safe multi-level Stow</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/images/screenshot-pengvin-gallery-full.jpg" alt="PengVIn Gallery photo browser: full-screen photo view" width="32%" />
      <img src="docs/images/screenshot-pengvin-gallery-card.jpg" alt="PengVIn Gallery photo card" width="32%" />
      <img src="docs/images/screenshot-pengvin-snapmatic.jpg" alt="PengVIn Snapmatic feed" width="32%" /><br/>
      <sub><b>PengVIn Gallery browser &amp; phone apps</b> &mdash; Gallery card shows the newest phone photo; <b>tap</b> it for the full-screen photo (tap again to go back), <b>swipe left / right</b> for the next / previous photo among every photo the phone camera has taken; Snapmatic feed at right</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/images/screenshot-pengvin-snapmatic-comments.jpg" alt="Snapmatic comments page with comment cards" width="32%" />
      <img src="docs/images/screenshot-pengvin-buckme.jpg" alt="BuckMe account page with balance and savings goal" width="32%" />
      <img src="docs/images/screenshot-pengvin-news-story.jpg" alt="News article page with headline, photo and body" width="32%" /><br/>
      <sub><b>Depth-clipped pages now stream too</b> (with the PengVIn renderer patch) &mdash; Snapmatic comments, BuckMe account and News story pages draw a second pass with depth/stencil bound; the patched runtime defers capture until the page is complete</sub>
    </td>
  </tr>
</table>

---

## How It Works

A lightweight host relay (`relay/ifruit-relay.py`) lets your phone stay paired to a **single address, token, and PIN** when switching between PengVIn and Vodka:

```text
Android APK ─── Tailscale / LAN ─── Host Relay (:8768, latest-frame-wins)
                                      ├─ PengVIn native mod ($XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock)
                                      └─ Vodka standalone (127.0.0.1:8769)
```

Both ports stream native `512×1024` phone frames as MJPEG and accept controller/button input over the same HTTP API.

---

## Current State

These results cover separate runs on PengVIn and Vodka with retail GTA VI `1.0.2.1` and a Galaxy Z Fold7. The renderer patch for depth-clipped pages applies to PengVIn 0.3.1. See the [companion review and verification notes](docs/companion-review.md) for the Android 0.3.1 and desktop updates.

| Component | Status | Features and test results |
|---|---|---|
| **PengVIn native mod** (`v0.3.0`) | Working | Crisp unblurred **3rd-person phone camera** (toggled live in Pause → Settings → PengVIn → Mods), `60 FPS default capture (title redraws ~30 Hz)` with beat-frequency-safe pacing, zero-alloc capture, static-frame skip, batched `/api/input/seq`, zero-dep RFC 6455 WebSocket (`/api/ws`) for touch/look/camera/config + pushed status snapshots, live FPS/quality config (`/api/config`, `10–60 FPS`, `35–90` JPEG quality), header auth (`Authorization: Bearer` / `X-iFruit-Token`+`X-iFruit-Pin`), UI-thread positional touch (`/api/touch`, tap any app icon/row/reply button with immediate action drain), phone camera viewfinder streamed to the companion at up to 60 FPS with fixed-point scaling, scoped `/dev/uinput` gyro aiming + on-screen camera bar (`/api/look`, `/api/camera`), Gallery photo browser (tap card: full-screen photo; swipe left/right: next/previous of every photo the phone camera saved), gyro aiming sensitivity ×2 by default with a gear slider on the camera bar (0.5×–5.0×), 3rd-person suppression holds across stream reconnects (4 s viewer grace, `/api/status` reports `viewer`), left-edge back swipe, Snapmatic heart tap = Like (`F` Post options → Accept → Back; likes toggle; tapping the post opens comments), quick swipes that keep press/final move and initial flick velocity across game ticks, optional system `libturbojpeg.so.0` encoder (`4:2:0` + `FASTDCT`, Rust encoder fallback), camera exit that restores 3rd person and clears a stale cell-camera flag, stow-wake retry (up to 1.1 s, one retry after 1.2 s), **BuckMe / News story / Snapmatic comments pages with the PengVIn 0.3.1 renderer patch** (depth-clipped second pass deferred to the completed page), RICO key bindings (`B`=`Esc`, `X`=`F`, `Y`=`Space`, `LB`=`Q`, `RB`=`E`), server-side multi-level stow guarded by `state >= 0` (`302 ms` home / `1.06 s` deep, zero 1P snap, zero Pause menu). |
| **Vodka standalone** (`vodka-ifruit.exe`) | Working | One executable owns the loopback HTTP/WebSocket server, live FPS & JPEG quality config (`/api/config` + dynamic IJG quant tables), phone-widget touch, input queue, third-person hooks and renderer capture — no FruitBowl/VISE dependency. Shares `server.rs`, `ws.rs`, `input_queue.rs` and UI-thread `phone_touch.rs` with the PengVIn mod; `phone_companion.rs` lives in `vodka/standalone/` so the upstream patch stays minimal. Zero-alloc double-buffered capture, `4:2:0` baseline JPEG encoder with static-frame skip and dark-panel fast path, center-square `D3D12_BOX` backbuffer readback composing the same `512×1024` viewfinder layout (HUD component `0x85f484de`, 3-tick exit debounce), rate-normalized camera gyro aiming, positional touch, drag/fling scrolling, left-edge back swipe, multi-level stow and lock-screen auto-stow. |
| **Host relay** (`ifruit-relay.py`) | Working | `TCP_NODELAY` + `TCP_QUICKACK` (coalesced per request head), single-slot **latest-frame-wins** MJPEG pump (drops stale intermediate frames on large Gallery photos), bidirectional RFC 6455 `/api/ws` tunneling, Bearer/header auth forwarding, built-in **Universal Web Companion** (`GET /` with CSP, fragment pairing `#t=&pin=`, touch/drag/scroll, viewfinder drag/pinch/gyro, FPS/quality presets), terminal QR code pairing (`--show-qr`), persistent keep-alive Vodka forwarding, safe Vodka stow, and hardened closes: bounded 2 s `wait_closed()` + `transport.abort()` (`close_writer()`), keep-alive closed after forwarded `401`/`403`, chunk framing/extensions/trailers counted toward the 64 KiB body limit, and `GET`-only upstream retries (`POST` never replayed). |
| **Android APK** (`v0.3.1`) | Local build | Aspect-fit display with decorative ribbons, confirmed pairing, header authentication, stalled-gesture cancellation and command rejection messages. Pure Java (no Gradle), full-screen phone view with pull-up control sheet and tap-to-wake standby screen, pure-Java RFC 6455 `WsClient` (Bearer auth, touch/look/camera/config + pushed status snapshots, HTTP fallback), `ifruit://pair` deep-link prefill (never auto-connects), live FPS (`60/30/15`) and JPEG quality (`Low 45 / Bal 62 / High 82`) presets, camera viewfinder touch-drag aiming + 2-finger pinch zoom + `−`/`+` zoom buttons, separate persistent HTTP/1.1 keep-alive connections for control, status, and coalesced 60 Hz gyro look, HTTPS hostname checks, 3-slot `ARGB_8888` ring with pure-Java JPEG SOF dimension parsing (single native decode per frame), immediate tap release (no artificial 28–30 ms hold), 500 ms live polling (2 s heartbeat while WS is open) with quick post-tap/camera re-polls, fast white-ring home-grid detector with solid-white interior guard (ignores chat bubbles/cards), drag/flick/long-press/two-finger-back gestures, visual overlay, hardened reconnect and auto-stow on screen lock. |

### Known Limitations & Rough Edges

- **BuckMe, News articles and Snapmatic comments** need the [PengVIn 0.3.1 renderer patch](pengvin/ifruit-companion/README.md#pengvin-031-renderer-patch). Stock 0.3.1 reads the background before the title draws the clipped page. The mod alone cannot change this.
- **Snapmatic** supports a direct heart tap to toggle Like. Tapping the post opens comments.
- **Scrolling** follows the game’s actual redraw rate. The 60 FPS setting limits capture frequency. The game, device, network and JPEG encoder all affect the delay you feel.

- **WhatUp multi-option replies**: we fixed PengVIn's `X`/`Y`/`LB`/`RB`/`Esc` RICO bindings and white-bubble false matches, but multi-option story chat prompts (e.g. Lucia replies) still need broader testing across missions and saves.
- **Android / Web Companion**: There is no native iOS app yet, though any phone or tablet browser can use the built-in Universal Web Companion served directly by the relay at `GET /` (with `--show-qr` terminal QR pairing). The Android app supports `ifruit://pair` deep-link prefill when scanned from a camera app or opened via link.
- **Relay packaging**: `install-relay.sh` targets Linux systemd user services; Windows users currently run `python3 relay/ifruit-relay.py` manually.

---

## Help Make It Better

This is an open community project (`GPL-3.0-or-later`) and **I'd genuinely love help making it rock-solid for everyone**. Whether you want to test on your setup, report a weird edge case, or send a PR:

- **Testing & Bug Reports** — Try it on different **Android phones / tablets / foldables**, other **GTA VI ports**, **WhatUp multi-option story chats**, **Snapmatic / Waink viewfinder**, and **incoming phone calls**. If a button or prompt misbehaves, tell us which port + which on-screen key glyph appeared.
- **Stream Speed & Quality** — Profile end-to-end latency on more Android devices and Wi-Fi setups.
- **Windows & iOS Support** — A one-click Windows relay wrapper/tray app, native **iOS / PWA** companion polish, or **zero-config QR code pairing** in the Android app would be huge wins.
- **Touch UX & Accessibility** — Better contextual controls inside Photos, Camera/Waink, WhatUp, and third-party phone apps.

**Jump in:** [Open an Issue](https://github.com/iggut/gta6-ifruit-companion/issues) &middot; [Submit a Pull Request](https://github.com/iggut/gta6-ifruit-companion/pulls) &middot; [Latest Release](https://github.com/iggut/gta6-ifruit-companion/releases/latest)

---

## Key Features

- **Live `512×1024` MJPEG stream** (`60 FPS` default capture cap on both ports) with latest-frame-wins relay, persistent HTTP/1.1 keep-alive, HTTPS hostname checks, and a 3-slot `ARGB_8888` bitmap ring.
- **3rd-person phone camera on both PengVIn & Vodka** — character holds the phone naturally in hand with crisp unblurred world view; Camera/Waink viewfinder switches normally. Stow latch prevents snapping to 1st person on stream disconnect.
- **Safe multi-level Stow & Lock** — locking your phone or tapping **Stow** inside nested apps exits completely without opening PengVIn's Pause menu or crouching in Vodka.
- **Pro touch & swipe controls (Android)**
  - Tap a home-grid icon → fast white-ring detection + optimistic cursor prediction + batched `/api/input/seq` walk (`replace=1`) and `A`.
  - Tap anywhere else → `A`.
  - Axis-locked drag → instant first step at `32 dp`, repeating every `50 dp` (deliberate axis switch supported).
  - Quick flick → single D-pad step (`>= 18 dp`, `< 240 ms`, `>= 260 dp/s`).
  - Long-press (`420 ms`) → `X` (Action) · Two-finger tap or Android **Back** → `B`.
  - Full-screen phone view with a slim bottom handle that pulls up a control sheet (`Back`, `Select`, `X`, `Y`, `LB`, `RB`, `Setup`, `Stow`, live FPS/RTT/3P stats) and a tap-to-wake standby screen (preferences for inverted swipes, haptics, touch hints, and portrait lock). Taps in the side margins or empty grid slots are ignored.

---

## Repository Layout

| Path | Description |
|---|---|
| `pengvin/ifruit-companion/` | Standalone PengVIn native mod `v0.3.0` (Rust `cdylib`, Screens ABI `1.4+`, zero-dep RFC 6455 WebSocket, live FPS/quality config, optional system TurboJPEG `4:2:0` + `FASTDCT` encoder, RICO keys, 3rd-person phone hook + stow latch, server-side multi-level stow) plus `pengvin-0.3.1-phone.patch` for the depth-clipped pages. |
| `vodka/` | Standalone Vodka build (`build.sh [--check]`), standalone renderer/capture (`standalone/phone_companion.rs`) and title adapters, minimal upstream patch (`vodka-phone-companion.patch`), and setup notes. |
| `scripts/` | Maintenance & verification helpers: `check.sh [--emulator] [--vodka <path>]` (relay sync, `cargo fmt`, strict Clippy, PengVIn and Vodka wake tests with `-D warnings`, relay, web and Python helper tests, Android JVM tests, optional disposable Android emulator, optional Vodka patch + `xwin check`) and `sync-relay.sh`. |
| `relay/` | Latest-frame-wins `TCP_NODELAY` host relay (`ifruit-relay.py`) with safe multi-level Vodka stow, systemd user unit template, and installer (`install-relay.sh`). |
| `android/` | Pure Java Android companion app `v0.3.1` (no Gradle, SDK build-tools 35). |
| `docs/images/` | Banner, icon, and showcase screenshots used by this README and mod catalogs. |
| `catalog.json` | PengVIn Mod Browser catalog entry (`ifruit-companion-pengvin-linux-x86_64.tar.gz`). |
| `portwatch.json` | Manifest for the published legacy Vodka release. |
| `LICENSE` | GNU GPL v3.0. |

---

## Quickstart — PengVIn

The PengVIn mod captures the native `512×1024` phone render target via the Screens ABI without giving the game network access. It listens only on `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock` (`0600`).

> **BuckMe, News articles and Snapmatic comments on PengVIn 0.3.1** need a one-file renderer patch (`pengvin-0.3.1-phone.patch`, shipped in the archive) so the runtime reads the page after its depth-clipped second pass. Stock 0.3.1 shows only the page chrome / splash. Steps: [`pengvin/ifruit-companion/README.md#pengvin-031-renderer-patch`](pengvin/ifruit-companion/README.md#pengvin-031-renderer-patch).

### Option A: PengVIn Mod Browser (recommended)

1. Open **PengVIn Launcher → Mods → Browse → Sources**.
2. Add this repository URL:
   ```text
   https://github.com/iggut/gta6-ifruit-companion
   ```
   (Or add `https://github.com/iggut/gta6-ifruit-companion/tree/main/pengvin/ifruit-companion` to build from source.)
3. Install **iFruit Companion**, enable it, and launch the game once (auto-generates `companion.json` with `0600` permissions).

### Option B: Prebuilt release archive

```sh
tar -xzf ifruit-companion-pengvin-linux-x86_64.tar.gz -C /path/to/pengvin/mods
```

Enable **iFruit Companion** in **PengVIn Launcher → Mods**.

### Option C: Build from source

```sh
cargo build --release --locked --manifest-path pengvin/ifruit-companion/Cargo.toml
```

Copy `target/release/libpengvin_ifruit_companion.so`, `mod.toml`, `README.md`, and `icon.svg` into `<mods-dir>/ifruit-companion/`.

Pairing file: `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` (`0600`):
```json
{ "token": "<16-hex-char-token>", "pin": "<4-digit-pin>" }
```

---

## Quickstart — Vodka standalone

Build and install `vodka-ifruit.exe` using the [Vodka setup guide](vodka/README.md) (the `ifruit-companion-vodka-standalone.zip` release asset is the ready-to-build source kit, also produced by `./vodka/package.sh`). Start the shared relay and use the same Android app and pairing details. The integrated executable uses Vodka's gamepad and renderer interfaces directly.

---

## Quickstart — Shared Host Relay

The relay exposes one endpoint (`:8768`) that routes to PengVIn's Unix socket when PengVIn is running and falls back to Vodka on `127.0.0.1:8769` otherwise.

```sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Or run manually:

```sh
python3 relay/ifruit-relay.py --address <YOUR_TAILSCALE_OR_LAN_IP> --port 8768 --vodka-port 8769
```

Copy the same `token` and `pin` between PengVIn's `companion.json` and Vodka's `ifruit_companion.json` so your phone stays paired across both ports. See [`relay/README.md`](relay/README.md) for systemd details.

> **Updating the mod does not replace an already-installed host relay.** After updating, re-run `./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>` from the extracted archive (or copy the new `relay/ifruit-relay.py` over `~/.local/libexec/ifruit-relay.py` and restart `ifruit-companion.service`) to pick up relay fixes such as the v0.2.2 hardening.

---

## Quickstart — Android Companion App

1. Download `iFruitCompanion.apk` from [Releases](https://github.com/iggut/gta6-ifruit-companion/releases) or build from source. See [`android/README.md`](android/README.md).
   ```sh
   JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
   adb install -r android/iFruitCompanion.apk
   ```
2. Pair on the **Setup** screen with `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768` plus your `token` and `pin` (or prefill via `adb shell am start -n com.gta6.ifruit/.MainActivity --es host ... --es token ... --es pin ...`). Review the host and tap **Save and connect**.
3. Launch PengVIn or Vodka, load into story mode, and open **iFruit Companion**.

> Prefer **Tailscale** if your Wi-Fi router blocks peer-to-peer LAN TCP connections.

---

<details>
<summary><b>Companion HTTP API & Protocol Notes</b></summary>

Base URL: `http://<pc-ip>:8768` (via relay) or `http://127.0.0.1:8769` on the Vodka host. Requests accept `Authorization: Bearer <token>:<pin>` or `X-iFruit-Token` + `X-iFruit-Pin` headers, or legacy `?t=<token>&pin=<pin>` query parameters.

| Endpoint | Effect |
|---|---|
| `GET /` | Built-in single-page **Universal Web Companion** (served by the relay even when no game is running; supports `#t=&pin=` URL fragment pairing). |
| `GET /api/ws` | RFC 6455 WebSocket upgrade for `touch`, `look`, `camera`, `input`, `seq`, `config`, `unlock`, `lock`, `resync`, `ping`→`pong`, and instant server-pushed `status` snapshots. Rejected discrete commands return `{"t":"error","command":"input","error":"unfocused"}` or a similar reason. |
| `GET /api/status` | Returns `version`, `batch_input`, `ws`, `config`, `header_auth`, `unlocked`, `phone_visible`, `game_hooked`, `first_person`, `third_person_phone`, `stowing`, `stream_fps`, `jpeg_quality`, `mode`, `width`, `height`, `frames`. |
| `POST /api/config?fps=<10..60>&quality=<35..90>` | Dynamically updates live capture FPS and JPEG quality on both PengVIn and Vodka (also available as a `config` message on `/api/ws`). |
| `POST /api/unlock` | Requests a wake if the phone is hidden. Wait for `game_hooked` before sending. |
| `POST /api/lock` | Starts safe multi-level stow (`{"ok":true,"stowing":true}` via PengVIn `v0.2.1+` or the `v0.2.1+` host relay). |
| `POST /api/input?btn=<B>&ms=<ms>&replace=<0\|1>` | Presses a button: `A B X Y UP DOWN LEFT RIGHT LB RB`. |
| `POST /api/input/seq?keys=<B1,B2,...>&ms=<ms>&replace=<0\|1>` | Queues up to 16 button presses atomically (`replace=1` cancels stale queued buttons). |
| `POST /api/touch?x=<0..1>&y=<0..1>&down=<0\|1>` | Positional touch when `touch:true`. Release with `down=0` or cancel the press without a tap with `down=0&cancel=1` on the updated servers. |
| `POST /api/aim?rx=<−1..1>&ry=<−1..1>` | FruitBowl camera right-stick position. The Android app sends zero when motion stops. |
| `POST /api/resync` | Resets/resyncs the current frame stream. |
| `GET /stream` | Multipart MJPEG stream of the `512×1024` phone render target. |

- On PengVIn, `_GET_PLAYER_MOBILE_PHONE_MODE` (`mode=1`) stays set after the phone closes; `v0.2.1` tracks visibility via `active || state >= 0` and guards `Esc` with `state >= 0`.
- On Vodka, `ifruit-companion.asi` can leave `phone_visible` stuck `true` after closing (and stops updating when `/stream` disconnects); the `v0.2.1` relay holds an internal `/stream` open and stops as soon as `frames` stops advancing.

</details>

<details>
<summary><b>Troubleshooting</b></summary>

| Symptom | Port | Cause / Fix |
|---|---|---|
| Relay returns `503 Service Unavailable` | Both | If status is offline, check PengVIn’s `pengvin.sock` or Vodka on `127.0.0.1:8769`. If a command returns `loading`, wait for gameplay. For `unfocused`, bring the game back into focus. |
| App connects on PC, times out on phone | Both | Wi-Fi router blocks LAN TCP. Use Tailscale IPs on both devices or open port `8768`. |
| `401 unauthorized (PIN/token)` | Both | Mismatched `token`/`pin` between Android app, `companion.json`, and `ifruit_companion.json`. |
| PengVIn mod fails to enable | PengVIn | Requires PengVIn Mod ABI `1.4+`. Check `<mods-dir>/.pengvin/logs/ifruit-companion.log`. |
| Crash ~50–70 s in (`0x887A0005`) | Vodka | `vodka-ifruit.exe` built without `RUSTFLAGS='-C target-cpu=x86-64-v3'`. |
| Slow ~7–8 FPS Photos on Vodka | Vodka | `LARP_PHONE_FPS=10` in ViceLauncher `settings.json` `protonExtraEnv` overrides `run-vicelauncher.cmd` — remove the old override to use the default. |
| `INSTALL_FAILED_UPDATE_INCOMPATIBLE` | Android | Use the original signing keystore with `KEYSTORE=/path/to/debug.keystore ./android/build.sh` and install with `adb install -r` to preserve pairing. |

</details>

---

## Credits & License

- The Vodka phone-capture bridge in [`vodka/standalone/phone_companion.rs`](vodka/standalone/phone_companion.rs) is adapted from [FruitBowl’s original capture bridge](https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs) by [lethaltoast](https://github.com/lethaltoast). Earlier Vodka releases also used FruitBowl’s iFruit Companion ASI with VISE. FruitBowl credits [hadobedo’s FruitBasket](https://github.com/hadobedo/FruitBasket) as the original PS5 project it ported.
- This repository’s original code is licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)). FruitBowl’s source repository does not publish a license for its capture bridge.
- Positional phone touch (`pengvin/ifruit-companion/src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (GPL-3.0-or-later).
- The legacy third-person ASI source is in `vodka/ifruit-thirdperson/`.
