# P7 — Rich Haptics & Optional Audio-to-Haptics

**Rank:** 7 of 8 (Medium Impact) · **Effort / Risk:** Low-Medium / Low · **Status:** Implemented on Android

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
| Cue | Physical Feel | API 31+ Primitive Intent | Waveform Fallback |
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
- Strict invariant: Continuous audio-to-haptics is enabled by default and can be disabled separately in Setup. It stays silent when `Config.hapticsEnabled` is `false` or the handset is in system silent mode or Do Not Disturb.

## 4. Android implementation

- `HapticPlayer` caches compositions and checks hardware support per cue on Android 12 and later. Unsupported compositions and Android 10–11 use the waveform, with a timing-only fallback on vibrators that lack amplitude control. Android 11 reports general composition capability without checking individual primitives. [Android haptics API guidance](https://developer.android.com/develop/ui/views/haptics/haptics-apis#check-primitive-support)
- The standby wake gesture and its accessible click use the unlock detent. Camera capture uses the shutter cue from the same guarded path for touch and volume keys. GPS uses the existing junction and arrival detector to play one tactile cue per turn or arrival, independently of spoken directions while the map is open.
- Incoming calls and timed offers use a two-pulse pattern on first arrival. Repeated status updates of the same prompt do not repeat the cue.
- **Vibrate with story call audio** defaults on in Setup for installations without a saved choice. An explicitly saved off setting stays off. The envelope only sees PCM frames accepted for playback on the handset. It issues pulses of up to 24 ms at least 80 ms apart, drops queued pulses across route changes, and stops during silence or when disabled.
- The iOS Core Haptics port is phase 2.

## 5. Verification

- The repository suite and Android APK build passed.
- REDMAGIC 9 and Fold7 recorded all seven distinct effects. A short standby swipe stayed silent, a completed swipe played the detent, and the global haptics switch suppressed test cues.
- During a 20-second local PCM replay, both phones recorded pulses in the three voiced windows, with none during silence or while audio haptics were disabled. Neither system thermal status changed.
- In live PengVIn tests with separate save copies, both phones showed story-call haptics enabled by default. Each answered a real story call on speakerphone and recorded a ringtone pulse and dialogue-driven vibration. Both also recorded a standby detent and a shutter effect in the live camera session. The 57 shared save files and 156 source-checkpoint files matched before and after testing. Live GPS and timed offers, tactile comparison by hand, and sustained battery measurements remain open.

## 6. Non-Goals & Rollback
- **Non-goals:** Continuous game-wide subwoofer mirroring on the PC (covered by SimHub via **P5** telemetry instead), forcing vibrations when user disables haptics or enables DND.
- **Rollback:** Disable **Haptic feedback** (or **Vibrate with story call audio**) in Setup / Control Centre.
