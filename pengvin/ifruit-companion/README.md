# iFruit Companion

Streams GTA VI's native `512×1024` in-game iFruit phone screen to the paired Android companion app with low latency, keeps the game in **3rd-person camera** while the companion is active (the character still holds and looks at the phone in hand), and forwards touch/swipe controls back into the game.

## Requirements

- PengVIn with Mod ABI `1.4` or newer (uses the Screens ABI to capture the native phone texture without network access inside the title).
- The shared host relay (`relay/ifruit-relay.py` — bundled inside this package under `relay/` and also in the main repository) running on your PC so the Android app can reach the mod over Tailscale or LAN.
- The Android companion APK (`iFruitCompanion.apk` v0.2.1+).

## What's new in v0.2.2

- **Hardened host relay**: bounded `close_writer()` (2 s `wait_closed()` + `transport.abort()`), keep-alive connections close after a forwarded `401`/`403`, chunk framing/extensions/trailers count toward the 64 KiB body limit, and upstream retries are `GET`-only (`POST` is never replayed).
- **3rd-person phone camera mode with stow latch** (live toggle in **Pause → Settings → PengVIn → Mods**): keeps the camera in crisp unblurred third person when opening, using, or stowing the phone — disconnecting `/stream` no longer snaps back to 1st person.
- **RICO key bindings fixed**: `B` = `Esc` (`0x1B`), `X` = `F`, `Y` = `Space`, `LB` = `Q`, `RB` = `E`.
- **Server-side multi-level stow**: `POST /api/lock` returns `{"ok":true,"stowing":true}` and backs out nested apps guarded by `state >= 0` (ignoring stale `mode=1`) so `Esc` never triggers the Pause menu.
- **30 FPS zero-allocation capture + batched input queue** (`POST /api/input/seq`).
- **Self-contained package**: bundles `relay/ifruit-relay.py` (latest-frame-wins MJPEG pump) and `relay/install-relay.sh`.

Looking to help make this better? Contributions, mission/chat testing, and bug reports are very welcome on [GitHub](https://github.com/iggut/gta6-ifruit-companion).

## How it works

The title stays inside PengVIn's network namespace. This mod listens only on a private Unix socket:

```text
$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock  (mode 0600)
```

The host relay listens on your PC's Tailscale or LAN IP (default port `8768`), sets `TCP_NODELAY`, forwards requests to `pengvin.sock` while PengVIn is running, and falls back to Vodka (`127.0.0.1:8769`) otherwise.

## Pairing credentials

On first load, if no pairing file exists yet, the mod automatically generates one with restrictive permissions (`0600`) at:

```text
<mods-folder>/.pengvin/data/ifruit-companion/companion.json
```

Format:

```json
{
  "token": "<16+ hex characters>",
  "pin": "<4-digit PIN>"
}
```

If you also use Vodka / FruitBowl, copy the same `token` and `pin` between Vodka's `ifruit_companion.json` and PengVIn's `companion.json` so your phone stays paired to one address and one set of credentials.

Never share `companion.json` publicly.

## Relay setup

Run the bundled installer script:

```sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Then pair the Android app to `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768` using the `token` and `pin` from `companion.json`.

> Security note: The pairing token and PIN travel in plain HTTP URLs. Prefer binding the relay to a Tailscale IP or private interface and avoid `0.0.0.0` on untrusted networks.

## Live Settings (**Pause → Settings → PengVIn → Mods**)

| Setting | Default | Range | Effect |
|---|---|---|---|
| Keep 3rd-person camera on phone | `true` | on/off | Suppresses 1st-person zoom when companion is connected |
| Companion stream FPS | `30` | `10–60` | Screen capture cadence |
| Companion JPEG quality | `62` | `35–90` | Quality vs Wi-Fi/Tailscale bandwidth |

## Supported input endpoints & buttons

- `POST /api/input?btn=<B>&ms=<ms>&replace=<0|1>`
- `POST /api/input/seq?keys=<B1,B2,...>&ms=<ms>&replace=<0|1>` (max 16 keys)
- Valid buttons: `A`, `B`, `X`, `Y`, `UP`, `DOWN`, `LEFT`, `RIGHT`, `LB`, `RB`.
