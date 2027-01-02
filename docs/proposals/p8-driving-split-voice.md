# P8 — CarPlay / Android Auto-Style Driving Split & Hands-Free Voice Commands

**Rank:** 8 of 8 (Medium-Low Impact) · **Effort / Risk:** Medium / Low · **Status:** Implemented (Android)

## 1. Goal, Impact & Prior Art
Companion already renders a full interactive GPS map with offline turn-by-turn voice directions (`DriveDashboard`, `GpsOverlay`, `GpsVoice`) and reads `ViceDrive` radio stations in Control Centre. On wider screens (landscape phones, tablets, and the **Fold7 inner display**), combining GPS + speed/maneuver + inline radio controls + active call/offer card into a single CarPlay/Android Auto-style cockpit — paired with **strictly allowlisted** local voice commands (*"navigate to garage"*, *"answer call"*, *"clear pin"*, *"next station"*) — keeps driving information in view and reduces the need to touch the companion.

- **Prior art:** **`EDCD/EDDI`** (voice-driven co-pilot + TTS callouts), **MSFS Mobile Companion** (landscape tablet cockpit panels), **Home Assistant / Android Auto** glanceable split layouts.
- **Why ranked #8:** Nice flagship polish for Fold7/tablet users, but serves a narrower slice of sessions than P1–P7 and benefits from P6's reusable station/mod card model.

## 2. v1.1.0 Baseline in This Repo
- **Android:** `DriveDashboard.java` already enforces keeping the center clear on wide windows and toggles km/h vs. mph; `GpsOverlay.java`, `GpsPlaces.java` (Home, Garage, Work + 3 favourites), `GpsVoice.java` (offline Android TTS), and `ModHub.java` (reads `ViceDrive` stations).
- **Host:** `src/mod_cards.rs` exposes `radio` (`[{name, genre}]`). No remote station-change endpoint exists yet (depends on `ViceDrive` mod supporting an action or P6 manifest).

## 3. Architecture, Wire & API Contracts

### Floating GPS controls

The map fills the GPS sheet. Landscape windows at least 600 dp wide and expanded displays at least 720 dp wide get a 224–300 dp floating stack with telemetry, calls, radio preview, and optional push-to-talk. The portrait phone layout retains its map microphone. The standby dock uses compact, centered icon cells across display changes.

### Allowlisted Voice Command Parser (`VoiceCommand`)
Strict closed enum — **never** forwards raw transcripts or arbitrary keys to the game:
- `NAVIGATE_FAVOURITE` (`"home"`, `"garage"`, `"work"`, `"favourite 1..3"`)
- `NAVIGATE_NEAREST` (`"garage"`, `"gas"`, `"shop"`, `"safe house"`)
- `CLEAR_PIN`
- `CALL_ANSWER` / `CALL_DECLINE` / `CALL_HANGUP`
- `STATION_NEXT` / `STATION_PREV`
- `UNKNOWN` (ignored safely with a brief local chime/hint)

### Privacy & platform invariants
- **Push-to-talk only** (explicit tap or headset media button) — zero always-on hotword listening or background mic capture.
- Require Android’s on-device speech recognizer (API 31+) and a local English model. Try the provider’s default English first. If that model is unavailable, the next push-to-talk attempt uses English (US). When neither is available, show an explanation and leave touch controls available. If the recognizer misses speech or reports an audio error on Android 13 or later, the next attempt sends foreground microphone audio to the same on-device recognizer.
- Voice commands affecting calls only execute when the host still confirms the same active call and phase captured at the start of recognition (same safety guard as touch buttons).

## 4. Scaffolding Already Provided
- `android/src/com/gta6/ifruit/VoiceCommand.java` + `android/tests/VoiceCommandTest.java`
  - `Kind` enum, `Result`, `parse(String transcript)` with punctuation/case/filler normalization and strict allowlist
  - Unit tests: natural phrasings, case/punctuation cleanup, strict rejection of arbitrary/unsafe phrases (e.g., `"press alt f4"`, `"delete save"`, empty/null).
