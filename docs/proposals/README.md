# iFruit Companion v1.2.0 Proposals — Master Index & Agent Handoff

These eight proposals capture high-value improvements drawn from adjacent second-screen companions, streaming stacks, and GTA VI modding tools, ordered strictly from **highest to lowest daily impact**. Every proposal has a self-contained implementation plan and compiling, unit-tested scaffolding on this branch so any agent can pick up a track cleanly with zero prior conversation context.

> [!NOTE]
> **Branch & baseline:** Worktree `/home/iggut/Projects/gta6-ifruit-companion-120` on branch `feature/1.2.0-proposals`, branched from `origin/main` (v1.1.0 build 103, commit `d6c0b79`). Also includes a built-in pure-Java Camera2 QR scanner (`QrDecoder.java`, `QrScannerActivity.java`, commit `97a3c5e`) in Android Setup so pairing works without an external scanner app.

## Impact-Ranked Roadmap (P1 → P8)

| Rank | Proposal | Impact | Effort / Risk | Platforms Touched | Depends On | Scaffolding Files | Status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **P1** | [Zero-Config LAN Discovery (mDNS / DNS-SD) & IP Recovery](p1-mdns-discovery.md) | **Highest** — eliminates DHCP IP drift & re-pairing friction | Low / Low | Go relay, Android, iOS | — | `native/mdns.go`, `native/mdns_broadcaster.go`, `native/tls.go`, `LanDiscovery.java`, `LanRecovery.java`, `NsdDiscovery.java`, `LanDiscovery.swift`, `LanBrowser.swift` | **Complete** *(verified live on REDMAGIC 9 + Fold7; macOS Xcode check pending)* |
| **P2** | [Forward H.264 / WebCodecs Stream & Opus Call Audio](p2-forward-h264-opus.md) | **Very High** — cuts Camera Pro / 60 FPS bandwidth & heat, ~10× smaller call audio | High / Medium | Rust host, Go relay, Android, iOS, Web | — | `src/forward_video.rs`, `src/forward_video_enc.rs`, `native/forward_codec.go`, `ForwardCodec.java`, `ForwardVideoDecoder.java`, `ForwardCodec.swift` | **Complete (H.264 `IFV1` · PengVIn + Vodka ASI)** *(86.0% Wi-Fi savings verified live on REDMAGIC 9 + Fold7; Vodka cross-check green; `libopus` & macOS Xcode pending)* |
| **P3** | [Android 16 Live Updates, iOS Live Activities & Wear OS](p3-live-updates-activities.md) | **High** — lock-screen/chip/watch ETA, TRAP countdowns & call status | Medium / Low | Android, iOS | — | `LiveActivityState.java`, `LiveUpdatePublisher.java`, `LiveActivityState.swift`, `LiveActivityManager.swift`, `iFruitLiveActivityWidget.swift` | **Complete (Android)** *(`Open GPS` + `Clear pin` wired; verified live on API 37 REDMAGIC 9 + Fold7; macOS Xcode WidgetKit pending)* |
| **P4** | [One-Plug USB Transport Mode (Zero-Wi-Fi Fallback)](p4-usb-direct-transport.md) | **High** — sub-frame jitter for Camera Pro & congested Wi-Fi | Medium / Medium | Go relay, Android | P1 (endpoint ranking) | `native/usb_transport.go`, `native/usb_watcher.go`, `native/usb_transport_test.go`, `UsbEndpoint.java`, `UsbEndpointTest.java` | **Complete (Android ADB + USB tether/RNDIS ads)** *(verified live on REDMAGIC 9; iOS USB & 60 s live Camera Pro A/B pending)* |
| **P5** | [Open Telemetry & Automation Feed (SSE / WS / Webhook / Home Assistant)](p5-telemetry-automation.md) | **Medium-High** — unlocks OBS overlays, Hue/WLED/HA, SimHub, `scymicX` | Low-Med / Low | Go relay, (opt. Rust host) | — | `native/telemetry.go`, `native/telemetry_server.go`, `native/telemetry_test.go`, `docs/examples/` | **Complete** *(Go race + live mock SSE/HA/overlay verified; live in-game check pending)* |
| **P6** | [Declarative Companion Card Manifest for Third-Party Mods](p6-mod-card-manifest.md) | **Medium-High** — mods ship Control Centre cards without Companion releases | Medium / Low | Rust host, Android, (opt. Web/iOS) | — | `src/mod_manifest.rs`, `ModCardSchema.java`, `ModCardSchemaTest.java` | **Implemented (PengVIn + Vodka ASI + Android)** |
| **P7** | [Rich Haptics & Optional Audio-to-Haptics](p7-rich-haptics.md) | **Medium** — distinct shutter, detent, turn-direction & optional rumble cues | Low-Med / Low | Android, iOS | — | `HapticPattern.java`, `HapticPlayer.java`, `HapticPatternTest.java` | Implemented (Android) |
| **P8** | [CarPlay / Android Auto Driving Split & Hands-Free Voice Commands](p8-driving-split-voice.md) | **Medium-Low** — landscape/Fold7 cockpit + allowlisted local voice actions | Medium / Low | Android, (opt. iOS) | P6 (optional station/mod actions) | `VoiceCommand.java`, `VoiceCommandTest.java`, `CockpitLayout.java`, `CockpitLayoutTest.java` | Implemented (Android) |

## Deferred Android Settings polish

- **Fold/unfold transition.** The current Fold7 effect is accepted for now. Start the reverse fade when iFruit receives the inner display’s viewport, hold 50% blur at 90°, and fade to black over 72 ms on the closing leg when Android reports it. When revisiting, record slow and quick folds on a physical Fold7 in portrait and landscape. Use those recordings to tune any late black flash on opening and any visible frame before the cover handoff. The public hinge sensor reported only 0°, 90°, and 180° during the physical checks, so timing between those readings depends on Android’s display handoff. Keep the 90° hold and reduced-motion behavior.

