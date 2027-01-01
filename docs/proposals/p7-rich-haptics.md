# P7 — Rich Haptics & Optional Audio-to-Haptics

**Rank:** 7 of 8 (Medium Impact) · **Effort / Risk:** Low-Medium / Low · **Status:** Scaffolded

## 1. Goal, Impact & Prior Art
Today Companion’s Android haptics rely mainly on generic `HapticFeedbackConstants.CLOCK_TICK` calls and simple system vibration for alerts. Upgrading to distinct tactile signatures (unlock-slider detent, mechanical camera shutter, left-vs-right turn-approaching taps, arrival confirmation, urgent offer pulse, call cadence) plus an **optional** band-filtered audio-to-haptics envelope driven from `IFCA` 24 kHz PCM16 frames makes the handset feel like a physical in-game device instead of a generic web wrapper.

- **Prior art:** **`AlkaidLab/moonlight-audio-haptics`** (band-filtered real-time audio-to-haptics synthesis for streaming clients), **SimHub** (tactile feedback cues from telemetry events), Android `VibrationEffect.Composition` (API 30+), iOS Core Haptics.
- **Why ranked #7:** Pure polish/immersion gain with zero protocol or host changes; easy to land cleanly behind the existing `Haptic feedback` toggle in Setup.

## 2. v1.1.0 Baseline in This Repo
- **Android:** `Config.hapticsEnabled(Context)` already provides the global haptics toggle (`ControlCentre.java`, `activity_main.xml`). `CameraBar.java`, `CameraTools.java`, and `LiveNotice.java` call `performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)`. `minSdkVersion 29`, `targetSdkVersion 34`.
- **Call audio source:** `StoryCallAudio.java` already receives 20 ms mono 24 kHz signed PCM16 frames (480 samples) from `story_call_audio.rs`.
- **iOS:** `ios/Sources/PhoneAudio.swift` handles audio output; no Core Haptics engine yet.

## 3. Architecture, Wire & API Contracts

### Semantic haptic cues (zero wire changes)
| Cue | Physical Feel | API 30+ Primitive Intent | API 29 Fallback |
| --- | --- | --- | --- |
| `UNLOCK_DETENT` | Crisp mechanical latch release | `PRIMITIVE_TICK` (0.7) → 35 ms → `PRIMITIVE_CLICK` (1.0) | `[0, 12, 35, 22]` |
| `SHUTTER_CLICK` | Two-stage camera shutter snap | `PRIMITIVE_CLICK` (0.9) → 28 ms → `PRIMITIVE_THUD` (0.45) | `[0, 18, 28, 12]` |
| `TURN_LEFT` | Distinct double-short tap | 2× `PRIMITIVE_TICK` (0.65, 65 ms gap) | `[0, 14, 65, 14]` |
| `TURN_RIGHT` | Distinct short-then-firm tap | `PRIMITIVE_TICK` (0.45) → 80 ms → `PRIMITIVE_CLICK` (0.85) | `[0, 10, 80, 26]` |
| `ARRIVAL` | Satisfying triple settle | `PRIMITIVE_CLICK` → `PRIMITIVE_CLICK` → `PRIMITIVE_LOW_TICK` | `[0, 20, 60, 20, 60, 15]` |
| `OFFER_URGENT` | Quick attention buzz | 2× `PRIMITIVE_QUICK_RISE` / `CLICK` | `[0, 35, 55, 35]` |
| `CALL_PULSE` | Gentle ring cadence pulse | `PRIMITIVE_LOW_TICK` (0.6) → 140 ms → `PRIMITIVE_LOW_TICK` (0.6) | `[0, 40, 140, 40]` |

