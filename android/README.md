# iFruit Companion for Android (native app, no Gradle)

Pure Java + Android framework APIs companion app for GTA VI's in-game iFruit phone on both **PengVIn** (native Screens ABI mod via the shared host relay) and **Vodka / FruitBowl** (via the shared host relay or directly).

See [`../README.md`](../README.md), [`../relay/README.md`](../relay/README.md), and [`../vodka/README.md`](../vodka/README.md) for PC setup.

## What it does

- Connects to the shared host relay (`http://<pc-ip>:8768`) for seamless switching between **PengVIn** and **Vodka**, or directly to Vodka's FruitBowl HTTP server (`http://<pc-ip>:8765`), authenticating with `?t=<token>&pin=<pin>`.
- Displays the live `512×1024` in-game phone stream (`/stream` MJPEG) full screen. Latest-frame-only handoff, `RGB_565` decode, and a display-priority stream thread prevent frame queueing and lag drift.
- Touch mapping on the stream:
  - **Tap an icon on the home grid** → walks the selection highlight there with D-pad presses (150 ms apart) and presses `A`. The thin white selection ring is detected dynamically (8-direction coarse scan + thinness check) so slight vertical layout shifts don't break targeting.
  - **Tap anywhere else** (inside an app or when no ring is visible) → `A`.
  - **Drag** → repeated D-pad steps, one press per ~70 dp of travel.
  - **Short swipe** → single D-pad press.
  - **Two-finger tap** → `B`.
- Bottom bar: `Back` (`B`), `LB`, `RB`, `Action` (`X`), `Stow` / `Open`, `Setup`.
- **Stow**: backs out one `B` per level via `/api/input` (keeping the session and stream live so stopping frames is the ground truth), then blanks to `"○ phone stowed — tap OPEN or the screen to bring iFruit back"`.
- **Screen-lock / app-switch sync**:
  - Bringing iFruit to the front opens the in-game phone (`UP` / `POST /api/unlock`).
  - Leaving iFruit (Home, app switch, or locking the phone → `onPause`) stows the in-game phone (`B` / `POST /api/lock`).
  - Unlocking the phone only resumes iFruit if it was the foreground app.
- **Self-healing**: `phone_visible` / `unlocked` in `/api/status` can remain stale on Vodka when capture stops. The app treats arriving frames as truth and sends a recovery `UP` toggle after 5 seconds without frames while in front.

## Setup & pairing

On first launch, enter the PC address (`http://<pc-ip>:8768` for the shared relay, or `:8765` for standalone Vodka), `token`, and `PIN` — or paste a pairing link (`http://<pc-ip>:8768/?t=<token>`).

You can also launch the app preconfigured via ADB:

```sh
adb shell am start -n com.gta6.ifruit/.MainActivity \
  --es host "http://<pc-ip>:8768" --es token <token> --es pin <pin>
```

> Both PC and Android device should be on **Tailscale** (recommended) or a LAN where TCP to port `8768` (or `8765`) is allowed.

## Build & install

Requires JDK 17+ and Android SDK build-tools 35 / platform 35 (no Gradle):

```sh
chmod +x build.sh
JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./build.sh
adb install -r iFruitCompanion.apk
```

Override SDK versions if needed with `ANDROID_BUILD_TOOLS` (default `35.0.0`) and `ANDROID_PLATFORM` (default `35`).

`minSdk 29`, `targetSdk 34`, `usesCleartextTraffic` enabled for plain HTTP over Tailscale/LAN.

> **Signing note:** Prebuilt APKs from GitHub Releases and locally built APKs use different debug keystores. If `adb install -r` fails with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, run `adb uninstall com.gta6.ifruit` first.

## Notes

- On Android 17+, `ACCESS_LOCAL_NETWORK` policy may prompt once on first local connection.
- On typical Wi-Fi links (~0.3–0.6 MB/s phone↔PC throughput), cap Vodka's capture with `LARP_PHONE_FPS=10` (~0.5 MB/s) instead of higher frame rates to avoid TCP backlog delay.
- `/api/input` only accepts `A B X Y UP DOWN LEFT RIGHT LB RB` (`R3`/`L3` return `invalid_button`).