## Dependency Graph

```mermaid
flowchart LR
    P1["P1: mDNS / DNS-SD<br/>LAN Discovery"] --> P4["P4: One-Plug USB<br/>Transport Mode"]
    P2["P2: Forward H.264<br/>+ Opus Call Audio"]
    P3["P3: Live Updates,<br/>Live Activities & Wear OS"]
    P5["P5: Open Telemetry &<br/>Home Assistant Feed"]
    P6["P6: Declarative Mod<br/>Card Manifest"] --> P8["P8: Driving Split &<br/>Voice Commands"]
    P7["P7: Rich Haptics &<br/>Audio-to-Haptics"]
```

Independent tracks (**P1, P2, P3, P5, P6, P7**) can be executed in parallel by separate agents once assigned distinct files. Wire **P4** after **P1** (shares endpoint candidate ordering and pinned-cert matching) and **P8** after or alongside **P6** (reuses station/card metadata cleanly).

## Agent Handoff & Resume Protocol

### 1. Where to work
- **Worktree:** `/home/iggut/Projects/gta6-ifruit-companion-120`
- **Branch:** `feature/1.2.0-proposals` (based on `origin/main` `d6c0b79`)
- **Do NOT touch** `/home/iggut/Projects/gta6-ifruit-companion` (separate checkout on old `main` with uncommitted Dec 26 work).

### 2. Hard repository invariants
1. **Locked Cargo workspace:** `scripts/check.sh` runs `cargo clippy --locked --all-targets -- -D warnings` and `RUSTFLAGS="-D warnings" cargo test`. Prefer existing crates (`openh264 = "0.9.10"`, `axum`, `hyper`, `tokio`, `serde`, `serde_json`, `sha2`, `subtle`, `image`, `flate2`, `png`). If you truly must add a dependency, update `Cargo.lock` intentionally and explain why.
2. **Go 1.23 stdlib-first native relay:** `pengvin/ifruit-companion/native/go.mod` only depends on `github.com/skip2/go-qrcode`. Always run `gofmt -l .`, `go vet ./...`, and `go test -race -timeout 45s ./...`.
3. **Zero-Gradle Java 11 Android build:** `android/build.sh` and `android/tests/run.sh` compile with `javac --release 11` against `android-35/android.jar` (`minSdkVersion 29`, `targetSdkVersion 34`). **Never** use Java 17+ syntax (`record`, text blocks, pattern `switch`) or compile-time API 36 symbols (guard API 36 calls via reflection / `Build.VERSION.SDK_INT >= 36` wrapper). Plain `main(String[])` tests only — no JUnit.
4. **Portable SwiftPM package:** `ios/Package.swift` excludes platform-bound files (`App.swift`, `Companion.swift`, `PhoneAudio.swift`, `Transport.swift`) so pure logic tests stay portable. Keep new Foundation-only files free of `UIKit`, `SwiftUI`, `Network`, or `ActivityKit` imports.
5. **Relay & bundled asset sync:** Whenever you edit `relay/ifruit-relay.py`, run `./scripts/sync-relay.sh`. Never silently overwrite `pengvin/ifruit-companion/native/assets/iFruitCompanion.apk` or `apk.sha256` without running the release/APK validation check.
6. **Security & privacy:**
   - Never put auth tokens, PINs, or pairing codes in mDNS TXT records or telemetry feeds.
   - Always preserve pinned TLS certificate verification on IP recovery (P1) and USB loopback rewriting (P4). Never downgrade HTTPS pairings to plaintext HTTP.
   - Telemetry (P5) is **opt-in**, defaults to `127.0.0.1`, and redacts message bodies by default.
   - Voice commands (P8) and mod manifests (P6) use strict allowlists — no arbitrary script execution or unscoped key injection.
7. **Fail-open game hooks & backward compatibility:** Every new capability negotiates cleanly and falls back to v1.1.0 behavior when absent, unsupported, or erroring.
8. **License headers:** Put `// SPDX-License-Identifier: GPL-3.0-or-later` at the top of new Go, Rust, and Swift source files.

### 3. Verification commands
Run the full repo suite before committing each proposal:

```bash
cd /home/iggut/Projects/gta6-ifruit-companion-120
bash scripts/check.sh
```

Targeted fast loops while implementing:
- **Go relay:** `cd pengvin/ifruit-companion/native && gofmt -w . && go vet ./... && go test -race -timeout 45s ./...`
- **Rust host (PengVIn):** `cargo fmt --manifest-path pengvin/ifruit-companion/Cargo.toml && cargo clippy --locked --manifest-path pengvin/ifruit-companion/Cargo.toml -p pengvin-ifruit-companion --all-targets -- -D warnings && RUSTFLAGS="-D warnings" cargo test --manifest-path pengvin/ifruit-companion/Cargo.toml`
- **Android JVM:** `bash android/tests/run.sh`
- **Android APK compile:** `./android/build.sh` (test separately; restore/ignore generated artifacts unless releasing)
- **iOS portable tests (on macOS with Xcode/Swift):** `cd ios && swift test`

### 4. Live-game & physical-device evidence rules
Per [../roadmap.md](../roadmap.md), unit tests prove contract safety, not shipped UX. Before claiming a proposal complete for a release:
- Exercise both **PengVIn** and **stock Vodka (VISE)** runners on isolated saves/profiles.
- Test on physical Android hardware (**REDMAGIC 9** and **Fold7** cover/inner displays where relevant) and verify paired-release vs. preview installs separately.
- Record sample counts, failures, latency/bandwidth numbers, and rollback verification.
