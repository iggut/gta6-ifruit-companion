# iFruit Companion — Android App (v0.6.0)

Pure Java Android app (`minSdk 29`, `targetSdk 34`) built with Android SDK build tools only (no Gradle).

## Live display

The entire `512×1024` game image stays centered at its original aspect ratio. On tall screens, the top and bottom margins follow the colours of the current page. Each side samples a row just inside the bezel and diffuses its colours outward. The handle opens the controls. Gestures starting in the surrounding space are ignored, including camera drags.

When a PengVIn app opens sideways, turn your Android phone to landscape. With auto-rotate enabled, wide pages fill the available width or height and the controls handle moves into the right margin when it fits. Taps and swipes follow the displayed layout. With portrait lock, turn the handset so its top edge points left to read a sideways page. Upright apps and older hosts keep the portrait frame.

If the app supports **Rotate**, turning Android while the page is active also asks the game to turn that app. Opening the app, resuming, resizing a window, using split screen or turning with the controls sheet open leaves it alone. Turning during a drag cancels the gesture. Use **Rotate** in the sheet to switch the app explicitly, including with portrait lock. The game's own controls still work.

## Messages while using iFruit

On PengVIn, supported phone notifications can appear in the unused space above or beside the live picture. If the picture fills the display, the controls handle shows a short preview. Tap the handle to read more above the controls while the message is current. The game image and touch targets stay in place.

Previews stay off the camera, protected screens and menus that are still loading. The same expiry time follows a message from the live screen to standby. A repeated status update never plays an alert sound.

## Standby

After you put iFruit away, leave the Android app open to see brief message previews and incoming call alerts from PengVIn. Texts can also appear on **Waiting for the game…** before you open iFruit for the first time. Tap an ordinary preview to dismiss it on Android. The message stays unread or the call keeps ringing in the game. On standby, tap the wallpaper to wake iFruit.

**Answer** and **Decline** appear for an incoming call when a supported VISE PhoneComms script confirms it owns the call. After you or the player answers, **End call** replaces both buttons. While these buttons are visible, tapping the wallpaper leaves the call on screen. The game handles the conversation and its audio.

If the call arrives while you are using the native iFruit screen, a compatible PengVIn host can switch Android to the call screen. Android pauses video and leaves the in-game phone alone. If the host confirms that the call ended and iFruit is still open, the video resumes automatically. Calls taken from standby stay on standby. If the wallpaper remains, tap it to resume. This requires a single viewer. The camera and other mods' own phone screens keep their controls.

During ringing or a connected call, a text preview appears below the buttons when it fits. Tap the preview to dismiss it locally. The call buttons stay in place. On a short screen, the text can appear after the call if the preview is still current.

Some mods also send timed requests. Read the message, scroll longer text and tap **Accept**, **Later** or **Decline**. Only the buttons send a reply. Tap the wallpaper to open iFruit normally. Calls take priority and a request can return if the mod still offers it after the call.

When PengVIn detects both a game ringtone and the matching phone state, the card reads **iFruit · Ringing…**. This preview lasts up to ten seconds and carries no caller information. PhoneComms can show a named caller when the mod explicitly identifies an incoming call.

On a compatible host the standby screen keeps only an authenticated WebSocket open. It receives status updates without requesting video or keeping the screen awake. Leaving the app or entering Setup closes it and clears the preview. No system notifications or notification history are created. Older hosts and legacy query pairing keep the original offline standby screen.

On a paired host that supports previews, the same connection carries alerts through wake and stow. An interrupted preview can return quietly after reconnecting until its original deadline. Tapping to dismiss keeps it hidden.

## Phone sounds

Compatible hosts send live navigation, message and call events. Android plays [short original effects](phone_sounds.py) locally using media volume. Texts and incoming calls can sound together, including on standby. Ending a call stops its ring and lets the text chime finish. Silent mode, vibrate mode, muted media and leaving the app silence the effects. Reconnecting never replays a notification from the status screen.

With iFruit open, supported mods can play short outgoing ringback, pickup and hangup sounds. Android gives these effects a separate playback stream so that a tap or a message can sound at the same time. Outgoing effects stop when you put iFruit away.

To mute just the companion, turn off **Phone sounds** in Setup and tap **Save and connect**. Haptic feedback has its own setting. Game audio on the PC stays unchanged.

## Pairing and controls

