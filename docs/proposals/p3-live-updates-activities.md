# P3 — Android 16 Live Updates, iOS Live Activities & Wear OS Glanceables

**Rank:** 3 of 8 (High Impact) · **Effort / Risk:** Medium / Low · **Status:** Complete (Android 16/17 Live Updates + iOS Live Activities/WidgetKit contract) *(verified live on Android 17 / API 37 REDMAGIC 9 + Fold7; macOS Xcode WidgetKit build pending)*

## 1. Goal, Impact & Prior Art
Companion already maintains live driving telemetry/ETA, timed TRAP mod offers with countdowns, and active story/PhoneComms calls — the exact three ongoing, time-sensitive states that **Android 16 Live Updates** (`Notification.ProgressStyle` status-bar chips + lock-screen cards, automatically bridged to **Wear OS**), and **iOS ActivityKit / Dynamic Island** were built to display. Players get glanceable route, offer, and call state even when the phone is locked or another app is in front, without waking the game phone.

- **Prior art:** **Home Assistant mobile** (`home-assistant/android` and `home-assistant/iOS` notification/Live Activity/Wear OS patterns), **Google Android 16 Live Updates spec** (navigation/rideshare/active timer chip budgets), **Wear OS ongoing activity complications**.
- **Why ranked #3:** High visible polish and real usability while driving on controller, with pure client-side work and zero host/protocol changes required.

## 2. v1.1.0 Baseline in This Repo
- **Android:** `android/src/com/gta6/ifruit/HandsetService.java` owns foreground channels `handset.link` (801), `handset.calls` (802), `handset.messages` (803), and `handset.drive` (804). `ActivityIsland.java` and `DriveDashboard.java` render in-app standby pills and driving readouts. `android/build.sh` compiles with `javac --release 11` against `android-35/android.jar` (`targetSdkVersion 34`).
- **iOS:** `ios/Sources/PhoneEvents.swift`, `StoryCallAudio.swift`, and `Companion.swift` track live call/event state in foreground (`iOS 17+`). No WidgetKit extension exists yet.

## 3. Architecture, Wire & API Contracts

### Priority state reducer (`CALL > OFFER > DRIVE > NONE`)
1. **CALL** (highest): active incoming or connected story/PhoneComms call. Preempts offer/drive; when call ends, any **unexpired** offer or live drive immediately resumes on the surface.
2. **OFFER**: active timed request (e.g. TRAP deal) with `expiresAtMs > nowMs`. Computes progress fraction from `(nowMs - startedAtMs) / (expiresAtMs - startedAtMs)`.
3. **DRIVE**: active driving guidance when `etaMeters >= 0` or a maneuver string is present. Computes progress fraction when `totalMeters > 0`.
4. **NONE**: clears the Live Update / Live Activity immediately (no stale card left on lock screen).

### Surface budgets
- **Status-bar / Wear OS chip text:** strictly `<= 24` code points (truncated cleanly with `…` if needed) so chips never clip awkwardly on Pixel/Samsung/Wear OS.
- **Title:** `<= 40` chars. **Subtitle:** `<= 80` chars.
- **Actions:** allowlisted IDs only (`answer`, `decline`, `hangup`, `accept`, `later`, `open_gps`, `clear_pin`).

### Android 16 / SDK-35 build compatibility rule
- **Do NOT** reference `android.app.Notification.ProgressStyle` directly in code compiled against `android-35/android.jar` — that breaks `android/build.sh` and `scripts/check.sh`.
- Gate native Live Update promotion at runtime with `LiveActivityState.supportsNativeLiveUpdates(Build.VERSION.SDK_INT)` (`>= 36`) and either compile the thin API 36 adapter behind a reflection helper or upgrade `ANDROID_PLATFORM` intentionally once all CI runners ship `android-36`.
- On API 29–35, render the exact same `Snapshot` through the existing `Notification.Builder` (`handset.drive` / `handset.calls`) with chronometer countdowns and `setOngoing(true)`.

