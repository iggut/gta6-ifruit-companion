# P3 — Android 16 Live Updates, iOS Live Activities & Wear OS Glanceables

**Rank:** 3 of 8 (High Impact) · **Effort / Risk:** Medium / Low · **Status:** Scaffolded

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

## 4. Scaffolding Already Provided
- `android/src/com/gta6/ifruit/LiveActivityState.java` + `android/tests/LiveActivityStateTest.java`
  - `Kind` (`NONE`, `CALL`, `OFFER`, `DRIVE`), `CallInput`, `OfferInput`, `DriveInput`, immutable `Snapshot`
  - `reduce(CallInput, OfferInput, DriveInput, long nowMs)` with priority preemption, expiry filtering, progress clamping `[0f..1f]`, action allowlist, and `wearSummary` / `chipText` (`<= 24` chars)
  - `supportsNativeLiveUpdates(int sdkInt)` (`sdkInt >= 36`)
  - Unit tests: preemption + resume after call ends, expired offer/call suppression, progress clamping, chip truncation.
- `ios/Sources/LiveActivityState.swift` + `ios/Tests/LiveActivityStateTests.swift`
  - Matching portable Foundation-only `Codable, Equatable` `LiveActivityContentState` & `LiveActivityReducer.reduce(...)`.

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

## 6. Verification & Acceptance Criteria
- **Unit tests:** `bash android/tests/run.sh`, `swift test` (macOS).
- **Emulator (Android 36 image):** Trigger `DRIVE` → verify status-bar chip + lock-screen card; inject `OFFER` → chip switches to countdown; inject `CALL` → call preempts; end `CALL` → unexpired `OFFER` returns; expire `OFFER` → `DRIVE` returns; clear route → card dismissed cleanly.
- **Physical device check:** Verify on Fold7/REDMAGIC 9 (and Wear OS watch if paired) that battery drain is negligible and updates never re-buzz on every ETA tick.

## 7. Non-Goals & Rollback
- **Non-goals:** Using Live Updates for chat/text message bodies, ads, or persistent idle connection chips; requiring Wear OS / Apple Watch apps for core functionality.
- **Rollback:** Disable **Live Updates** toggle in Setup (falls back to existing `HandsetService` alerts); `LiveActivityState` leaves no persistent state on disk.
