# iFruit Companion — Android App (v1.1.1)

Build 93 pauses background map collection on PengVIn when the PC runs low on memory. If you see a [low-memory warning](../docs/interactive-gps.md#if-the-game-stays-dark-after-leaving-the-map), close unused PC apps before leaving the game map. A second press within six seconds exits anyway.

Build 92 adds [Full map](../docs/interactive-gps.md#full-map-on-pengvin) under **Navigation → Map layers**. With the matching PengVIn host, open the game map once, zoom out and pan north to south. The PC keeps the terrain and roads for future sessions without driving through every area.

Build 91 keeps the open map following the player when getting into or out of a vehicle, with or without a waypoint. When the game blocks phone input, the map remains read-only. If position updates stop, the map labels the last known position for up to six seconds and mutes guidance until the next fresh fix.

At wide zoom, the map shows the available roads while terrain loads. Areas without terrain data use a light grid. Install the matching host for continuous navigation, transparent map tiles and [Camera Pro frame recovery](../docs/camera-pro.md).

[Build 89 standby and Camera Pro](../docs/standby-89.md) · Tap **Navigation** to plan a route while the in-game phone is stowed. The GPS shortcut stays in the dock even while disconnected. Slide to unlock or tap the wallpaper to wake iFruit. On a portrait stream with frame routing, the lock screen waits 320 ms for the wallpaper to settle, or up to 850 ms if the temporary grey background remains. It respects the Android animation setting.

Pure Java Android app (`minSdk 29`, `targetSdk 34`) built with Android SDK build tools only (no Gradle).

## Share Android with the in-game phone

1. Install the Android app included with your desktop build. Open **Android** on the in-game phone. The tile needs PengVIn's phone app API (ABI 1.7 or later) or stock Vodka with the VISE GameUI plugin. The legacy Vodka source kit and browser client can still view the game phone.
2. Press **Select** again on the controller or keyboard. Scan the QR with a scanner that can open `ifruit://` links. Check the PC address and tap **Pair this phone**. The QR works once for 60 seconds. Alternatively use **Pair Android securely** on the PC setup page. Existing web pairings use a separate code.
3. Keep **Android** open in-game. Tap **Share to game** in the app. Allow notifications for the Stop action. Choose one app in Android's sharing prompt when available. Earlier Android versions may offer only the entire display, including notifications. The in-game display is visible to anyone watching or recording the game.
4. Control the app on Android. Press **Back** in the game or tap **Stop** in Android's notification to end sharing. Locking the phone, hiding a shared app, or losing the connection also ends it. A dropped connection can leave the last frame on the tile for up to three seconds. Each session requires fresh Android consent and ends after 30 minutes.

**Use hardware H.264 for motion** is on by default in **Share to game**. Sharing starts with JPEG. When the picture changes continuously, a compatible Android device switches to its hardware AVC encoder. Supported phones [scale the projection on the GPU](../docs/gpu-video.md) and feed the encoder without copying each moving frame into a bitmap. The encoder [adapts bitrate and keyframe size](../docs/rate-video.md) when delivery slows or keyframes grow large. After a pause, the app sends a final JPEG and releases the encoder. Clear the checkbox to keep JPEG throughout a session, especially when responsiveness matters more than bandwidth. The app remembers this setting. See [camera replay latency](../docs/camera-latency.md) and the [in-game Wi-Fi measurements](../docs/bidirectional-mirroring.md#direct-wi-fi-tests).

In **Share to game**, enable hardware H.264 to choose a transport. **Auto** tries encrypted UDP for motion and switches to TLS over TCP after sustained feedback gaps or repeated keyframe requests. It retries after 30 seconds, then 60 and at most 120 seconds between attempts. **Prefer encrypted UDP** keeps trying to recover on UDP until a hard failure, then stays on TCP for that share. **TCP only** skips UDP entirely. New installs use Auto. If an earlier version saved the UDP checkbox, checked maps to Prefer and unchecked to TCP only. Stills, pairing, control and heartbeats always use pinned TLS. UDP and TCP use the same port number. See the [policy and in-game measurements](../docs/adaptive-video.md).

The game-managed relay uses **9768** for encrypted Android by default. TCP carries pairing and streaming. UDP is optional for video. Allow access only on a trusted network. In [desktop setup](http://127.0.0.1:18767/), open **Android connection help** to change the secure port or **Browser and download connection help** to move the web page and APK download. Use different free ports from 1024 through 65535. Changing the web port disconnects web clients and leaves secure Android on its own port. Firewall rules stay unchanged.

A manual relay defaults to its launch port plus 1000 for Android. Set `IFRUIT_ANDROID_PORT` before launch to override the secure port. Check the Android address in desktop setup and pair again after changing it. The QR binds the connection to the relay certificate. If the certificate or address changes, request a fresh QR. The legacy web installation page and HTTP relay remain available for compatibility. They cannot start screen sharing.

### Measure a sharing session

Tap **Stream details** on the sharing screen for a snapshot. Switching back to iFruit can end single-app sharing when Android hides the selected app. After sharing, open **Share to game → Last stream** to review the report without starting another capture. It is kept only in this app process until another share starts or the pairing is saved or removed.

- **Last picture** identifies the most recent upload. After motion stops, the final still can be JPEG even if video used H.264.
- **UDP packets sent after a brief wait** counts packets the phone sent after the socket temporarily accepted no data. A brief wait can keep motion on UDP.
- **UDP to TCP switches** counts changes away from an active UDP stream. **Last reason** describes the most recent switch. A full send queue means the phone ran out of time to submit the packet. This alone cannot identify a router fault. If switches recur, try **TCP only** on the same moving scene and compare both visible pauses and feedback. These rows appear only when the corresponding events occur.
- **H.264 encoder** measures the local encoder call, including input submission and waiting for encoded output.
- **Relay feedback** measures the time from starting the upload until the sender reads the relay's acceptance. The sender can check replies on the next capture, so this includes polling and queueing. It cannot measure when the game displays a picture. Refresh replies, missing replies and heartbeats do not contribute acceptance samples.
- **Average payload** divides the bytes of completed picture uploads by elapsed session time from the first upload, including static periods. It excludes headers, control messages and encryption overhead. The rate appears after one second.
- **Whole phone battery** appears after sharing stops. Unplug before sharing, stay on battery and share for at least a minute. Some phones need several minutes for the counter to change enough. The reading covers the entire phone, including screen brightness, other apps and the connection. It starts at capture setup, before the first upload.
- **mWh** measures the drop in remaining energy. **mAh** measures the drop in remaining charge when the energy gauge cannot provide a usable reading. Compare the same unit on the same phone over similar durations. Avoid converting charge to energy from a single voltage reading, particularly on multi-cell devices.

If you see **Too few battery changes**, a flat reading can mean the gauge updates in batches. Try a longer share on battery. To compare settings, keep the phone, screen, brightness, network, clip and duration the same. Repeat each setting. A single large drop can include earlier activity. See the [two-phone playback comparison](../docs/playback-charge.md) for an example.

The **Session** line for each transport shows how many timed acceptances took longer than 250 ms and the longest wait. It includes delays from the beginning of the share, even after the recent samples have rolled over. Unanswered uploads have no measured delay.

**Game response gaps · UDP** appears when the desktop and phone both support it. Compare it with **Relay feedback**. A long feedback wait can occur while the game keeps accepting pictures. A long game response gap means there was a pause between successful game replies. The report shows the capture and relay input intervals for that same pair, plus how long the second picture spent on the desktop through the game reply. These numbers overlap. Avoid adding them together.

If a moving picture stutters, check whether the capture interval was already long. If capture stayed regular but relay input slowed down, try **TCP only** on the same scene. If assembly to game reply took most of the time, check desktop load. The [delivery measurements](../docs/delivery.md) explain what missing replies, static screens and dropped frames can hide. Neither clock shows when a picture reached your display.

The report separates JPEG, TLS video and encrypted UDP video. Counts cover the session. Median and p95 use up to the latest 256 samples per measurement. The report stores no pixels, text, server addresses or pairing secrets.

## Live display

The control sheet labels recent HTTP request time separately from the WebSocket connection indicator. This includes request processing and waiting for the reply. It expires after five seconds, and a new viewing session starts without a timing.

The entire `512×1024` game image stays centered at its original aspect ratio. On tall screens, the top and bottom margins follow the colours of the current page. Each side samples a row just inside the bezel and diffuses its colours outward. The handle opens the controls. Gestures starting in the surrounding space are ignored, including camera drags.

When a PengVIn app opens sideways, turn your Android phone to landscape. With auto-rotate enabled, wide pages fill the available width or height and the controls handle moves into the right margin when it fits. Taps and swipes follow the displayed layout. With portrait lock, turn the handset so its top edge points left to read a sideways page. Upright apps and older hosts keep the portrait frame.

If the app supports **Rotate**, turning Android while the page is active also asks the game to turn that app. Opening the app, resuming, resizing a window, using split screen or turning with the controls sheet open leaves it alone. Turning during a drag cancels the gesture. Use **Rotate** in the sheet to switch the app explicitly, including with portrait lock. The game's own controls still work.

## Follow the game and use the volume buttons

These optional settings work with PengVIn and Vodka. Turn them on in **Setup** and tap **Save and connect**.

- **Follow the in-game phone from standby**. Stow iFruit and leave the Android app open on **Slide to unlock**. Open the phone with the controller or keyboard to bring the picture back on Android. Close it in the game to return to standby. If you leave Android during a session opened by the game, the game phone stays open. Use **Stow** to put it away from Android. The app waits for a fresh opening after reconnecting. It leaves other active viewers and calls alone. This requires the normal authenticated WebSocket connection. Android can still sleep on standby.
- **Use volume buttons for photos**. Press either volume button in the live camera to take a picture. Holding it takes one photo. Wait until **Save** and **Retake** disappear before taking another photo. Outside the camera, the buttons control Android volume.
- **Use volume down for video instead**. Press Volume Down to start or stop a silent game clip. With both settings on, Volume Up takes a photo. Starting with build 68, Volume Down can still stop the clip while **Save** and **Retake** are visible. If Android interrupts a recording, open **Setup → Recover interrupted recording** to save or discard the draft. See [Camera Pro](../docs/camera-pro.md) for recording, playback and recovery.
- **Last clip**. Drag the [playback slider](../docs/camera-review-54.md) to review a shot. For new clips with a frame interval over 250 ms, **Review gap** plays the lead-in to the longest one.
- **Also save a copy from the PC**. Pair securely and stop within 30 seconds. With build 35 on both ends you can select **Extend PC copies to 60 seconds**. Stay in the camera after pressing Stop. The PC can supply pictures missing from the live stream. Build 36 can finish downloading through a brief loss of camera controls. [Build 55](../docs/camera-resume.md) can resume an interrupted PC copy once while the live camera stays connected. [Build 56](../docs/camera-progress.md) shows how long you have left to stop, how much of the copy arrived and when Android is saving it. Both videos are saved to the phone. In build 43, open **Last clip** to [compare both timelines](../docs/camera-review.md) and play either video. In build 65, [choose a phone gap](../docs/camera-match.md) and play the same moment in either video. The two times reflect their different start points. See [PC copy](../docs/camera-pro.md#save-a-second-video-from-the-pc) for limits.

These options start off. The phone image still travels from the game to Android. See [reverse display feasibility](../docs/bidirectional-mirroring.md) for the separate Android screen-sharing design.

Build 57 also supports [lossless packing for live Camera pictures](../docs/camera-pack.md). The native relay can enable it on the PC. Leave it off for normal play. It saved bandwidth in the replay, but long Wi-Fi pauses persisted.

## Item previews

On a supported PengVIn list, tap **Preview** on the bottom handle to see the highlighted item above the controls. The image is read-only. For lists that support browsing, use **Previous** and **Next** below the image to move the highlight one row at a time. The sheet stays open. Close it to see the whole list again. A live message takes priority on the handle. [Garage Lens setup](../pengvin/ifruit-companion/sdk/README.md#garage-lens) requires a separate build.

## Android handset mode

**Driving dashboard on standby** is on by default. Keep iFruit open with the game phone stowed. Speed and turns use the foreground connection, even if notification access is denied. See [driving and navigation](../docs/driving.md).

For background alerts, open **Setup**, enable **Lock screen calls, texts and driving directions**, save the pairing and allow notifications. Use the current header-authenticated pairing. Legacy query mode keeps its existing foreground controls. The connected-device notification keeps a status connection open while you switch apps or lock the screen. It never opens the in-game phone or requests a video stream. Tap **Stop** to turn off background alerts. Removing the task also stops the service until you reopen the app.

**Incoming calls can light the display and show the in-game caller and picture over the lock screen.** The phone stays locked. If Setup shows **Allow full-screen game calls**, tap it and enable full-screen alerts for iFruit in Android. Return to Setup and check for **Full-screen access is on** before testing a new call. If access is off, the phone may ring with the screen still dark. Leave it off to use notification cards only. Do Not Disturb, channel importance and device settings can suppress interruptions. When you are already using your phone, Android can show a heads-up card instead.

The call screen closes when the call ends, times out or disconnects. **Silence** stops a game ringtone on this device. For a supported incoming PhoneComms call, use **Answer** or **Decline**. These controls only affect the game. Message cards are private Android notifications and follow the device’s lock-screen privacy settings.

- **Game messages** appear in a private Android notification for each sender name. Expand a card to read earlier replies. iFruit shows up to eight texts across all cards. Dismissing one card clears that sender’s history. Each card expires two minutes after its latest text. The app keeps no separate message archive. Texts respect Android's lock-screen privacy settings and do not request a full-screen wake.
- **Game calls** use the call screen, the caller's texture ID and the player's observed ringtone. With **Story calls on phone** enabled and a compatible host, choose **Answer** or **Decline** in the app. The earpiece is the default. Use **Speaker** to switch output or **PC audio** to return the voices to the computer. If the host lacks call audio support, answer in the game. See [story call setup and checks](calls/README.md).
- **PhoneComms on PengVIn** offers Answer, Decline, Hang up or Cancel while the host confirms a supported call. Scripts can supply a hexadecimal game texture ID in the contact avatar field. A standard incoming script call uses game ringtone 1. Arbitrary script audio paths stay on the PC.
- **Messages** appear while the app is in the background. The native reader skips existing unread history and only forwards supported text labels. The in-app previews and timed responses remain available.
- **Driving** opens a [dashboard on standby](../docs/driving.md) when the player enters a vehicle. Tap **Navigation** or **GPS** to [set a waypoint](../docs/interactive-gps.md). Read the next turn and remaining road distance, or follow the **Direct** bearing when the game has no matching route. Tap the dashboard to switch speed and distance units. **Est.** indicates a speed calculated from recent positions. It clears on exit or loss of status.
- **Camera** uses adaptive gyro smoothing by default. Tap the sliders button to adjust sensitivity. Clear **Stabilize gyro camera** in Setup for the original response. Touch panning remains available.

The plugin reads the player's installed game assets on demand. It supports the retail 1.0.2.1 layouts. If automatic discovery fails, set the launcher environment variable `IFRUIT_GAME_DIR` to the directory containing `audio.rpf` and `data/ttdb/ui/ttdb_ui.ttpf` before starting the game. Only the authenticated current call can request its image or tone. Game art and audio stay out of the packages.

## Contacts and game controls

In All Contacts, a letter moves the highlight. Tap a person separately to see Call and other actions. On a matching read-only frame, **Use game controls** means the game is handling input, even if its picture includes a red hang-up button. Use the controller or keyboard in the game. The optional `game_controls` status flag changes the hint only. It never enables a command. Earlier hosts retain the usual Loading and View only labels.

## Messages while using iFruit

On PengVIn, supported phone notifications can appear in the unused space above or beside the live picture. If the picture fills the display, the controls handle shows a short preview. If a message is cut short, tap the handle while it is visible. The preview expands into the space above the controls and stays clear of the camera cutout. The game image and touch targets stay in place.

Previews stay off the camera, protected screens and menus that are still loading. The same expiry time follows a message from the live screen to standby. A repeated status update never plays an alert sound. A mod can request a preview without vibration, even when the message still chimes. This leaves taps and later alerts unchanged.

## In-app standby with background alerts off

If you pair or open the app while the game map is open, **Waiting for the game…** refers to phone controls. You can still see [speed and navigation](../docs/driving.md) while the game sends fresh vehicle data. Tap the panel to change units. Close the map to finish opening the phone. Stow it in the game to keep using the dashboard.

After you put iFruit away, leave the Android app open to see brief message previews and incoming call alerts from PengVIn. Texts can also appear on **Waiting for the game…** before you open iFruit for the first time. Long messages use the space between the clock and the wake prompt. Tap an ordinary preview to dismiss it on Android. The message stays unread or the call keeps ringing in the game. On standby, tap the wallpaper to wake iFruit.

**Answer** and **Decline** appear for an incoming call when a supported VISE PhoneComms script confirms it owns the call. After you or the player answers, **End call** replaces both buttons. For outgoing PhoneComms calls, tap **Cancel** while dialing or **End call** once connected. The timer follows the game when the host supplies it. While these buttons are visible, tapping the wallpaper leaves the call on screen. The game handles the conversation and its audio.

If the call arrives while you are using the native iFruit screen, a compatible PengVIn host can switch Android to the call screen. Android pauses video and leaves the in-game phone alone. If the host confirms that the call ended and iFruit is still open, the video resumes automatically. Calls taken from standby stay on standby. If the wallpaper remains, tap it to resume. This requires a single viewer. The camera and other mods' own phone screens keep their controls.

During ringing or a connected call, a text preview uses only the space below the buttons. If the call ends before the text expires, the preview expands again. Tap the preview to dismiss it locally. The call buttons stay in place. On a short screen, the text can appear after the call if the preview is still current.

Some mods also send timed requests. Read the message, scroll longer text and tap **Accept**, **Later** or **Decline**. Only the buttons send a reply. Tap the wallpaper to open iFruit normally. Calls take priority and a request can return if the mod still offers it after the call.

When PengVIn detects both a game ringtone and the matching phone state, the standby card can show **iFruit · Ringing…** for up to ten seconds. When the game identifies the caller, the name replaces **iFruit** without a second vibration or a longer timeout. Answer native calls in the game. PhoneComms can show a named caller when the mod explicitly identifies an incoming call.

On a compatible host the standby screen keeps only an authenticated WebSocket open. It receives status updates without requesting video or keeping the screen awake. Leaving the app or entering Setup closes it and clears the preview. With handset alerts disabled, these previews stay in the app. With alerts enabled, the separate background service continues to receive calls, texts and driving updates. Older hosts and legacy query pairing keep the original offline standby screen.

On a paired host that supports previews, the same connection carries alerts through wake and stow. An interrupted preview can return quietly after reconnecting until its original deadline. Tapping to dismiss keeps it hidden.

## Phone sounds

Compatible hosts send live navigation, message and call events. Android plays [short original effects](phone_sounds.py) locally using media volume. Texts and incoming calls can sound together, including on standby. Ending a call stops its ring and lets the text chime finish. Silent mode, vibrate mode, muted media and leaving the app silence the effects. Reconnecting never replays a notification from the status screen.

With iFruit open, supported mods can play short outgoing ringback, pickup and hangup sounds. Android gives these effects a separate playback stream so that a tap or a message can sound at the same time. Outgoing effects stop when you put iFruit away.

With compatible PengVIn and Android builds, the in-game **Help Me** 911 and tow-truck prompts play on this same outgoing stream. The mod’s voice slider sets the level relative to Android media volume. A later line replaces the previous one. Muting the mod or putting iFruit away stops the voice. This does not capture live conversations or desktop audio.

The seven `res/raw/help_*.ogg` recordings are unmodified Ogg Opus files from [keiranross’s Help Me v1.1.0](https://github.com/keiranross/HelpMe), distributed under [GPL-3.0](../LICENSE). The mod credits Piper’s Kristin voice. The original files in `scripts/helpme` are `answer.opus`, `busy.opus`, `bye.opus`, `ems.opus`, `fire.opus`, `police.opus` and `tow.opus`.

To mute just the companion, turn off **Phone sounds** in Setup and tap **Save and connect**. Haptic feedback has its own setting. Game audio on the PC stays unchanged.

## Pairing and controls

For a first install, scan **Install Android app** in [desktop setup](http://127.0.0.1:18767/) and tap **Download Android APK**. After installation, click **Pair Android securely** on the PC and scan the new 60-second QR. If the scanner only displays a link, paste it into the PC address field and tap **Review pairing link**. Check the address and tap **Pair this phone**. You can also [pair from the in-game tile](#share-android-with-the-in-game-phone).

The installation QR opens the download page without issuing credentials. **Pair a browser** creates a five-minute code. Its **Open in Android via web** option uses the web connection and does not enable **Share to game**. Each pairing code works once. See [pairing help](../docs/guide.md#pairing).

For manual setup, enter the PC address, token and PIN. Pairing links and ADB extras fill out the same form. Review the host, then tap **Save and connect**. The app checks the connection before it replaces a saved pairing. Back returns to a previous pairing. Display changes retain a pending draft in memory.

The app sends credentials in the Authorization header for status, MJPEG, commands and WebSocket upgrades. For an older, query-only server, explicitly select **Legacy FruitBowl only** in Setup. This puts credentials into request URLs and disables WebSocket. Use a trusted private network in either mode. Plain HTTP does not encrypt headers.

- In PengVIn Gallery, open **My Photos** and choose a thumbnail. Swipe across the picture to change photos or tap **…** for options. Use Back to return to the grid. Drag back to your starting point before lifting to cancel. See [Gallery controls](../docs/guide.md#controls) for older builds.
- In direct touch mode, tap and drag on the live image. Use the sheet’s **X** button for actions.
- On the upright PengVIn home screen, swipe up to reveal the next row or down to go back. You can also use the arrows below the grid. Tap an icon to open it.
- In a supported VISE menu, tap the visible item, swipe vertically to scroll, or swipe sideways for navigation or adjustments. Use Android Back or tap with two fingers to go back. The sheet hides X, Y and Stow until normal controls return.
- On paged menus such as **Apps**, **TRAP** and multi-tab **ViceGarage** lists, open the sheet for **Previous** and **Next**. Swipe from the middle of the page and lift to change one page, or return to the starting point before lifting to cancel. The sheet shows the swipe direction for the way you hold the phone.
- **Loading…** means the next page is still opening. Early taps are discarded. **Loading… · Back** means you can already go back, even during a splash or submenu transition. When the label disappears, the page is ready. If it changes to **View only**, use the game controls for that page.
- In **Palmshift → Filters → Search**, tap the field above the letter grid for your Android keyboard. **Search** replaces the filter, **Clear** removes it and **Cancel** keeps it. Tap **OK** in Palmshift when finished. The letter grid still works. Incoming texts can appear above the editor without clearing your draft.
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
For the bundled APK, use the existing project keystore via `KEYSTORE`. A fresh worktree can generate a different debug certificate. Run `scripts/check.sh` to verify the bundled signer, version and alignment.

## Tests

After building the APK, run `python3 android/tests/follow.py` from the repository root for a focused emulator test of both status formats through the native relay. It uses the same prerequisites as the full emulator suite.

The disposable emulator test needs Go 1.23+ and `zbarimg` for QR decoding. It runs the native helper on loopback and pairs through a forwarded port.

After building the APK, run `python3 android/tests/gps_integrated_emulator.py` from the repository root to check the navigation pills, local map and list glyphs, and GPS interactions on a disposable emulator.

Run `python3 android/tests/share_emulator.py` from the repository root to check the signed APK bundled in the relay. The test creates a temporary Android 16 emulator, pairs using a secure QR payload and grants single-app capture of a generated test grid twice. The first run connects power briefly during the stream. The second checks that its report replaces the first. It uses a local JPEG receiver and a reverse mapping on the disposable emulator only. To exercise an upgrade, set `IFRUIT_UPGRADE_FROM` to an older APK signed with the same key. The test pairs before upgrading and checks the new app without pairing again. It also [replays a restored QR launch](../docs/compatibility.md#android-reconnect-after-an-update--build-40) and verifies that fresh links still require confirmation. See the [physical tests](../docs/stream-report.md#battery-report-in-build-39) for Wi-Fi checks.

Run `./android/tests/run.sh` for JVM tests including battery calculations, phone sound validation and the local-socket transport tests. Run `python3 android/phone_sounds.py --check` to verify the bundled effects against their generator.

For a display regression check, switch between a dark home screen and a light page while streaming. At 1080×2520 the picture should occupy rows 180 through 2339. Each margin should blend into the adjacent image and update with the page. Tap the center and check for normalized coordinates (0.5, 0.5). Drag from the picture into the top margin and verify one release. A new drag starting there should send no input. At 1080×2160 neither margin should appear.

On PCs with limited free RAM, run disposable emulator tests separately from gameplay. On Linux, the test harness prefers disk-backed user cache storage for temporary emulator images when the system temporary directory uses RAM. Explicit temporary directory settings take precedence.

For the full automated checks with an isolated Android 16 emulator, run from the repository root.

```sh
KEYSTORE=/path/to/existing/debug.keystore PYTHON=/path/to/python3 ./scripts/check.sh --emulator
```

This rebuilds the APK. Use a Python installation with Pillow, Node.js 18+, Rust with Clippy and rustfmt, a JDK and the Android SDK with command-line tools, platform-tools, Emulator and `system-images;android-36;default;x86_64`. The test starts a temporary AVD and checks its identity before installing anything. Set `IFRUIT_EMULATOR_PORT` if port 5576 is occupied. The MJPEG fixture uses repository screenshots and loopback requests. Append `--vodka /path/to/disposable-checkout` for the optional Windows cross-check, which stages files in that checkout.

By default the test checks the relay download and installs the freshly built APK. Set `IFRUIT_TEST_BUNDLED_APK=1` to install the APK downloaded from the native relay. The test decodes a real QR image and uses Android’s browser intent to reach the app.

The emulator checks sound events with host audio disabled. It briefly enables the `iFruitAudio` debug tag and counts successful SoundPool starts for the app process. Only the type of effect is logged. Use a real phone to judge volume and timing.

Run the separate handset regression with the same SDK and Python prerequisites.

```sh
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/handset_emulator.py
```

This starts a fresh Android 16 emulator, verifies its identity and installs the signed APK from the local relay. It drives the virtual gyroscope, measures camera movement with smoothing on and off, then checks three incoming calls over the keyguard. The last two calls have an unread message present. Notification permissions and the swipe lock are set only on that disposable emulator. This check uses synthetic caller details. The [physical test record](../docs/handset-080.md) covers the actual game portrait and ringtone.

To check captures from both games, set `IFRUIT_REPLAY_DIR` to a directory containing six 512×1024 JPEGs. Use `pengvin-buckme.jpg`, `pengvin-news.jpg`, `pengvin-comments.jpg` and the corresponding three `vodka-` names. Use frames with a visible card, article and comments. The emulator test streams each frame through the native relay and compares the page body on Android against that frame. Separately check that the original frames contain content, since a blank source would also match a blank screen.

Set `IFRUIT_SCREENSHOTS` to a directory to save PNG captures of the test app’s setup, tall home screen, control sheet, wide layout and waiting state. Only the temporary emulator and dummy pairing are used.

## Install and prefill via ADB

```sh
adb install -r android/iFruitCompanion.apk
adb shell am start -n com.gta6.ifruit/.MainActivity \
  --es host "http://<YOUR_TAILSCALE_OR_LAN_IP>:8768" --es token <token> --es pin <pin>
```

Review the proposed address on the phone and tap **Save and connect**. Values supplied on the command line may appear in shell history.

### Local navigation and photo controls in 1.1.0

Tap a GPS destination and choose **Save** to assign Home, Garage, Work or one of three favourites on this handset. Saving does not move the game pin. Search for a saved name, a place or “mission” to find available game markers. Select a result and confirm **Set pin**. Map markers and list rows draw bundled original vector icons on the game’s plate colours and shapes without fetching game blip sprites. Following adapts to speed until you zoom manually. Recenter to resume. ETA uses road distance and current speed with a 12 m/s estimate below 3 m/s. It uses the handset clock and does not predict traffic.

In Camera Pro, tap the picture to meter brightness and drag the gold slider. **± EV** freezes a local preview with exposure and Natural, Warm, Cool and Mono controls. **Save copy** writes the adjusted 512 × 512 frame to Pictures/iFruit. **Done** keeps the look in the viewfinder and **Reset** clears it. The game shutter and video recorder still receive the original image. Metering works on the displayed pixels and does not change game focus.

### Photos and standby controls in 1.1.0 (100)

Open Gallery and tap the album name to switch between Snapmatic on the PC and **On iFruit** for JPEGs this installation saved in Pictures/iFruit. Tap a heart to mark a favourite, then use the filter beside the album name. Swipe or double-tap a photo to browse or zoom. Rotate, Crop (centred square), and Mono affect the preview. Reset undoes all three. Save copy keeps the original intact. Edited copies use the decoded preview resolution. Share saves a copy before Android asks where to send it. The wallpaper action always uses the original.

Tap the top-right sliders, pull down from the upper right of standby or hold the clock to open Control Centre. Cycle Clock or Shortcut to personalise standby. Auto restores system-controlled brightness for the app window. Sound, haptic, stabilisation and distance settings are shared with the other iFruit controls. Screen sharing still uses the regular confirmation flow.

### Game apps in build 102

With a paired PengVIn host, open Control Centre on standby and tap **Game apps**. Refresh reads the latest available files, which can lag gameplay or remain after a mod is disabled. Missing or unsupported data is omitted.

* The Contractor shows recorded career totals and the last saved job.
* Real Garages VI lists supported lots with their configured prices. Tap one to preview its first parking bay on a fresh GPS fix. Confirm **Set pin** to change the game's waypoint. A listing does not indicate ownership.
* ViceDrive shows station names and genres. Playback stays in the game.

The read-only host endpoint projects selected fields from local mod files on demand. It does not execute scripts, send stream URLs or write to mod saves.
