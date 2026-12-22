# iFruit Companion — Android App (v0.2.0)

Pure Java Android app (`minSdk 29`, `targetSdk 34`) built with Android SDK build tools only (no Gradle).

## What's new in v0.2.0

- **Responsive touch & swipes (`TouchController.java`)**:
  - Axis-locked drag with **instant first D-pad step at 32 dp** and repeats every 50 dp (plus deliberate perpendicular axis switching).
  - **Quick-flick rescue** using `VelocityTracker` for short fast swipes (`>= 18 dp`, `< 240 ms`, `>= 260 dp/s`).
  - **Long-press (420 ms)** triggers `X` (Action).
  - **Two-finger tap** or Android **Back** button/gesture triggers `B` (Back).
  - **Optimistic home-grid cursor tracking** so rapid consecutive icon taps never overshoot.
- **Visual touch feedback (`TouchOverlayView.java`)**: tap ripple, icon target highlight ring, swipe direction chevrons, and action/back badges.
- **Ultra-low latency**:
  - Persistent **HTTP/1.1 Keep-Alive** dual sockets (`control` + `status` separated so polling never blocks taps) with `TCP_NODELAY`.
  - Raw-socket **MJPEG** reader with 64 KB receive buffer (no bufferbloat), bulk `Content-Length` reads, and a **3-slot `RGB_565` `inBitmap` ring** (zero steady-state GC, zero tearing).
  - Batched navigation sequences (`POST /api/input/seq?keys=...&ms=...&replace=1`) with automatic fallback for older/Vodka servers.
  - Region-only, LUT-accelerated **neutral-white ring detector** (`GridDetector.java`).
  - Instant `/api/status` check on open instead of blind 1.65 s sleep.
- **Clean non-overlapping layout**: live stream fills above a sleek compact bottom bar (`Back`, `LB`, `RB`, `X`, `Y`, `Stow`, `Setup`); live status pill shows FPS, RTT ms, and `3P` indicator.
- **Preferences in Setup**: Natural vertical scroll, Haptics, Touch overlay, Lock portrait.
- **Default port**: `:8768` (shared host relay).

## Build

```sh
JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
```

Override signing keystore with `KEYSTORE=/path/to/debug.keystore ./android/build.sh` if updating an existing local install with a different debug cert.

## Install / preconfigure via ADB

```sh
adb install -r android/iFruitCompanion.apk
adb shell am start -n com.gta6.ifruit/.MainActivity \
  --es host "http://<YOUR_TAILSCALE_OR_LAN_IP>:8768" --es token <token> --es pin <pin>
```