### Privacy & platform rules
- Never include general chat/message body spam in Live Updates (Google prohibits non-urgent chat in Android 16 Live Updates).
- Respect user lock-screen alert opt-in and Android `POST_NOTIFICATIONS` / `POST_PROMOTED_NOTIFICATIONS` permission checks.

## 4. Implementation Shipped on `feature/1.2.0-proposals`
- **Android (`android/`):**
  - `LiveActivityState.java` + `LiveActivityStateTest.java`: priority reducer (`CALL > OFFER > DRIVE > NONE`), `progressMilli`, `fromHandsetDrive`, and `Throttle` (1 Hz / 25 m distance guard, instant maneuver/preemption/clear, no duplicate `NONE`).
  - `LiveUpdatePublisher.java`: API 36/37 reflection adapter for `Notification.ProgressStyle` + `Segment` (violet drive bar, amber offer bar), `setShortCriticalText`, `android.requestPromotedOngoing=true`, `NotificationManager.canPostPromotedNotifications()`, `Notification.hasPromotableCharacteristics()`, `Settings.ACTION_APP_NOTIFICATION_PROMOTION_SETTINGS`, `WearableExtender` actions, and silent `IMPORTANCE_DEFAULT` channel `handset.live` (`LIVE_ID = 805`). Falls back cleanly to standard progress/chronometer notifications on API 29–35.
  - `HandsetService.java`: feeds live call, `PhonePrompt` offer (with `OFFER_ACCEPT` / `OFFER_LATER` nonce-checked actions), and `Handset.Drive` (with `OPEN_GPS` + nonce- and revision-guarded `DRIVE_CLEAR_PIN` actions via `LiveActivityState.clearPinCommand`) into `LiveActivityState.reduce(...)`, decorates `CALL = 802` (`postCall`/`postStoryCall`) with promoted extras, suppresses duplicate `804` `DRIVE` cards when Live Updates are enabled, and clears `805` on `CALL`, `NONE`, disconnect, and `onDestroy()`.
  - `AndroidManifest.xml`, `Config.java`, `activity_main.xml`, `MainActivity.java`: adds `POST_PROMOTED_NOTIFICATIONS`, opt-out preference `live_updates` (default `true`), Setup toggle `Live updates on lock screen & watch`, conditional `Allow status-bar Live Update chips` settings shortcut on API 36+, and `open_gps` intent deep link.
- **iOS (`ios/`):**
  - `Sources/LiveActivityState.swift` + `Tests/LiveActivityStateTests.swift`: portable Foundation-only `LiveActivityContentState` (`Codable`, `Equatable`, `Hashable`, `Sendable` as required by `ActivityKit`), `LiveActivityReducer`, and matching `LiveActivityThrottle` (including `Codable` JSON round-trip and `Hashable` tests).
  - `Sources/Protocol.swift`, `Sources/LiveActivityManager.swift` (`#if canImport(ActivityKit)`, excluded from `Package.swift`) wired into `Sources/Companion.swift` (`liveActivityEnabled` default `true`, live call + `phone_offer` + `drive` status wiring, `endAll()` on disconnect/unpair).
  - `LiveActivity/iFruitLiveActivityWidget.swift` (Dynamic Island compact/minimal/expanded + Lock Screen banner) and `project.yml` (`NSSupportsLiveActivities: true` + `iFruitLiveActivity` widget extension target).

## 5. Ordered Implementation Plan for Resuming Agents
1. **Android adapter (`android/src/com/gta6/ifruit/LiveUpdatePublisher.java`):**
   - Feed `HandsetService`'s current call, `PhonePrompt` offer, and `Handset.Drive` into `LiveActivityState.reduce(...)` whenever state changes (throttle `DRIVE` updates to max 1 Hz or >= 25 m delta to save battery and avoid Wear OS wakeups).
   - Add a reflection/compat helper for Android 16 `setRequestPromotedOngoing(true)` and `Notification.ProgressStyle` (when `SDK_INT >= 36`), falling back gracefully to standard ongoing notification + `setUsesChronometer(true)` + `setChronometerCountDown(true)` on API 29–35.
   - Check `NotificationManager.canPostPromotedNotifications()` via reflection when available; show a non-nagging link in Setup if the user toggles **Live Updates** on.
   - Add Wear OS-friendly `setOnlyAlertOnce(true)` on progress ticks and `Notification.WearableExtender` actions only for explicit offer/call responses.
   - Clear notification `804` immediately on `Kind.NONE`, disconnect, or unpair.