Scan the QR shown on your PC at game startup. Install the APK from the setup page, confirm the Android installation, then return to the tab and select **Open & pair**. Verify the private address before tapping **Pair this phone**. Scanning, previewing and downloading never redeem a code. A five-minute code can pair one client. Request a new one on the PC at [desktop setup](http://127.0.0.1:18767/) to retry.

For manual setup, enter the PC address, token and PIN. Pairing links and ADB extras fill out the same form. Review the host, then tap **Save and connect**. The app checks the connection before it replaces a saved pairing. Back returns to a previous pairing. Display changes retain a pending draft in memory.

The app sends credentials in the Authorization header for status, MJPEG, commands and WebSocket upgrades. For an older, query-only server, explicitly select **Legacy FruitBowl only** in Setup. This puts credentials into request URLs and disables WebSocket. Use a trusted private network in either mode. Plain HTTP does not encrypt headers.

- In direct touch mode, tap and drag on the live image. Use the sheet’s **X** button for actions.
- On the upright PengVIn home screen, swipe up to reveal the next row or down to go back. You can also use the arrows below the grid. Tap an icon to open it.
- In a supported VISE menu, tap the visible item, swipe vertically to scroll, or swipe sideways for navigation or adjustments. Use Android Back or tap with two fingers to go back. The sheet hides X, Y and Stow until normal controls return.
- On paged menus such as **Apps**, **TRAP** and multi-tab **ViceGarage** lists, open the sheet for **Previous** and **Next**. Swipe from the middle of the page and lift to change one page, or return to the starting point before lifting to cancel. The sheet shows the swipe direction for the way you hold the phone.
- **Loading…** means the next page is still opening. Early taps are discarded. **Loading… · Back** means you can already go back, even during a splash or submenu transition. When the label disappears, the page is ready. If it changes to **View only**, use the game controls for that page.
- In Palmshift, tap a vehicle to see its details. In VI-Stance, tap a preset to apply it or hold for at least 0.8 seconds to save. In Sunshine, a tap chooses the highlighted item anywhere on the screen. Check the highlight first.
- In a PengVIn phone app with directional controls, swipe to move the highlight and tap anywhere on the image to select the highlighted item. Back and Select remain available in the controls sheet.
- A compatible PengVIn app can offer **X**, **Y**, **Wheel up**, **Wheel down** and **Rotate** in the controls sheet. These commands go only to the app on the current page. The sheet hides controls the app does not offer.
- A **View only** label means the game is displaying a custom page without a compatible input path. Use its in-game controls to close it.
- In controller mode, drag to move, long-press to send **X**, and optionally invert vertical swipes in Setup.
- Tap with two fingers or use Android Back to go back. The handle opens buttons, stream presets, Setup and Stow.
- In the camera view, drag or enable gyro to aim. Pinch or use the zoom buttons. A stream stall suspends aiming and hides camera controls until fresh frames arrive.

The client keeps a single HTTP poll schedule, normally 500 ms after a response or two seconds with a connected WebSocket. An interrupted write can have an uncertain outcome. Check the game before repeating the action. Install the matching desktop changes for cancellation without a tap and for command rejection messages.

## Build

```sh
JAVA_HOME=/path/to/jdk17 ANDROID_HOME=/path/to/android-sdk ./android/build.sh
```

Override signing keystore with `KEYSTORE=/path/to/debug.keystore ./android/build.sh` if updating an existing local install with a different debug cert.

## Tests

The disposable emulator test needs Go 1.23+ and `zbarimg` for QR decoding. It runs the native helper on loopback and pairs through a forwarded port.

```sh
./android/tests/run.sh
```

Runs the JVM unit tests, including phone sound validation and the local-socket transport tests. Run `python3 android/phone_sounds.py --check` to verify the bundled effects against their generator.

For a display regression check, switch between a dark home screen and a light page while streaming. At 1080×2520 the picture should occupy rows 180 through 2339. Each margin should blend into the adjacent image and update with the page. Tap the center and check for normalized coordinates (0.5, 0.5). Drag from the picture into the top margin and verify one release. A new drag starting there should send no input. At 1080×2160 neither margin should appear.

For the full automated checks with an isolated Android 16 emulator, run from the repository root.

```sh
KEYSTORE=/path/to/existing/debug.keystore PYTHON=/path/to/python3 ./scripts/check.sh --emulator
```

This rebuilds the APK. Use a Python installation with Pillow, Node.js 18+, Rust with Clippy and rustfmt, a JDK and the Android SDK with command-line tools, platform-tools, Emulator and `system-images;android-36;default;x86_64`. The test starts a temporary AVD and checks its identity before installing anything. Set `IFRUIT_EMULATOR_PORT` if port 5576 is occupied. The MJPEG fixture uses repository screenshots and loopback requests. Append `--vodka /path/to/disposable-checkout` for the optional Windows cross-check, which stages files in that checkout.

By default the test checks the relay download and installs the freshly built APK. Set `IFRUIT_TEST_BUNDLED_APK=1` to install the APK downloaded from the native relay. The test decodes a real QR image and uses Android’s browser intent to reach the app.

The emulator checks sound events with host audio disabled. It briefly enables the `iFruitAudio` debug tag and counts successful SoundPool starts for the app process. Only the type of effect is logged. Use a real phone to judge volume and timing.

To check captures from both games, set `IFRUIT_REPLAY_DIR` to a directory containing six 512×1024 JPEGs. Use `pengvin-buckme.jpg`, `pengvin-news.jpg`, `pengvin-comments.jpg` and the corresponding three `vodka-` names. Use frames with a visible card, article and comments. The emulator test streams each frame through the native relay and compares the page body on Android against that frame. Separately check that the original frames contain content, since a blank source would also match a blank screen.

Set `IFRUIT_SCREENSHOTS` to a directory to save PNG captures of the test app’s setup, tall home screen, control sheet, wide layout and waiting state. Only the temporary emulator and dummy pairing are used.

## Install and prefill via ADB

```sh
adb install -r android/iFruitCompanion.apk
adb shell am start -n com.gta6.ifruit/.MainActivity \
  --es host "http://<YOUR_TAILSCALE_OR_LAN_IP>:8768" --es token <token> --es pin <pin>
```

Review the proposed address on the phone and tap **Save and connect**. Values supplied on the command line may appear in shell history.
