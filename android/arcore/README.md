# Physical pan preview

This optional Android project adds physical panning to [Camera Pro](../../docs/camera-framing.md). Install it next to the standard app as **iFruit AR preview**. It uses its own app storage and pairing. The standard APK excludes the AR SDK and never requests camera access.

## Build locally

Use JDK 17, Gradle 8.10.2 and Android SDK Platform 35. The debug build resolves Google's [ARCore Android SDK](https://developers.google.com/ar/develop/java/enable-arcore) 1.58.0 from Google Maven. Review Google's [ARCore terms](https://developers.google.com/ar/develop/terms) and [privacy requirements](https://developers.google.com/ar/develop/privacy-requirements) before building or sharing a variant. No ARCore binary is included in this source tree.

Run from the repository root.

```sh
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/sdk}"
gradle --no-daemon -p android/arcore assembleDebug
```

The output is `android/arcore/build/outputs/apk/debug/CompanionArPreview-debug.apk`. This debug build uses application ID `com.gta6.ifruit.arpreview`. Keep it for your own testing. Use the standard app for daily play.

## Opt in

1. On a [supported device](https://developers.google.com/ar/devices), install the preview. Pair it with a fresh secure code. If Android presents a choice of apps, select **iFruit AR preview**.
2. In the in-game Camera, open the gear by **Gyro**, read the disclosure, tick **Use rear camera for physical pan this session** and tap **OK**. The preview checks support and Google Play Services for AR. After any installation prompt or camera permission request, open Camera Pro and opt in again.
3. Stay in a clear area with room to lean. Face a textured, well-lit stationary surface and move the phone slowly until **AR physical pan** appears. For an isolated test, turn **Gyro** off before enabling physical pan.
4. The default **Only pan while holding the button** keeps AR aim still between takes. Hold **Hold to pan** to begin a move. Release it to reposition the phone, then press again to start from the new position. Releasing mutes AR input. The rear camera stays active until you stop tracking. Gyro and touch remain independent. For hands-free use, clear the checkbox when opting in. Tracking drift can affect hands-free pans and movement while holding the button.
5. Keep the screen facing you. Hold the button during these checks if you left the default enabled. Move the phone to your right by about 20 cm without rotating it. Check for a rightward pan, then return to the starting point. Try the vertical axis with Horizon lock off, then on. A forward movement should not trigger zoom.
6. Tap **Stop** on the AR indicator to end tracking. Check that the Android camera indicator clears. Losing focus, opening another panel that takes focus, changing camera routes and closing the viewfinder also end this opt-in. Check the privacy indicator after switching apps. To remove the preview, forget or revoke its separate pairing and uninstall **iFruit AR preview**.

## Scope and checks

Only the rear camera's display-relative translation from [ARCore poses](https://developers.google.com/ar/reference/java/com/google/ar/core/Camera) contributes to a pan. Companion neither displays the physical camera image nor sends it to the desktop. The game receives ordinary relative aim commands through the existing camera route. Google Play Services for AR processes sensor data on the device under Google's own policies. This project does not enable Cloud Anchors or Geospatial tracking.

A 20 cm movement gives about the same input as a 0.1 radian gyro turn at the selected sensitivity. An anchor keeps adjacent pose measurements in one local coordinate system. A small neutral zone filters tremor and decays sub-deadband drift (`exp(-seconds / 0.5)`) so slow residual bias never builds past the threshold. If fresh poses stop for 200 ms, the next camera update resets the reference. The first fresh pose sets the new starting point without moving the game camera. A large pose correction or camera timestamp gap also drops movement waiting for the display. Losing tracking clears deferred movement, and a prolonged loss stops the session. Rotation still uses the regular gyro if enabled. Touch drag and pinch remain available independently. The game controls camera position, roll and zoom steps.

Run the motion tests from this directory with only a JDK.

```sh
out=$(mktemp -d)
javac --release 11 -d "$out" src/debug/java/com/gta6/ifruit/ArMotion.java tests/ArMotionTest.java
java -cp "$out" com.gta6.ifruit.ArMotionTest
```

The tests cover displacement, deadband, sub-deadband drift decay, sensor gaps, invalid input and tracking resets. The debug APK has been compiled and its manifest and signature checked. See the [virtual camera results](../../docs/live-110.md#arcore-virtual-camera) for permission, movement and shutdown checks. The emulator continued to send pan input at rest. The [handset support check](tests/README.md#check-handset-support-without-opening-the-camera) passed on Fold7 and REDMAGIC 9 on build 85 and again on REDMAGIC 9 on build 86 with camera access denied (Fold7 was left untouched during the build 86 pass). Physical drift, gesture direction and the service installation flow still need checks on a supported handset.