- `android/src/com/gta6/ifruit/CockpitLayout.java` + `android/tests/CockpitLayoutTest.java`
  - `controlsWidthDp(boolean enabled, int widthDp, int heightDp)`
  - Unit tests: portrait phone, landscape phone, Fold7 inner screen, and floating panel width bounds.

## 5. Implementation Summary (Android)
1. **Pure-JVM layout & command helpers:**
   - `android/src/com/gta6/ifruit/CockpitLayout.java`: Chooses the bounded width of the floating controls from the current window dimensions.
   - `android/src/com/gta6/ifruit/VoiceCommand.java`: Added `parseBest(List<String>)`, `favouriteSlotIndex(String)`, `matchesNearestCategory(...)`, `findNearestIndex(...)`, and safe synonyms (`"go to"`, `"gas station"`, `"safehouse"`, `"store"`, `"hangup"`).
   - Expanded `CockpitLayoutTest.java` and `VoiceCommandTest.java`.
2. **Android cockpit container (`android/src/com/gta6/ifruit/CockpitView.java` + `android/res/layout/gps.xml`):**
   - Floating Fruit-styled cards above the full-screen map have minimum `48dp` touch targets.
     - Telemetry card (speed, `km/h`/`mph` toggle, maneuver icon/heading/ETA)
     - Active call / offer card (mirrors `StoryCallController` first, then `PromptControls`, hiding the floating `storyCallBar` when docked)
     - `ViceDrive` radio station strip (populated from `CompanionClient.modCards()`, local preview with graceful unavailable notice until remote station switching exists)
     - Push-to-talk Voice card (`Push to talk` pill + status hint)
   - Added a `48dp` push-to-talk mic button (`gpsMic`) in `gps.xml` for portrait GPS when voice commands are enabled.
3. **Push-to-talk voice controller (`android/src/com/gta6/ifruit/VoiceCommandController.java`):**
   - Uses Android’s on-device recognizer with a separate session per push-to-talk attempt. Explicit cancellation, leaving GPS, or loss of focus invalidates pending callbacks. Optional `KEYCODE_HEADSETHOOK` support is available when Android delivers the key to the foreground activity.
   - Dispatches only allowlisted commands (`NAVIGATE_FAVOURITE`, `NAVIGATE_NEAREST`, `CLEAR_PIN`, phase-checked `CALL_ANSWER`/`CALL_DECLINE`/`CALL_HANGUP`, `STATION_NEXT`/`STATION_PREV`). Rejects an unrecognized first transcript or conflicting allowlisted alternatives and asks for a fresh attempt. Never forwards raw transcripts or arbitrary keys.
4. **Manifest permission & Setup toggles:**
   - Added `android.permission.RECORD_AUDIO` and `<queries><intent><action android:name="android.speech.RecognitionService"/></intent></queries>` to `android/AndroidManifest.xml` (never auto-requested on install/onboarding).
   - Added **Floating cockpit controls on wide screens** (`cockpit_split`, default `true`) and **Hands-free voice commands (push-to-talk)** (`voice_commands`, default `false`) in Setup under *Touch, sound and display*.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `bash android/tests/run.sh`.
- **Foldable & tablet check:** Verify Fold7 cover ↔ inner transitions preserve active route, call card, and scroll state with all buttons `>= 48 dp` and legible text scaling.
- **Voice safety check:** Test noisy/ambiguous transcripts; verify zero unintended game inputs or call actions fire when no call is active.

## 7. Non-Goals & Rollback
- **Non-goals:** Always-on wake word, cloud voice assistant/LLM integration, Android Auto head-unit distribution (Google Play restricts non-approved categories), or replacing existing `SINGLE_PANE` phone UI.
- **Rollback:** Turn off **Floating cockpit controls on wide screens** and **Voice commands** in Setup to use the standard GPS controls.