2. **Android 16 manifest & permission:**
   - When targeting SDK 36, add `<uses-permission android:name="android.permission.POST_PROMOTED_NOTIFICATIONS" />` to `android/AndroidManifest.xml` (harmless on older APIs, required for promoted chips on API 36).
3. **iOS WidgetKit / ActivityKit extension (`ios/LiveActivity/`):**
   - In `ios/project.yml`, add a Widget Extension target `iFruitLiveActivity` referencing `LiveActivityState.swift`.
   - Define `struct iFruitActivityAttributes: ActivityAttributes` with `typealias ContentState = LiveActivityContentState`.
   - Render Dynamic Island compact leading/trailing (icon + `chipText`), minimal, expanded (turn/countdown/call controls), and Lock Screen banner using SwiftUI.
   - Start/update/end via `Activity<iFruitActivityAttributes>` in `Companion.swift`, ending all activities on background disconnect/unpair.
4. **Optional Watch companion (later phase):**
   - Android: Android 16 promoted updates mirror to Wear OS automatically; only add a dedicated Wear OS app if interactive map tiles or wrist haptics are desired.
   - iOS: `ActivityKit` syncs to watchOS Smart Stack automatically on iOS 18+ / watchOS 11+.

## 6. Verification & Physical-Phone Results (2027-01-01)
- **Automated suites:** `bash scripts/check.sh` and `./android/build.sh` pass cleanly (`android-35/android.jar`, `javac --release 11`). `swift` is not installed on this Linux host, so `ios/Tests/LiveActivityStateTests.swift` and the `iFruitLiveActivity` Xcode build require macOS.
- **Physical-phone Android 17 (API 37) live Wi-Fi verification (side-by-side `com.gta6.ifruit.preview`, `IFRUIT_ANDROID_PORT=53317`):**
  - **Devices:** REDMAGIC 9 (`NX769J`, Android 17 / API 37) and Fold7 (`SM-F966W`, Android 17 / API 37); production `com.gta6.ifruit` (and `com.gta6.ifruit.qa` on Fold7) left untouched.
  - **Native promotion verified:** Both phones logged `nativeStyle=true promotable=true canPostPromoted=true` on `handset.live` (`id=805`) with `android.requestPromotedOngoing=true`, `Notification.ProgressStyle`, and `shortCriticalText`.
  - **Full state machine & preemption:**
    - Stage 1 (`DRIVE`): `Turn right`, `640m · 1 min`, violet `ProgressStyle` bar + `Open GPS` action; 10 rapid sub-second ticks (`639..630m`) coalesced to `1` update per phone.
    - Stage 2 (`OFFER`): `TRAP · Harbor Deal`, amber `ProgressStyle` bar + `Accept` / `Later` actions preempted `DRIVE` immediately.
    - Stage 3 (`CALL`): `805` cleared cleanly and `802` `CallStyle` posted with `requestPromotedOngoing=true`.
    - Stage 4: Call ended → unexpired `OFFER` resumed → offer ended → `DRIVE` (`Turn left`, `420m`) resumed → idle cleared `805` cleanly.
  - **Visual & crash check:** Shade screenshots on both phones confirmed clean native Android 17 `ProgressStyle` rendering; `adb logcat -d -b crash` clean on both devices.

## 7. Non-Goals & Rollback
- **Non-goals:** Using Live Updates for chat/text message bodies, ads, or persistent idle connection chips; requiring Wear OS / Apple Watch apps for core functionality.
- **Rollback:** Disable **Live Updates** toggle in Setup (falls back to existing `HandsetService` alerts); `LiveActivityState` leaves no persistent state on disk.
