# GTA VI iFruit Companion

Use a real **Android phone** as GTA VI's live in-game iFruit phone on both **PengVIn** and **Vodka** (FruitBowl + VISE). A lightweight host relay lets your phone stay paired to a **single address, token, and PIN** when switching between the two ports.

```text
Android APK ─── Tailscale / LAN ─── Host Relay (:8768)
                                      ├─ PengVIn native mod ($XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock)
                                      └─ Vodka FruitBowl / VISE (127.0.0.1:8769)
```

Both ports stream native `512×1024` phone frames as MJPEG and accept controller/button input over the same HTTP API.

## Features

- **Live `512×1024` MJPEG stream** (default `30 FPS` on PengVIn; `LARP_PHONE_FPS=30` on Vodka delivers `21–24 FPS` in Photos/home) with zero-allocation double-buffered capture, static-frame skip, latest-frame-wins `TCP_NODELAY` relay (drops stale intermediate frames), persistent HTTP/1.1 keep-alive sockets, and a 3-slot `RGB_565` `inBitmap` ring (128 KB receive buffer, no GC churn or backlog).
- **3rd-person phone camera mode on BOTH PengVIn and Vodka (`v0.2.1+`)**: keeps the camera in crisp, unblurred third person when opening, using, or stowing the in-game phone while a companion client is connected (the character still holds and looks at the phone in hand; Camera/Waink viewfinder still switches normally). A stow latch prevents snapping back to 1st person when disconnecting `/stream`.
- **One pairing for PengVIn and Vodka** via `relay/ifruit-relay.py` on port `8768` (avoids ViceLauncher's MCP server on `:8765` and keeps PengVIn's network namespace isolated).
- **Safe multi-level Stow & Lock (`v0.2.1+`)**: locking the phone or tapping **Stow** inside nested apps (e.g. Photos → Album → Home → Stowed) executes server-side on PengVIn (guarded by `state >= 0` so `Esc` never opens the Pause menu) and relay-side on Vodka (holds an internal `/stream` open and tracks live `frames` advancing so it never fires an extra `B` press that would make the character crouch).
- **Pro touch & swipe controls (Android v0.2.1+)**:
  - Tap a home-grid icon → fast neutral-white ring detector (with solid-white interior rejection for chat bubbles/cards) + optimistic cursor prediction + batched `/api/input/seq` walk (`replace=1`) and `A`.
  - Tap anywhere else → `A`.
  - Axis-locked drag → instant first D-pad step at `32 dp`, repeating every `50 dp` (deliberate perpendicular axis switching supported).
  - Quick flick → single D-pad step using `VelocityTracker` (`>= 18 dp`, `< 240 ms`, `>= 260 dp/s`).
  - Long-press (`420 ms`) → `X` (Action).
  - Two-finger tap or Android **Back** gesture → `B` (Back).
  - Visual feedback overlay: tap ripple, target icon ring glow, swipe chevrons, action/back badges.
  - Non-overlapping bottom bar: `Back` (`B`), `LB`, `RB`, `X`, `Y`, `Stow`/`Open`, `Setup`.
  - Setup preferences: Natural vertical scroll, Haptics, Touch overlay, Lock portrait.
- **Automatic phone lifecycle sync**:
  - Opening iFruit Companion (with story mode loaded) opens the in-game phone.
  - Leaving the app (Home, app switch, or locking your screen) stows the in-game phone.
  - Unlocking your phone only reopens iFruit if it was the foreground app.

## Repository layout