### Optional Audio-to-Haptics Envelope (`AudioHapticEnvelope`)
- Operates **locally** on 20 ms 24 kHz mono PCM16 frames (480 samples, identical to `IFCA` call audio).
- 1-pole low-pass filter isolates bass/voice-body energy → RMS → noise-floor hysteresis gate → attack/release smoothing → normalized `[0.0f..1.0f]` amplitude.
- Strict invariant: **always off by default** for continuous audio-to-haptics (separate opt-in toggle in Setup); completely silent when `Config.hapticsEnabled` is `false` or the handset is in system silent/do-not-disturb override.

## 4. Scaffolding Already Provided
- `android/src/com/gta6/ifruit/HapticPattern.java` + `android/tests/HapticPatternTest.java`
  - `Cue` enum (all 7 semantic cues), `Segment` (`delayMs`, `primitiveId`, `scale`), `Recipe` (`segments`, `waveformTimings`, `waveformAmplitudes`)
  - Pure primitive ID constants matching Android `VibrationEffect.Composition` (API 30) without breaking API 29 runtime compatibility
  - `recipe(Cue)` and `canPlay(boolean hapticsEnabled, boolean hasVibrator, boolean ringerAllows)`
  - `AudioHapticEnvelope` (1-pole low-pass + RMS + hysteresis + attack/release smoothing over 24 kHz PCM16 frames)
  - Unit tests: every cue has valid API 29 & API 30+ recipes, mute gating, silence outputs `0f`, bass pulse triggers bounded non-zero amplitude, release decays smoothly.

## 5. Ordered Implementation Plan for Resuming Agents
1. **Android player (`android/src/com/gta6/ifruit/HapticPlayer.java`):**
   - Resolve `VibratorManager` on API 31+ or `Vibrator` on API 29–30.
   - Cache `vibrator.areAllPrimitivesSupported(...)` once at startup; use `VibrationEffect.startComposition()` when `SDK_INT >= 30` and primitives are supported, otherwise fall back to `VibrationEffect.createWaveform(timings, amplitudes, -1)` (checking `hasAmplitudeControl()`).
   - Wrap all vibrator calls with `try/catch (RuntimeException)` and respect `Config.hapticsEnabled(ctx)`.
2. **Wire semantic cues (one-line call sites):**
   - Unlock slider threshold completion → `Cue.UNLOCK_DETENT`
   - `CameraShutter` / `CameraBar` capture → `Cue.SHUTTER_CLICK`
   - `GpsVoice` turn-approaching callback → `Cue.TURN_LEFT` / `Cue.TURN_RIGHT` / `Cue.ARRIVAL`
   - `StandbyNotices` timed offer arrival → `Cue.OFFER_URGENT`
   - `HandsetService` incoming call → `Cue.CALL_PULSE` (respecting ring/vibrate mode)
3. **Optional audio-to-haptics toggle:**
   - Default `false` in `Config.java` (`"audio_haptics"`). When enabled during a connected story call, feed `StoryCallAudio` PCM16 chunks into `AudioHapticEnvelope` and emit short `ONE_SHOT` pulses only when amplitude crosses gate.
4. **iOS Core Haptics port (phase 2):**
   - Create `ios/Sources/HapticPlayer.swift` (excluded from `Package.swift`) mapping the same 7 semantic cues to `CHHapticPattern` / `UIImpactFeedbackGenerator`.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `bash android/tests/run.sh`.
- **Physical device feel test (REDMAGIC 9 + Fold7):** Confirm unlock detent, shutter click, left vs. right turn cues feel clearly distinguishable without looking at the screen, and turning **Haptic feedback** off silences all cues immediately.
- **Battery/thermal check:** Verify continuous audio-to-haptics (when enabled) stays cool and drops cleanly to idle between spoken lines.

## 7. Non-Goals & Rollback
- **Non-goals:** Continuous game-wide subwoofer mirroring on the PC (covered by SimHub via **P5** telemetry instead), forcing vibrations when user disables haptics or enables DND.
- **Rollback:** Disable **Haptic feedback** (or **Audio haptics**) in Setup / Control Centre.
