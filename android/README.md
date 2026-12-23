# iFruit Companion — Android App (v0.3.0-dev)

Pure Java Android app (`minSdk 29`, `targetSdk 34`) built with Android SDK build tools only (no Gradle).

## What's new in v0.3.0-dev

- **Full-screen “phone in hand” layout**:
  - The live `512×1024` iFruit stream fills the display (edge-to-edge, cutout-aware). The wallpaper is extended above/below tall screens so the clock and bottom row are never cropped, and the side margins on tablets stay non-interactive.
  - The controller strip moved into a **pull-up sheet** opened from a slim bottom handle: `Back`, `Select`, `X`, `Y`, `LB`, `RB`, `Setup`, `Stow`, plus live FPS / RTT / `3P` stats.
  - A **standby lock screen** (wallpaper, date, clock, *iFruit — Tap to wake*) replaces the old black “connecting” screen and is shown when the phone is asleep or the game has closed.
- **Fewer accidental inputs**:
  - Taps outside the actual stream rectangle (black margins, empty last-row grid slots) do nothing.
  - A tap during an active cursor walk is ignored until the sequence finishes.
  - Two-finger gestures recognize the first lift, so a two-finger tap can no longer turn into a swipe.
- **Lifecycle & reconnection fixes**:
  - Waking during a stow waits for the phone to finish closing, so a closing animation is never mistaken for a fresh screen.
  - Stream recovery no longer sends an extra `Up`; a sleeping phone is distinguished from a paused video stream.
  - Late frames and queued input from a previous session are rejected.
  - Input commands are never replayed after a lost reply (status reads still retry).
  - PengVIn `unlock` while the game is unfocused shows the waiting message and retries instead of stalling.
- **Transport hardening**:
  - `HttpWire` bounds HTTP headers/bodies and JPEG payloads, validates HTTP framing, and checks the HTTPS hostname.
  - `MjpegStream` uses a 3-slot `ARGB_8888` bitmap ring with safe reuse, skips frames when the UI stalls, and recovers from damaged frames/size changes.
  - Pairing errors never echo server responses that may contain credentials.
- **Touch & display preferences** (Setup): Invert vertical swipes, Haptic feedback, Show touch hints, Lock portrait orientation.
- **Touch gestures** (unchanged): axis-locked drag with instant first step at `32 dp` and repeats every `50 dp`, quick-flick rescue, `420 ms` long-press → `X`, two-finger tap or Android Back → `B`; taps on a home-grid icon use the white-ring detector and batched `/api/input/seq` navigation.

## Build

```sh
JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
```

Override signing keystore with `KEYSTORE=/path/to/debug.keystore ./android/build.sh` if updating an existing local install with a different debug cert.

## Tests

```sh
./android/tests/run.sh
```

Runs the JVM unit tests (`TouchTest`, `GridTest`, `IconTest`, `PairingTest`, `SessionTest`, and the local-socket `TransportTest`).

## Install / preconfigure via ADB

```sh
adb install -r android/iFruitCompanion.apk
adb shell am start -n com.gta6.ifruit/.MainActivity \
  --es host "http://<YOUR_TAILSCALE_OR_LAN_IP>:8768" --es token <token> --es pin <pin>
```