| Path | Description |
|---|---|
| `pengvin/ifruit-companion/` | Standalone PengVIn native mod v0.2.1 (Rust `cdylib`, Screens ABI `1.4+`, RICO key bindings, 3rd-person phone hook + stow latch, server-side multi-level stow). |
| `vodka/` | Capture-bridge patch vs Vodka/larp `v0.9.0-rc.2` (default `LARP_PHONE_FPS=30`), original GPL-3.0 3rd-person plugin (`vodka/ifruit-thirdperson/` → `ifruit-thirdperson.asi`), VISE helper script (`vodka/scripts/ifruit_companion_helper.luau`), setup guide, and notes. |
| `relay/` | Latest-frame-wins `TCP_NODELAY` host relay (`ifruit-relay.py`) with safe multi-level Vodka stow, systemd user unit template, and installer script (`install-relay.sh`). |
| `android/` | Pure Java Android companion app v0.2.1 (no Gradle, SDK build-tools 35). |
| `catalog.json` | PengVIn Mod Browser catalog entry for 1-click install via **Mods → Browse → Sources** (`ifruit-companion-pengvin-linux-x86_64.tar.gz`). |
| `portwatch.json` | ViceLauncher / PortWatch manifest for Vodka (`ifruit-companion-vodka-vicelauncher.zip`). |
| `LICENSE` | GNU GPL v3.0. |

---

## Quickstart — PengVIn

The PengVIn mod uses the Screens ABI to capture the native `512×1024` phone render target without giving the game network access. It exposes a private Unix socket at `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock` (`0600`).

### Option A: PengVIn Mod Browser (recommended)

1. Open **PengVIn Launcher → Mods → Browse → Sources**.
2. Add this repository URL:
   ```text
   https://github.com/iggut/gta6-ifruit-companion
   ```
   (Or add the direct mod folder link `https://github.com/iggut/gta6-ifruit-companion/tree/main/pengvin/ifruit-companion` to build from source.)
3. Install **iFruit Companion**, enable it, and launch the game once (it auto-creates `companion.json` with `0600` permissions on first load).

### Option B: Prebuilt release archive

