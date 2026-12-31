# Story call audio experiment

The goal is to answer on one paired Android device, hear the scripted caller and player character through its earpiece or speaker, and leave unrelated sounds on the PC. The ordinary APK still asks players to answer story calls in game. This directory builds separately. It does not change the game, grant control over a call or enable audio forwarding.

## Receiver check

`StoryCallOutput` uses an Android 36+ playback track and mono 16-bit PCM. Before accepting dialogue it primes with silence, checks playback progress and verifies a single matching built-in output with [AudioRouting.getRoutedDevices](https://developer.android.com/reference/android/media/AudioRouting#getRoutedDevices()). It checks the route around each write of at most 20 ms. Switching ends the previous track. The caller must close it on disconnect, route loss or call end. A device can change routes during a write. This check alone cannot guarantee acoustic isolation. No microphone or global volume change is involved.

From the repository root, use Android SDK Platform 36, Build Tools 36 and a JDK. The test-only APK uses a disposable key and no runtime permissions. Use a free test device with no other call active and no existing installation of the test package.

```bash
bash android/calls/tests/build.sh "$PWD/callcheck.apk"
adb -s "$serial" install -t callcheck.apk
adb -s "$serial" shell am instrument -w com.gta6.ifruit.calloutputcheck/com.gta6.ifruit.CallOutputCheck
adb -s "$serial" uninstall com.gta6.ifruit.calloutputcheck
```

On 31 December 2026 the Fold7 and REDMAGIC 9 both passed earpiece → speaker → earpiece at 24 and 48 kHz. Each step wrote 500 ms of silent PCM. This verifies the Android route, leaving audible playback and game-side isolation untested.

## Game-side requirements

The existing ringtone and contact observer identifies an incoming call. It supplies no dialogue channel. In the local PengVIn host, the APU callback receives a decoder stream number, channel count, PCM and frame count. The SDK parameter names suggest rate and sample count, but the host forwards the stream ID and frames. Treating that first integer as a sample rate would be wrong. The callback supplies no call or actor identity. No equivalent isolated feed has been verified for stock Vodka.

A game-side implementation must associate both voices with the current call before excluding those voices from the local mix. Never select all mono streams, forward desktop sound or mute the entire game. Require a confirmed incoming call, an active audio route and one paired receiver before offering Answer. Verify the two voices and the continuing ambient sound independently on each runner.

## Incoming call continuity

On PengVIn and stock Vodka, start from a disposable pre-call save, sleep until morning and wait for Lucia's incoming call. Observe the player ped's mobile state alongside Companion status. Answer in game and let the conversation finish. On both runners the observed sequence was idle (-1), ringing (15), connected (4), ending (5), idle (-1). Scripted conversation flags also appeared outside the call. They cannot identify the audio to divert.

The shared observer now follows a verified incoming ring into state 4. Check that the ringing-only `game_call` disappears and `story_call` reports the same ID, phase `connected` and a freshness limit in `remaining_ms`. Discard expired status. A missing state, an intervening unrecognized sample or a gap of three seconds invalidates continuity. A call already in progress when monitoring starts has no verified ring. This status grants no input or audio permissions.

The sequence above was measured in game before adding the connected field. The field itself has Rust test coverage. Confirm it against a live status stream on both runners before using it to control audio.
