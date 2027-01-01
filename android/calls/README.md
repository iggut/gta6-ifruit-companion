# Story calls on Android

Enable **Story calls on phone** in Setup. A host offering call audio can show an incoming call in the app. For notifications and lock-screen controls, enable **Lock screen calls, texts and driving directions** too. Choose **Speaker** before answering if the phone lacks an earpiece. Older hosts retain their existing game-call alerts.

Answer asks Android to verify the selected output before sending the action to the game. A repeated ringing status keeps the request alive while the game opens its answer prompt. During the call, use the speaker button to switch output or **PC audio** to return playback to the computer. **Phone** requests playback again. A second connected device cannot take the lease automatically. A call answered in the game stays on the PC unless you request its audio.

**End** and **Decline** ask the game to end a call. Some missions require dialogue to finish. Android keeps the current audio route and call controls until the game confirms the call ended. If the game keeps the call active, you can try again after the button re-enables. The app never retries automatically.

The receiver accepts mono 24 kHz PCM16 from the owning WebSocket. Each binary frame begins with `IFCA`, a 32-bit call ID, a 16-bit sequence and 16-bit flags in little-endian order. The queue drops old audio after six 20 ms frames. Only new, recent writes to the verified output renew the lease. Route loss, disconnect, stale status and stalled audio stop playback. The earpiece uses the proximity sensor where available.

## App and relay checks

Install Pillow in your Python environment. From the repository root, run the JVM and transport checks and build the development APK. The emulator test uses the actual relay, a private test pairing, synthetic call states and silent PCM. It exercises Answer, Speaker, continued playback after an ignored End request, PC and phone transfer, playback loss, Hang up, Decline and another phone owning a call. See the [Android test prerequisites](../README.md#tests).

```bash
bash android/tests/run.sh
bash android/build.sh
python3 android/tests/story_call_emulator.py
```

The bundled build 88 passed this test on a disposable Android 16 emulator. The virtual speaker kept playing through an ignored End request and the app released its stream when packets stopped. The fixture uses the foreground call bar. See the [live call checks](../../docs/story-calls.md#checking-a-build) for the physical REDMAGIC and game runs. Lock-screen actions need a separate live check.

## Receiver check

The isolated output check builds the same `StoryCallOutput` class as the app. Before accepting dialogue it primes with silence and checks playback progress. On Android 16 and later it verifies a single matching built-in output with [AudioRouting.getRoutedDevices](https://developer.android.com/reference/android/media/AudioRouting#getRoutedDevices()). Earlier devices report only the current routed device. It checks the route around each write of at most 20 ms. Switching ends the previous track. The caller must close it on disconnect, route loss or call end. A device can change routes during a write. This check alone cannot guarantee acoustic isolation. No microphone or global volume change is involved.

From the repository root, use Android SDK Platform 36, Build Tools 36 and a JDK. The test-only APK uses a disposable key and no runtime permissions. Use a free test device with no other call active and no existing installation of the test package.

```bash
bash android/calls/tests/build.sh "$PWD/callcheck.apk"
adb -s "$serial" install -t callcheck.apk
adb -s "$serial" shell am instrument -w com.gta6.ifruit.calloutputcheck/com.gta6.ifruit.CallOutputCheck
adb -s "$serial" uninstall com.gta6.ifruit.calloutputcheck
```

On 31 December 2026 the original isolated receiver on Fold7 and REDMAGIC 9 passed earpiece → speaker → earpiece at 24 and 48 kHz. Each step wrote 500 ms of silent PCM. This verifies the Android route, leaving audible playback and game-side isolation untested.

## Game-side checks

See [Story calls](../../docs/story-calls.md) for the supported title, both host integrations, audio ownership and live checks. The shared observer follows an incoming ringtone through the connected state. A separate mixer hook resolves the voices attached to that specific conversation. Decoder channel counts and the overall desktop mix cannot identify those voices.
