# Physical pan verification

From the repository root run `python3 android/arcore/tests/run.py` with a JDK and the Android 35 SDK. The script uses temporary files only. It needs neither Gradle nor a connected device.

The test substitutes a scripted camera and a manually drained UI queue for Android and ARCore imports in temporary copies. It compiles the real tracker, the pan callback extracted from MainActivity, and the production route gate and look serializer. It checks the callback at the input queue boundary. It does not send commands or test network delivery.

- With the default hold control, two seconds of simulated drift must send nothing. The first pose of each press sets the reference. A 3 cm/s move while held must reach the camera callback. Release, cancellation and a second pointer must drop pending motion. Frozen frames must still end tracking while idle.
- A 4 cm right, 3 cm up sample at 33 ms must send positive X and negative Y for the displayed route. Locking the horizon must preserve X and suppress Y. Moving in depth alone must produce no pan.
- Pausing and reacquiring before UI delivery, stopping, losing focus, resizing, stowing or replacing the route must suppress stale motion. Reopening while the old camera update is blocked must wait for teardown.
- After a 350 ms delivery stall with adjacent sensor timestamps, discard the old position and smoothing remainder. The first fresh pose must be silent and the next deliberate move must pan. Duplicate timestamps at 199 ms and 200 ms check the transition to **AR paused**.
- Duplicate or backward frame times cannot provide new motion. Fifteen seconds without a fresh pose must end tracking when the frame pump next returns.
- If tracking stays active through a sudden 90 cm depth correction or a 231 ms camera timestamp gap, discard queued pans and accept the next deliberate move. Run both cases in hands-free and hold mode.

## Check handset support without opening the camera

On a test phone without the preview installed, run these commands from the repository root. Replace `SERIAL` with the device serial from `adb devices`.

```sh
gradle --no-daemon -p android/arcore assembleDebug assembleDebugAndroidTest
bash android/arcore/tests/support.sh SERIAL
```

The script installs the debug preview and its test package temporarily. It checks that the AR application loaded, queries ARCore availability and verifies camera permission is denied before and after the query. It never requests camera permission, starts tracking or changes the AR service installation. It refuses to replace an existing preview and removes its test packages on exit.

With preview build 84 and Google Play Services for AR 1.58.263130293, both the Fold7 (SM-F966W) and REDMAGIC 9 (NX769J) reported `SUPPORTED_INSTALLED`. The movement checks below remain open.

## Repeat on each runner

Use the [preview opt-in steps](../README.md#opt-in) with a separate secure pairing. Verify Android identifies **iFruit AR preview** as the app requesting camera access. Deny once and check the game camera still works. After granting access, confirm tracking waits for a fresh opt-in. Use a clear, textured scene with no people or sensitive details.

1. Stand still in the game and face a fixed landmark. Turn gyro off to isolate translation. Start physical pan and wait for **AR physical pan**. Move the phone with the button released and check the landmark stays still. Press **Hold to pan** and verify there is no jump. While holding, move the phone 20 cm right, then back, without rotating it. The landmark should travel left, then right. Compare vertical travel with horizon lock off and on. Forward motion alone should leave zoom unchanged.
2. With gyro enabled, repeat a slow pan at each preset. Check that locking tilt still permits a deliberate vertical touch drag. Compare the final framing after the filters settle.
3. Cover the rear lens until tracking pauses. Uncover it and hold the phone still. Check for a jump on reacquisition. Repeat with a longer loss and confirm tracking ends.
4. Test Stop, leaving the camera, changing apps and opening another panel separately. Check the camera privacy indicator clears and focusing the app again does not silently restart tracking. A fast stop and restart must never open two camera sessions.

Record the runner, handset, build, chosen controls and pass or fail for each step. A verified APK or a simulated pose sequence cannot establish physical tracking, gesture direction on a rotated display, or privacy indicator behavior.
