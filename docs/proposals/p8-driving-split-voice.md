# P8 — CarPlay / Android Auto-Style Driving Split & Hands-Free Voice Commands

**Rank:** 8 of 8 (Medium-Low Impact) · **Effort / Risk:** Medium / Low · **Status:** Scaffolded

## 1. Goal, Impact & Prior Art
Companion already renders a full interactive GPS map with offline turn-by-turn voice directions (`DriveDashboard`, `GpsOverlay`, `GpsVoice`) and reads `ViceDrive` radio stations in Control Centre. On wider screens (landscape phones, tablets, and the **Fold7 inner display**), combining GPS + speed/maneuver + inline radio controls + active call/offer card into a single CarPlay/Android Auto-style cockpit — paired with **strictly allowlisted** local voice commands (*"navigate to garage"*, *"answer call"*, *"clear pin"*, *"next station"*) — makes driving completely hands-off while keeping both hands on the controller.

- **Prior art:** **`EDCD/EDDI`** (voice-driven co-pilot + TTS callouts), **MSFS Mobile Companion** (landscape tablet cockpit panels), **Home Assistant / Android Auto** glanceable split layouts.
- **Why ranked #8:** Nice flagship polish for Fold7/tablet users, but serves a narrower slice of sessions than P1–P7 and benefits from P6's reusable station/mod card model.

## 2. v1.1.0 Baseline in This Repo
- **Android:** `DriveDashboard.java` already enforces keeping the center clear on wide windows and toggles km/h vs. mph; `GpsOverlay.java`, `GpsPlaces.java` (Home, Garage, Work + 3 favourites), `GpsVoice.java` (offline Android TTS), and `ModHub.java` (reads `ViceDrive` stations).
- **Host:** `src/mod_cards.rs` exposes `radio` (`[{name, genre}]`). No remote station-change endpoint exists yet (depends on `ViceDrive` mod supporting an action or P6 manifest).

## 3. Architecture, Wire & API Contracts

### Layout solver (`CockpitLayout`)
| Mode | Condition | Layout |
| --- | --- | --- |
| `SINGLE_PANE` | Portrait or `widthDp < 600` | Existing stacked map / standby pill (v1.1.0 behavior) |
| `LANDSCAPE_SPLIT` | Landscape & `600 <= widthDp < 840` | Left: GPS map (`0.58`), Right: stacked telemetry + media/alert (`0.42`) |
| `WIDE_COCKPIT` | Unfolded Fold7 / tablet & `widthDp >= 840` | Left: GPS map (`0.55`), Right: telemetry + station strip + call/offer card (`0.45`), preserving minimum `48 dp` touch targets and `DriveDashboard` center-clear gutter |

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
- Prefer on-device Android `SpeechRecognizer` (`EXTRA_PREFER_OFFLINE = true`); never upload audio to Companion servers or third-party relays.
- Voice commands affecting calls only execute when a matching active call/phase is confirmed by the host (same safety guard as touch buttons).

## 4. Scaffolding Already Provided
- `android/src/com/gta6/ifruit/VoiceCommand.java` + `android/tests/VoiceCommandTest.java`
  - `Kind` enum, `Result`, `parse(String transcript)` with punctuation/case/filler normalization and strict allowlist
  - Unit tests: natural phrasings, case/punctuation cleanup, strict rejection of arbitrary/unsafe phrases (e.g., `"press alt f4"`, `"delete save"`, empty/null).
- `android/src/com/gta6/ifruit/CockpitLayout.java` + `android/tests/CockpitLayoutTest.java`
  - `Mode` (`SINGLE_PANE`, `LANDSCAPE_SPLIT`, `WIDE_COCKPIT`), `Plan` (weights, touch target floor `>= 48 dp`, gutter flag)
  - `compute(int widthDp, int heightDp, boolean unfoldedOrTablet, boolean hasAlert, boolean hasStations)`
  - Unit tests: portrait phone, landscape phone, Fold7 unfolded inner screen, tablet, and minimum touch target enforcement.

## 5. Ordered Implementation Plan for Resuming Agents
1. **Android cockpit container (`android/src/com/gta6/ifruit/CockpitView.java`):**
   - Observe window width/height changes (reusing existing foldable posture handling) and query `CockpitLayout.compute(...)`.
   - Reuse existing `GpsOverlay` map view, `DriveDashboard`, `NoticeState` / active call/offer card, and `ViceDrive` station strip (sourced from `mod_cards.rs` or P6 manifest).
   - Keep `SINGLE_PANE` completely identical to v1.1.0 so portrait phones see zero regressions.
2. **Push-to-talk voice controller (`android/src/com/gta6/ifruit/VoiceCommandController.java`):**
   - Add an opt-in mic icon in the cockpit / driving bar (never auto-request `RECORD_AUDIO` on install or app start).
   - Invoke Android `SpeechRecognizer` with `EXTRA_PREFER_OFFLINE = true`, pass top transcript to `VoiceCommand.parse(...)`, and dispatch only allowlisted handlers:
     - `NAVIGATE_FAVOURITE` → `GpsPlaces` saved pin
     - `NAVIGATE_NEAREST` → local search query
     - `CLEAR_PIN` → existing clear-waypoint call
     - `CALL_*` → existing phase-checked call action
     - `STATION_*` → optional `ViceDrive` bridge once exposed (otherwise speak *"Station controls unavailable"*)
3. **Manifest permission:**
   - Only add `<uses-permission android:name="android.permission.RECORD_AUDIO" />` when wiring `VoiceCommandController` (and explain clearly in Setup that it is push-to-talk only).
4. **Station control bridge (optional):**
   - Coordinate with `ViceDrive` / **P6** manifest actions so `STATION_NEXT` / `STATION_PREV` act cleanly without global desktop key injection.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `bash android/tests/run.sh`.
- **Foldable & tablet check:** Verify Fold7 cover (`SINGLE_PANE`) ↔ inner (`WIDE_COCKPIT`) transitions preserve active route, call card, and scroll state with all buttons `>= 48 dp` and legible text scaling.
- **Voice safety check:** Test noisy/ambiguous transcripts; verify zero unintended game inputs or call actions fire when no call is active.

## 7. Non-Goals & Rollback
- **Non-goals:** Always-on wake word, cloud voice assistant/LLM integration, Android Auto head-unit distribution (Google Play restricts non-approved categories), or replacing existing `SINGLE_PANE` phone UI.
- **Rollback:** Leave **Cockpit split** and **Voice commands** toggles off in Setup; v1.1.0 `DriveDashboard` and `GpsOverlay` stay unchanged.
