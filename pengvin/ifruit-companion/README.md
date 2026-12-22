# iFruit Companion

Streams GTA VI's native `512×1024` in-game iFruit phone screen to the paired Android companion app and forwards touch controls back into the game.

## Requirements

- PengVIn with Mod ABI `1.4` or newer (uses the Screens ABI to capture the native phone texture without network access inside the title).
- The shared host relay (`relay/ifruit-relay.py`) running on your PC so the Android app can reach the mod over Tailscale or LAN.
- The Android companion APK (`iFruitCompanion.apk`).

## How it works

The title stays inside PengVIn's network namespace. This mod listens only on a private Unix socket:

```text
$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock  (mode 0600)
```

The host relay listens on your PC's Tailscale or LAN IP (default port `8768`), forwards requests to `pengvin.sock` while PengVIn is running, and falls back to Vodka (`127.0.0.1:8769`) otherwise.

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

See the main repository for `relay/install-relay.sh` and `relay/ifruit-companion.service.example`:

```sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Then pair the Android app to:

```text
http://<YOUR_TAILSCALE_OR_LAN_IP>:8768
```

using the `token` and `pin` from `companion.json`.

## Lifecycle

- Open iFruit Companion on Android (with the game loaded into story mode) → the mod sends D-pad Up to open the in-game phone and starts streaming.
- Leave the app or lock your phone → sends Back (`B`) to stow the phone and stops capture.
- Capture only runs while a viewer is connected and the in-game phone is active.

## Supported input buttons

`A`, `B`, `X`, `Y`, `UP`, `DOWN`, `LEFT`, `RIGHT`, `LB`, `RB`.
