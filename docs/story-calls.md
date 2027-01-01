# Story calls on a paired phone

This feature is in the 1.1.0 development builds for PengVIn and the Vodka VISE plugin. It requires the supported 1.0.2.1 title, the native relay and an updated client. It covers incoming story calls. PhoneComms mod calls, the web companion and ordinary cellular calls are separate.

## Answer and listen

1. Pair [Android build 88](../android/calls/README.md) or build and pair the [experimental iPhone client](ios.md). Keep the connection open before the phone rings.
2. Leave **Story calls on phone** enabled on Android. Enable lock-screen alerts for background notifications. On iOS, leave **Story calls on iPhone** on and keep the app in the foreground.
3. Tap **Answer** on the incoming call. The name and photo can arrive a few seconds after the ringtone. An early tap waits for the in-game answer prompt.
4. Hold the phone to your ear or tap **Speaker**. The app plays the scripted dialogue. It does not use your microphone. An attached audio accessory can affect the selected output.
5. **PC audio** gives sound back to the game. Tap **Phone** or **iPhone** to take it back. A second device cannot take the stream from the current listener.

**Decline** and **End** send an input to the game. The game decides when the scene ends. If it ignores a request, the app keeps the current sound and lets you retry.

If there is no working audio route, check that both ends are up to date and try speakerphone. Loss of playback, loss of the connection or expiry of the stream returns dialogue to the game. The host must have observed the incoming call. Starting the host during a conversation cannot establish who is speaking.

## What moves to the phone

- The game identifies a ringtone by its bank, cue and sound handle. A ready phone can silence that specific voice while the in-game phone is stowed and for the confirmed incoming ring. This short initial window gives no permission to answer. A handset state of 15 confirms ringing. State 4 continues the same call into dialogue. A missing or stale observation expires the call.
- The plugin checks the title build and mixer function before enabling the feature. It looks for one new phone conversation, follows its speech objects into the mixer and substitutes silence only for the captured voices. It leaves unrelated sounds on the PC. If identification fails or becomes ambiguous, sound stays in the game. A brief initial sound can precede identification.
- The authenticated WebSocket carries the call ID, revision, phase and available actions. An answer reserves the stream for one connection. Once connected, the receiver acknowledges playback and renews a 1.5-second lease. Release, disconnect and a stalled stream invalidate queued audio. The host checks ownership again before each send.
- Binary `IFCA` frames hold 20 ms of mono 24 kHz signed PCM16. After the four-byte marker come a 32-bit call ID, a 16-bit sequence and 16-bit flags, all little-endian, then 480 samples. Bit 0 indicates signal above the speech threshold. A flag alone cannot prove intelligibility.

## Checking a build

Run `bash scripts/check.sh` for host, relay and Android checks. Follow the [Android device and emulator guide](../android/calls/README.md) and [iPhone setup guide](ios.md) for client playback checks.

For a live check, use a disposable copy of a save before an incoming story call. Keep the game in focus. Answer from the app as soon as it rings, switch outputs during dialogue and tap End well before the final line. Repeat from the original copy for Decline. On PengVIn, setting `IFRUIT_TRACE_CALL_AUDIO=1` for the test run adds voice, input and packet counters to the mod log. A complete incoming call moves from idle (−1) through ringing (15), connected (4) and ending (5). A declined call should skip state 4.

| Test | Observed result |
| --- | --- |
| PengVIn, REDMAGIC 9, separate build 88 preview | Answered the live call. The handset reported earpiece, speakerphone and earpiece again. The host counted 525 packets including 333 above threshold by the last sample, then recorded state 5 and released the End input. The handset cleared the call. |
| PengVIn, paired test receiver | A 95 ms press left the conversation running for its full 15.9 seconds. Holding End at 4.3 seconds cleared it at 5.1 seconds. A separate early Decline ended the ring without a connected state or audio packets. |
| Stock Vodka and VISE, paired test receiver | Answered through the authenticated socket. The final build sent 250 packets, 113 above threshold. Holding End at 4.1 seconds cleared the call at 5.0 seconds. The game showed states 15, 4, 5 and idle. |
| Android 16 emulator, bundled APK | Verified playback acknowledgements, continued playback through a refused End, retry, switching to PC and back, stalled playback, Decline and a second receiver. |
| iPhone client | Portable Swift tests, syntax checks and relay fixtures passed. Xcode and a physical iPhone are still needed for hardware playback and proximity testing. |

## Independent PC output check

On PengVIn, a private stereo ALSA output measured the final game mix while a paired test receiver measured the dialogue stream. Both meters discarded samples after calculating levels in eight frequency bands between 100 Hz and 7 kHz every 10 ms. The test compared the same scene from the same save twice. In the control run, the receiver returned sound to the PC 0.7 seconds after connection, before the first spoken line.

From seconds 1 to 14, the best mean correlation between the dialogue and the PC mix was **0.85 with PC audio selected** and **−0.04 with phone audio selected**. The PC mix still contained sound in 1,298 of 1,300 windows during phone playback. For this comparison, log-compress and standardize each band, then find the highest mean correlation over offsets up to one second in either direction.

Repeating the phone run with the exact Linux library from the preview archive delivered 795 packets in the conversation, 495 above threshold. For the same 13-second interval, that stream correlated at **0.83** with the PC playback control and **0.11** with the simultaneous PC output. The latter output remained nonzero in 1,264 of its 1,282 measured windows.

This checks separation for one specific conversation. Other calls, physical speaker leakage, listening quality and the final Vodka mix still need independent checks.