1. Download `ifruit-companion-pengvin-linux-x86_64.tar.gz` from the [Releases](https://github.com/iggut/gta6-ifruit-companion/releases) page.
2. Extract it into your PengVIn mods directory so it forms `<mods-dir>/ifruit-companion/`:
   ```sh
   tar -xzf ifruit-companion-pengvin-linux-x86_64.tar.gz -C /path/to/pengvin/mods
   ```
3. Enable **iFruit Companion** in **PengVIn Launcher → Mods**.

### Option C: Build from source

```sh
cargo build --release --locked --manifest-path pengvin/ifruit-companion/Cargo.toml
```

Copy `target/release/libpengvin_ifruit_companion.so`, `mod.toml`, `README.md`, and `icon.svg` into `<mods-dir>/ifruit-companion/`.

### Pairing file location (PengVIn)

```text
<mods-dir>/.pengvin/data/ifruit-companion/companion.json
```

Generated automatically on first load with `0600` permissions:

```json
{
  "token": "<16-hex-char-token>",
  "pin": "<4-digit-pin>"
}
```

---

## Quickstart — Vodka (FruitBowl + VISE)

Vodka requires a patched executable (`vodka-fruitbowl.exe`) alongside the [FruitBowl](https://github.com/lethaltoast/FruitBowl) v1.1.0 payload and VISE.

Key steps (full details in [`vodka/README.md`](vodka/README.md) and [`vodka/NOTES.md`](vodka/NOTES.md)):

1. Apply `vodka/vodka-phone-companion.patch` to Vodka/larp tag **`v0.9.0-rc.2`** (commit `1066fa2b1815`) and build with **`RUSTFLAGS='-C target-cpu=x86-64-v3'`** (mandatory — omitting `v3` caused an amdgpu page fault / `0x887A0005` on RX 7900 XTX / RADV).
2. Install the compiled binary as `app/vodka-fruitbowl.exe` (keep stock `vodka.exe` untouched).
3. Install FruitBowl v1.1.0 (`plugins/ifruit-companion.asi`, `scripts/fruitbowl.luau`, `scripts/fruitbowl_icons/*.png`), VISE (`xinput1_4.dll`, `vise_core.dll`, `vise-bundle.json`, `ViceHook.dll`), and our 3rd-person plugin (`plugins/ifruit-thirdperson.asi` from `ifruit-companion-vodka-vicelauncher.zip` or built via `vodka/ifruit-thirdperson/build.sh`).
4. On Linux/Proton, **prepend** `xinput1_4=n,b;` to the full `WINEDLLOVERRIDES` list (never replace the whole list or `D3D12CreateDevice` fails with `0x80070057`).
5. Set `"port_http": 8769` in `<prefix>/AppData/Local/larp/ifruit_companion.json` (or `LARP_PHONE_PORT=8769`) so Vodka avoids ViceLauncher's MCP server on `:8765` and works behind the `:8768` host relay.
6. Set `LARP_PHONE_FPS=30` (default in the `v0.2.1` patch; range `1–60`) for snappy `21–24 FPS` photo and UI streaming — note that ViceLauncher's `settings.json` `protonExtraEnv` overrides `run-vicelauncher.cmd` if `LARP_PHONE_FPS` is already set there.
7. Do **not** set `LARP_NO_MODS=1` in `run-vicelauncher.cmd` — leaving it unset keeps native Vodka mods enabled alongside FruitBowl and VISE.

---

## Quickstart — Shared Host Relay

The relay exposes a single HTTP endpoint (`:8768`) that forwards to PengVIn's Unix socket when PengVIn is running and falls back to Vodka on `127.0.0.1:8769` otherwise.

```sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Or run manually:

```sh
python3 relay/ifruit-relay.py --address <YOUR_TAILSCALE_OR_LAN_IP> --port 8768 --vodka-port 8769
```

To use the same pairing for both ports, copy the `token` and `pin` between:

- **PengVIn:** `<mods-dir>/.pengvin/data/ifruit-companion/companion.json`
- **Vodka:** `<prefix>/AppData/Local/larp/ifruit_companion.json`

See [`relay/README.md`](relay/README.md) for details and the systemd user unit template.

---

## Quickstart — Android Companion App

1. Download `iFruitCompanion.apk` from [Releases](https://github.com/iggut/gta6-ifruit-companion/releases) (or build from source — see [`android/README.md`](android/README.md)):
   ```sh
   JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
   adb install -r android/iFruitCompanion.apk
   ```
2. Pair via the **Setup** screen with:
   - Host: `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768` (or `:8765` for standalone Vodka without ViceLauncher/relay)
   - Token & PIN: from `companion.json` / `ifruit_companion.json`
   Or preconfigure over ADB:
   ```sh
   adb shell am start -n com.gta6.ifruit/.MainActivity \
     --es host "http://<YOUR_TAILSCALE_OR_LAN_IP>:8768" --es token <token> --es pin <pin>
   ```
3. Launch either PengVIn or Vodka, wait for story mode to load, and open **iFruit Companion** on your phone.

> Prefer **Tailscale** if your Wi-Fi router blocks peer-to-peer LAN TCP connections.

---

## Companion HTTP API

Base URL: `http://<pc-ip>:8768` (via relay) or `http://<pc-ip>:8765` (standalone Vodka). Every request requires `?t=<token>&pin=<pin>`.

| Endpoint | Effect |
|---|---|
| `GET /api/status` | Returns `version`, `batch_input`, `unlocked`, `phone_visible`, `game_hooked`, `first_person`, `third_person_phone`, `stream_fps`, `mode`, `width`, `height`, `frames` (plus `app`, `lan_ips` on Vodka). |
| `POST /api/unlock` | Opens the phone (D-pad Up). On Vodka, it is a no-op if its session is already unlocked. |
| `POST /api/lock` | Starts safe multi-level stow (`{"ok":true,"stowing":true}` via PengVIn `v0.2.1+` or the `v0.2.1+` host relay; backs out all nested apps and stops without pressing `Esc`/`B` after close). |
| `POST /api/input?btn=<B>&ms=<ms>&replace=<0\|1>` | Presses a button. Valid: `A B X Y UP DOWN LEFT RIGHT LB RB` (`R3`/`L3` rejected). |
| `POST /api/input/seq?keys=<B1,B2,...>&ms=<ms>&replace=<0\|1>` | (PengVIn v0.2.0+) Queues up to 16 button presses atomically in one HTTP request; `replace=1` cancels stale queued buttons. |
| `POST /api/resync` | Resets/resyncs the current frame stream. |
| `GET /stream` | Multipart MJPEG stream of the `512×1024` phone render target. |

### Protocol quirks handled by the Android app

- `UP` toggles the phone. `/api/unlock` refuses on Vodka when its session is already unlocked; `/api/input?btn=UP` always presses D-pad Up.
- On Vodka, `phone_visible` / `unlocked` can stay stale-true once capture stops. The app treats arriving frames as ground truth and sends a recovery `UP` toggle after 5 seconds without frames while in front.
- Capture only runs while a viewer is connected (`/stream`) or after recent input activity.
- Input presses are spaced ~150 ms apart so consecutive presses of the same button do not merge.

---

## Troubleshooting

| Symptom | Port | Cause / Fix |
|---|---|---|
| Relay returns `503 Service Unavailable` | Both | Neither PengVIn's `pengvin.sock` nor Vodka on `127.0.0.1:8769` is running. Start a game and wait for story mode. |
| App connects on PC browser, times out on phone | Both | Wi-Fi router blocks LAN TCP. Use Tailscale IPs on both devices or allow the relay port (`8768`) in your firewall. |
| `401 unauthorized (PIN/token)` | Both | Mismatched `token` or `pin` between Android app, PengVIn's `companion.json`, and Vodka's `ifruit_companion.json`. |
| PengVIn mod fails to enable / missing ABI | PengVIn | Requires PengVIn with Mod ABI `1.4+`. Check `<mods-dir>/.pengvin/logs/ifruit-companion.log`. |
| `listen for iFruit: ...` error in PengVIn log | PengVIn | Ensure `$XDG_RUNTIME_DIR` is set and writable. Stale `pengvin.sock` files from crashes are cleaned automatically on startup. |
| No frames captured with FG enabled | Vodka | Build predates the `dlssfg::present` gating fix — apply `vodka/vodka-phone-companion.patch` and rebuild. |
| Phone screen never captured / partial | Vodka | Build missing the candidate-throttle fix (`CANDIDATES` consumed after throttle check). |
| Crash ~50–70 s in (`0x887A0005` / amdgpu page fault) | Vodka | Built without `RUSTFLAGS='-C target-cpu=x86-64-v3'`. Rebuild with the `v3` flag. |
| `D3D12CreateDevice failed 0x80070057` | Vodka | `WINEDLLOVERRIDES` dropped the cached `d3d12`/`dxgi` entries — prepend `xinput1_4=n,b;` to the full list. |
| ViceLauncher MCP conflicts with FruitBowl | Vodka | ViceLauncher binds `:8765`. Set `"port_http": 8769` in `ifruit_companion.json` and connect through the `:8768` relay. |
| ~0.5 s touch/stream lag over Wi-Fi | Vodka | Set `LARP_PHONE_FPS=10` to stay within ~0.5 MB/s throughput. |
| `INSTALL_FAILED_UPDATE_INCOMPATIBLE` on `adb install` | Android | Debug keystore differs from the previously installed APK. Run `adb uninstall com.gta6.ifruit` first. |

---

## Credits & License

- Licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** (0.3.1, ABI v1.6, GPL-3.0-or-later).
- Vodka capture bridge builds on **Vodka / larp** (`v0.9.0-rc.2`), **[FruitBowl](https://github.com/lethaltoast/FruitBowl)** by `lethaltoast`, and **VISE** by `letilav0`.
