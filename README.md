<div align="center">

<img src="docs/images/banner.png" alt="iFruit Companion — GTA VI live Android phone companion for PengVIn and Vodka" width="100%" />

# iFruit Companion

Use a real **Android phone** as GTA VI's live in-game **iFruit phone** on both **PengVIn** (Linux native) and **Vodka** (FruitBowl + VISE) — with crisp 3rd-person camera mode, pro touch & swipe controls, low-latency streaming, and safe multi-level stow.

[![Release](https://img.shields.io/github/v/release/iggut/gta6-ifruit-companion?label=release&color=34d399&style=flat-square)](https://github.com/iggut/gta6-ifruit-companion/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0--or--later-38bdf8?style=flat-square)](LICENSE)
[![PengVIn](https://img.shields.io/badge/PengVIn-native%20mod%20v0.2.8-4ade80?style=flat-square)](#quickstart--pengvin)
[![Vodka](https://img.shields.io/badge/Vodka-VISE%20%2B%20FruitBowl-7dd3fc?style=flat-square)](#quickstart--vodka-fruitbowl--vise)
[![Android](https://img.shields.io/badge/Android-APK%20v0.3.0--dev%20(~53%20KB)-a7f3d0?style=flat-square)](#quickstart--android-companion-app)
[![Contributions Welcome](https://img.shields.io/badge/contributions-welcome!-f472b6?style=flat-square)](#help-make-it-better)

[Screenshots](#screenshots) &middot; [Current State](#current-state-v028) &middot; [Help Make It Better](#help-make-it-better) &middot; [Install](#quickstart--pengvin) &middot; [Downloads](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.2.2)

</div>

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
      <sub><b>Vodka (FruitBowl + VISE)</b> &mdash; <code>ifruit-thirdperson.asi</code> 3P mode, 21–24 FPS Photos stream, zero-crouch stow</sub>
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
                                      └─ Vodka FruitBowl / VISE (127.0.0.1:8769)
```

Both ports stream native `512×1024` phone frames as MJPEG and accept controller/button input over the same HTTP API.

---

## Current State (`v0.2.8`)

These results cover separate runs on PengVIn and Vodka with retail GTA VI `1.0.2.1` and a Galaxy Z Fold7. The v0.2.8 renderer work applies to PengVIn.

| Component | Status | Features and test results |
|---|---|---|
| **PengVIn native mod** (`v0.2.8`) | Working | Crisp unblurred **3rd-person phone camera** (toggled live in Pause → Settings → PengVIn → Mods), `60 FPS default capture (title redraws ~30 Hz)` zero-alloc capture, static-frame skip, batched `/api/input/seq`, positional touch (`/api/touch`, tap any app icon/row/reply button), phone camera viewfinder streamed to the companion with gyro aiming + on-screen camera bar (`/api/look`, `/api/camera`), Gallery photo browser (tap card: full-screen photo; swipe left/right: next/previous of every photo the phone camera saved), gyro aiming sensitivity ×2 by default with a gear slider on the camera bar (0.5×–5.0×), 3rd-person suppression holds across stream reconnects (4 s viewer grace, `/api/status` reports `viewer`), left-edge back swipe, Snapmatic heart tap = Like (`F` Post options → Accept → Back; likes toggle; tapping the post opens comments), quick swipes that keep the press and final move across game ticks, optional system `libturbojpeg.so.0` encoder (Rust encoder fallback), camera exit that restores 3rd person and clears a stale cell-camera flag, stow-wake retry (up to 1.1 s, one retry after 1.2 s), **BuckMe / News story / Snapmatic comments pages with the PengVIn 0.3.1 renderer patch** (depth-clipped second pass deferred to the completed page), RICO key bindings (`B`=`Esc`, `X`=`F`, `Y`=`Space`, `LB`=`Q`, `RB`=`E`), server-side multi-level stow guarded by `state >= 0` (`302 ms` home / `1.06 s` deep, zero 1P snap, zero Pause menu). |
| **Vodka 3P plugin** (`ifruit-thirdperson.asi`) | Working | Original GPL-3.0 Win64 ASI hooking retail `1.0.2.1` `+0x20b9640` & `+0x43f71a0` with byte verification + shared-memory stow latch. Crisp unblurred **3rd-person phone camera** (no extra Luau DOF script needed). |
| **Vodka streaming & stow** | Working | Raised `LARP_PHONE_FPS` default to `30` (**21.3 FPS** home / **24.4 FPS** deep app, up from 7.7 FPS). Relay-side multi-level stow holds an internal `/stream` open and tracks live `frames` advancing so locking from deep inside apps backs out completely with **zero extra `B` press (zero crouch)**. |
| **Host relay** (`ifruit-relay.py`) | Working | `TCP_NODELAY` + `TCP_QUICKACK`, single-slot **latest-frame-wins** MJPEG pump (drops stale intermediate frames on large Gallery photos), persistent keep-alive Vodka forwarding, safe Vodka stow, and hardened closes: bounded 2 s `wait_closed()` + `transport.abort()` (`close_writer()`), keep-alive closed after forwarded `401`/`403`, chunk framing/extensions/trailers counted toward the 64 KiB body limit, and `GET`-only upstream retries (`POST` never replayed). |
| **Android APK** (`v0.3.0-dev`, `~53 KB`) | Working | Pure Java (no Gradle), full-screen phone view with pull-up control sheet and tap-to-wake standby screen, HTTP/1.1 keep-alive with HTTPS hostname checks, 3-slot `ARGB_8888` ring, fast white-ring home-grid detector with solid-white interior guard (ignores chat bubbles/cards), drag/flick/long-press/two-finger-back gestures, visual overlay, hardened reconnect and auto-stow on screen lock. |

### Known Limitations & Rough Edges

- **BuckMe, News articles and Snapmatic comments** need the [PengVIn 0.3.1 renderer patch](pengvin/ifruit-companion/README.md#pengvin-031-renderer-patch). Stock 0.3.1 reads the background before the title draws the clipped page. The mod alone cannot change this.
- **Snapmatic** supports a direct heart tap to toggle Like. Tapping the post opens comments.
- **Scrolling** follows the game’s actual redraw rate. The 60 FPS setting limits capture frequency. The game, device, network and JPEG encoder all affect the delay you feel.

- **Vodka setup is still multi-step**: requires [FruitBowl](https://github.com/lethaltoast/FruitBowl) v1.1.0 + a patched `vodka-fruitbowl.exe` built with `RUSTFLAGS='-C target-cpu=x86-64-v3'`. (And if `LARP_PHONE_FPS=10` is already set in ViceLauncher's `settings.json` `protonExtraEnv`, change it to `30`.)
- **WhatUp multi-option replies**: we fixed PengVIn's `X`/`Y`/`LB`/`RB`/`Esc` RICO bindings and white-bubble false matches, but multi-option story chat prompts (e.g. Lucia replies) still need broader testing across missions and saves.
- **Vodka JPEG encoder**: `vodka-fruitbowl.exe` currently runs a pure-Rust 4:4:4 JPEG encoder on the present thread — faster 4:2:0 or async encoding would push it smoothly to a locked `30+ FPS` even on older CPUs.
- **Android-only right now**: there is no native iOS companion app yet (and no built-in QR code scanner for pairing).
- **Relay packaging**: `install-relay.sh` targets Linux systemd user services; Windows users currently run `python3 relay/ifruit-relay.py` manually.

---

## Help Make It Better

This is an open community project (`GPL-3.0-or-later`) and **I'd genuinely love help making it rock-solid for everyone**. Whether you want to test on your setup, report a weird edge case, or send a PR:

- **Testing & Bug Reports** — Try it on different **Android phones / tablets / foldables**, other **GTA VI ports**, **WhatUp multi-option story chats**, **Snapmatic / Waink viewfinder**, and **incoming phone calls**. If a button or prompt misbehaves, tell us which port + which on-screen key glyph appeared.
- **Stream Speed & Quality** — Help optimize Vodka's capture path (`4:2:0` chroma subsampling, async encode thread, or static-frame skip matching PengVIn).
- **Windows & iOS Support** — A one-click Windows relay wrapper/tray app, native **iOS / PWA** companion polish, or **zero-config QR code pairing** in the Android app would be huge wins.
- **Touch UX & Accessibility** — Better contextual controls inside Photos, Camera/Waink, WhatUp, and third-party phone apps.

**Jump in:** [Open an Issue](https://github.com/iggut/gta6-ifruit-companion/issues) &middot; [Submit a Pull Request](https://github.com/iggut/gta6-ifruit-companion/pulls) &middot; [Latest Release (`v0.2.2`)](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.2.2)

---

## Key Features

- **Live `512×1024` MJPEG stream** (`60 FPS` capture cap on PengVIn, `21–24 FPS` on Vodka) with latest-frame-wins relay, persistent HTTP/1.1 keep-alive, HTTPS hostname checks, and a 3-slot `ARGB_8888` bitmap ring.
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
| `pengvin/ifruit-companion/` | Standalone PengVIn native mod `v0.2.8` (Rust `cdylib`, Screens ABI `1.4+`, optional system TurboJPEG encoder, RICO keys, 3rd-person phone hook + stow latch, server-side multi-level stow) plus `pengvin-0.3.1-phone.patch` for the depth-clipped pages. |
| `vodka/` | Capture-bridge patch vs Vodka/larp `v0.9.0-rc.2` (default `LARP_PHONE_FPS=30`), original GPL-3.0 3rd-person plugin (`vodka/ifruit-thirdperson/` → `ifruit-thirdperson.asi`), VISE helper script, and setup notes. |
| `relay/` | Latest-frame-wins `TCP_NODELAY` host relay (`ifruit-relay.py`) with safe multi-level Vodka stow, systemd user unit template, and installer (`install-relay.sh`). |
| `android/` | Pure Java Android companion app `v0.3.0-dev` (no Gradle, SDK build-tools 35). |
| `docs/images/` | Banner, icon, and showcase screenshots used by this README and mod catalogs. |
| `catalog.json` | PengVIn Mod Browser catalog entry (`ifruit-companion-pengvin-linux-x86_64.tar.gz`). |
| `portwatch.json` | ViceLauncher / PortWatch manifest (`ifruit-companion-vodka-vicelauncher.zip`). |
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

## Quickstart — Vodka (FruitBowl + VISE)

Vodka uses `vodka-fruitbowl.exe` alongside [FruitBowl](https://github.com/lethaltoast/FruitBowl) v1.1.0, VISE, and our original `plugins/ifruit-thirdperson.asi`. Full details live in [`vodka/README.md`](vodka/README.md) and [`vodka/NOTES.md`](vodka/NOTES.md).

1. Apply `vodka/vodka-phone-companion.patch` to Vodka/larp tag **`v0.9.0-rc.2`** (commit `1066fa2b1815`) and build with **`RUSTFLAGS='-C target-cpu=x86-64-v3'`** (mandatory on RADV / RX 7900 XTX to avoid amdgpu page faults).
2. Install the compiled binary as `app/vodka-fruitbowl.exe` (keep stock `vodka.exe` untouched).
3. Install FruitBowl v1.1.0 (`plugins/ifruit-companion.asi`, `scripts/fruitbowl.luau`, `scripts/fruitbowl_icons/*.png`), VISE (`xinput1_4.dll`, `vise_core.dll`, `vise-bundle.json`, `ViceHook.dll`), and **`plugins/ifruit-thirdperson.asi`** (from `ifruit-companion-vodka-vicelauncher.zip` or built via `vodka/ifruit-thirdperson/build.sh`).
4. On Linux/Proton, **prepend** `xinput1_4=n,b;` to the full `WINEDLLOVERRIDES` list (never replace the whole list or `D3D12CreateDevice` fails with `0x80070057`).
5. Set `"port_http": 8769` in `<prefix>/AppData/Local/larp/ifruit_companion.json` (avoids ViceLauncher's MCP server on `:8765`).
6. Set `LARP_PHONE_FPS=30` (default in the `v0.2.1` patch; check ViceLauncher's `settings.json` `protonExtraEnv` if an older `LARP_PHONE_FPS=10` is present).
7. Leave `LARP_NO_MODS` unset in `run-vicelauncher.cmd` so other Vodka mods continue loading normally.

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

1. Download `iFruitCompanion.apk` from [Releases](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.2.2) (or build from source — see [`android/README.md`](android/README.md)):
   ```sh
   JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
   adb install -r android/iFruitCompanion.apk
   ```
2. Pair on the **Setup** screen with `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768` plus your `token` and `pin` (or preconfigure via `adb shell am start -n com.gta6.ifruit/.MainActivity --es host ... --es token ... --es pin ...`).
3. Launch PengVIn or Vodka, load into story mode, and open **iFruit Companion**.

> Prefer **Tailscale** if your Wi-Fi router blocks peer-to-peer LAN TCP connections.

---

<details>
<summary><b>Companion HTTP API & Protocol Notes</b></summary>

Base URL: `http://<pc-ip>:8768` (via relay) or `http://<pc-ip>:8765` (standalone Vodka). Every request requires `?t=<token>&pin=<pin>`.

| Endpoint | Effect |
|---|---|
| `GET /api/status` | Returns `version`, `batch_input`, `unlocked`, `phone_visible`, `game_hooked`, `first_person`, `third_person_phone`, `stowing`, `stream_fps`, `mode`, `width`, `height`, `frames`. |
| `POST /api/unlock` | Opens the phone (D-pad Up). |
| `POST /api/lock` | Starts safe multi-level stow (`{"ok":true,"stowing":true}` via PengVIn `v0.2.1+` or the `v0.2.1+` host relay). |
| `POST /api/input?btn=<B>&ms=<ms>&replace=<0\|1>` | Presses a button: `A B X Y UP DOWN LEFT RIGHT LB RB`. |
| `POST /api/input/seq?keys=<B1,B2,...>&ms=<ms>&replace=<0\|1>` | Queues up to 16 button presses atomically (`replace=1` cancels stale queued buttons). |
| `POST /api/touch?x=<0..1>&y=<0..1>&down=<0\|1>` | Positional touch: moves the phone's widget focus to the widget under the normalized point and taps (`down=0` releases); the Android app uses it when `/api/status` reports `touch:true`. |
| `POST /api/resync` | Resets/resyncs the current frame stream. |
| `GET /stream` | Multipart MJPEG stream of the `512×1024` phone render target. |

- On PengVIn, `_GET_PLAYER_MOBILE_PHONE_MODE` (`mode=1`) stays set after the phone closes; `v0.2.1` tracks visibility via `active || state >= 0` and guards `Esc` with `state >= 0`.
- On Vodka, `ifruit-companion.asi` can leave `phone_visible` stuck `true` after closing (and stops updating when `/stream` disconnects); the `v0.2.1` relay holds an internal `/stream` open and stops as soon as `frames` stops advancing.

</details>

<details>
<summary><b>Troubleshooting</b></summary>

| Symptom | Port | Cause / Fix |
|---|---|---|
| Relay returns `503 Service Unavailable` | Both | Neither PengVIn's `pengvin.sock` nor Vodka on `127.0.0.1:8769` is running. Load into story mode first. |
| App connects on PC, times out on phone | Both | Wi-Fi router blocks LAN TCP. Use Tailscale IPs on both devices or open port `8768`. |
| `401 unauthorized (PIN/token)` | Both | Mismatched `token`/`pin` between Android app, `companion.json`, and `ifruit_companion.json`. |
| PengVIn mod fails to enable | PengVIn | Requires PengVIn Mod ABI `1.4+`. Check `<mods-dir>/.pengvin/logs/ifruit-companion.log`. |
| Crash ~50–70 s in (`0x887A0005`) | Vodka | `vodka-fruitbowl.exe` built without `RUSTFLAGS='-C target-cpu=x86-64-v3'`. |
| `D3D12CreateDevice failed 0x80070057` | Vodka | `WINEDLLOVERRIDES` dropped `d3d12`/`dxgi` — prepend `xinput1_4=n,b;` to the full list. |
| Slow ~7–8 FPS Photos on Vodka | Vodka | `LARP_PHONE_FPS=10` in ViceLauncher `settings.json` `protonExtraEnv` overrides `run-vicelauncher.cmd` — change it to `30`. |
| `INSTALL_FAILED_UPDATE_INCOMPATIBLE` | Android | Use the original signing keystore with `KEYSTORE=/path/to/debug.keystore ./android/build.sh` and install with `adb install -r` to preserve pairing. |

</details>

---

## Credits & License

- Licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)).
- Positional phone touch (`pengvin/ifruit-companion/src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (GPL-3.0-or-later).
- Vodka integration uses the standalone [FruitBowl](https://github.com/lethaltoast/FruitBowl) plugin and VISE (not redistributed in this repo); `vodka/ifruit-thirdperson/` is 100% original GPL-3.0 code.
