# Camera Pro preview

Use the in-game phone camera on your Android handset. The app records the moving game picture. It never opens the handset camera or microphone. The preview saves silent H.264 video at 512 × 512. The available detail and motion depend on the game's viewfinder and stream.

**After you tap Stop**, keep Camera open until the save finishes. Android can spend up to one extra second receiving [pictures from before Stop](camera-phone-stop.md). The recording timer stops immediately. A weak connection or a pause in the game can still leave a gap. For an important shot, try one phone first and review the ending in **Last clip**.

## Make your first clip

1. Install the matching preview plugin, relay and Android app. In **Setup**, pair with your game, keep **Stabilize gyro camera** enabled and tap **Save and connect**.
2. For your first test, step out of any vehicle and open Camera inside iFruit. Hold the handset still to establish the starting angle. Turn the handset to pan or drag across the viewfinder. Tap the gear to adjust sensitivity. Use **Gyro** to pause or resume motion input. Pinch or use **−** and **+** for zoom.
3. Tap **Record**. The app shows **Starting…** while it checks storage and prepares the encoder. After the first frame is submitted, the button turns red and shows **Stop** with elapsed time. Record at least a second. Tap **Stop**, wait for **Saving…** to finish and tap **Last clip**. The built-in player offers pause, play and replay.
4. Find earlier videos in **Movies/iFruit** with your Android files or gallery app. Clips are ordinary shared media on the device and may be included in the device's photo backup settings. The game's photo gallery remains separate. Delete unwanted clips with the files or gallery app.

If you tap **Exit** while recording, give the app time to finish saving. Check **Movies/iFruit** before trying another take. Both the [single tap](camera-exit-recording.md) and [double tap](camera-double-record.md) trials saved a clip on each phone and runner. Some of the earlier Vodka clips had long pauses.

See [gyro controls and build 30 measurements](camera-gyro-30.md) for sensitivity settings and pan response. The [build 51 comparison](camera-motion-51.md) measured steadier shots on PengVIn. The [updated Vodka plugin](camera-response.md) follows slower turns and reduces the jump in speed on faster turns. This also made one Fold7 hold less steady in replay. If you raised sensitivity to get past the old dead zone, try the default first. Leave **Stabilize gyro camera** on to use the handset filter. Switch it off and reconnect for unfiltered rotation. Stabilization cannot remove shake that comes from the game itself or restore missing frames.

PengVIn now uses the same timing model as Vodka for continuous turns. Try a slow turn and a stop at the default sensitivity before adjusting it. See the [pan and hold comparison on both phones](camera-pan.md).

The [Wi-Fi recording comparison](camera-wifi.md) found pauses longer than 250 ms in seven of eight phone clips. If you see pauses, close other viewers and try the same turn again. In [one Wi-Fi replay](camera-path.md), using a single viewer reduced the time spent on old pictures on both phones. For shots you want to keep, consider enabling the extra PC copy before recording.

## Reduce bandwidth for live camera pictures

If your connection has a data limit, the native PC relay has an [optional lossless setting for build 57](camera-pack.md). It can shrink the live pictures while keeping their detail. Leave it off if your priority is smooth movement. The Wi-Fi tests did not show a consistent improvement in pauses.

## Early pacing for one phone

Keep **Follow PC** if turns already look smooth. If a fast turn freezes the viewfinder, try **Early pacing** on that phone. It skips some pictures before the connection slows down. That helped REDMAGIC in [short tests](camera-guard.md). Fold7 results were mixed, and a fast connection can lose detail in motion from the lower frame rate.

1. In the paired Android app, open **Setup → Camera pacing**. **Follow PC** uses the relay default, normally standard. **Standard pacing** waits for a slow write before reducing the rate, even if the PC prefers early pacing.
2. Select a setting and tap **Save and connect** or **Pair this phone** during first setup. You can change it without restarting the game. Each phone remembers its own choice.
3. Open Camera and tap the gear beside **Gyro**. Check **Camera pacing** to see what the PC applied. Record the same turn twice with different settings and compare the longest gap in **Last clip → Details** along with how smoothly the live view follows the turn.

**Off** means the PC has disabled pacing. **Unavailable on this PC** means the relay did not confirm a mode. You can still use the camera. For per-phone control, use secure Android pairing and update both the app and the native relay or the plugin that includes it.

For older apps and phones set to **Follow PC**, you can set the PC default by launching the game or separate relay with `IFRUIT_CAMERA_GUARD=1`. Remove it to restore standard pacing. Restart that process after changing its environment. `IFRUIT_CAMERA_PACING=0` disables both modes for every phone.

## Two phones on the same Wi-Fi

For a take you want to keep, try one viewer first. If two Android phones need the camera at once, the native relay now has an experimental shared bandwidth setting. In [live tests](camera-share-live.md), it reduced long holds on Vodka at the cost of some recorded frames. PengVIn had longer worst pauses on both handsets.

1. Close the game and its relay. In the environment that launches the native relay, set `IFRUIT_CAMERA_SHARE=1`. For an embedded relay set it in the game launcher’s environment. With a separately started relay set it on the relay process. Leave `IFRUIT_CAMERA_PACING` unset.
2. Start the game and connect both phones using **Pair Android securely**. Record a short pan. Compare **Last clip → Details** on each phone.
3. To return to ordinary per-viewer pacing, remove `IFRUIT_CAMERA_SHARE` and restart the game and relay. You can keep the same pairing.

The shared target applies only while multiple secure camera subscriptions on the same route have recently stalled. A single viewer keeps the ordinary target. This setting leaves the Android tile stream, browser viewers and PC copy selection unchanged.

To check whether sharing activated during a test, see [the desktop diagnostics and measured recording gaps](camera-decisions.md). The [paired recording test on Vodka](camera-paired-65.md) shows how a pause can appear in a saved video even when pictures arrive together on the phone.

## Save a second video from the PC

If a moving shot freezes in the saved movie, try **Also save a copy from the PC** in Android **Setup**. The option starts off. It requires [secure Android pairing](guide.md#scan-the-qr), build 34 or newer, a matching native relay and a game that sends timed camera pictures.

1. Enable **Also save a copy from the PC**. For longer shots, also select **Extend PC copies to 60 seconds**. Tap **Save and connect**.
2. Start recording in the game camera. With [build 56](camera-progress.md), the countdown above **Stop** shows how much longer you can record and still get a PC copy. **Phone only** means the original continues recording. Check the limit shown on the phone. The default is 30 seconds. Extending to 60 seconds requires build 35 or newer on both the phone and PC.
3. Tap **Stop** or use the configured volume shortcut before the limit. If you keep recording past it, the phone continues recording. [Build 58](long-recording.md) confirms **Original saved · PC copy limit reached** after saving it. Open **Last clip** to review the original.
4. Stay in the camera while the second copy downloads. **Skip copy** cancels the transfer. [Build 55](camera-resume.md) automatically retries one interrupted download when the live camera connection stays open and the relay supports it. The original is already saved at this stage. Build 56 shows the percentage of complete pictures received. If you see **Reconnecting to PC**, stay in Camera. Wait for the save confirmation before leaving.
5. If both videos save, open **Last clip** and choose **Play phone recording** or **Play PC copy**. Close the player to try the other video. [Build 43](camera-review.md) adds this choice for new recordings. Earlier builds opened the PC copy directly. Find both videos in **Movies/iFruit**. The earlier file is the phone recording. The PC copy can start later and end earlier, so keep the original until you have reviewed both. With [build 38](camera-stop.md) on both devices, the PC can include pictures that were still on their way to your phone when you pressed Stop. This uses the same setting and recording limit.

The PC keeps up to 24 MiB of pictures per recording in memory. Build 35 makes room by keeping fewer pictures in closely spaced sequences. Long, detailed shots may look less smooth. The PC releases an unclaimed recording five seconds after its 30 or 60 second window. The download can take up to another minute and uses the same Wi-Fi connection as the live view. Allow space on your phone for both videos. Neither the microphone nor the handset camera is used.

Changing camera screens, disconnecting, leaving the app, a busy relay or running out of memory or storage can prevent the extra save. If you see **Original saved · PC copy unavailable** or **Original saved · PC copy skipped**, the first video is still available. Build 36 keeps a download running when camera controls briefly disappear on the same screen. Leaving the camera or switching apps can still stop the download. See the [transfer tests](camera-transfers.md). For long recordings, turn the option off. See the [live comparison](camera-source.md) and [longer recording tests](camera-budget.md) for examples.

## Check a recording

Starting with [Android build 54](camera-review-54.md), drag **Playback position** to move through a recording. Pause first to inspect a still picture. If a frame lasts longer than 250 ms, tap **Review gap** to play from up to one second before the longest such interval. The button shows when the interval begins. Close the player to check the other version if you saved a PC copy. Each one has its own timeline.

Open **Last clip**. If two videos appear, compare the length and longest frame interval of each. Play the one you want to inspect, then tap **Details** to pause it and see its timing again. The longest frame interval tells you where to look for a pause. For example, “600 ms at 3.20 s” means the frame shown 3.2 seconds into the clip stayed on screen for 0.6 seconds before the next frame. That adds 350 ms to the total waiting time beyond 250 ms. Intervals at or below the threshold contribute zero.

**Compare the same moment in [Android build 65](camera-match.md).** In **Camera → Last clip**, scroll to **Phone gap**. The app selects the longest pause with extra PC pictures. Use **Previous gap** or **Next gap** to move through other matches. **Review original** and **Review PC copy** start up to one second before that pause on their respective timelines. Close the player to switch versions. The PC frame count includes still scenes, so check the movement yourself.

The two files can start at different times. The app uses the game’s picture timestamps to line them up. It shows the shortcut only when the PC copy covers the whole gap and has at least one picture between its endpoints. Older recordings, an untimed opening frame, a recovered draft or a mismatch between submitted and saved frames can leave this shortcut unavailable. Both playback buttons still work independently.

The app measures the saved video from its first frame to its last frame. It excludes any hold after the last frame. These numbers cannot diagnose the network or distinguish two identical pictures. They describe the clip at save time. Older clips without saved timing details still play.

The app reopens the pending MP4 on a worker thread before it appears in Movies. It checks for a single 512 × 512 AVC track, a sync sample at time zero, positive sample sizes, increasing timestamps, the expected frame count and a final timestamp within 1 ms of the encoder span. If verification fails, the previous Last clip remains available. This checks the MP4 structure. Full decoding is a separate test.

If a recording pauses, compare the time shown in **Details** with any slowdown you saw in the game. Both the PC feed and the connection can introduce gaps. The [long recording tests](camera-timeline.md) show examples of each.

## Physical keys

Both settings start off. Open **Setup**, choose the combination you want and tap **Save and connect**.

| Photos | Video | Volume up | Volume down |
| --- | --- | --- | --- |
| Off | Off | System volume | System volume |
| On | Off | Take photo | Take photo |
| Off | On | System volume | Start or stop video |
| On | On | Take photo | Start or stop video |

A held shortcut triggers one action. Wait for the live viewfinder and let **Save** and **Retake** disappear before a new capture. While that prompt is visible, the keys control Android volume with one exception starting in build 68. If video shortcuts are enabled and a clip is recording, **Volume Down** still stops it. If the volume slider appears, release the key and check that the camera has focus. You can also tap the red **Stop** button.

### Check both shortcuts

1. Enable **Use volume buttons for photos** and **Use volume down for video instead**, then tap **Save and connect**.
2. In the game camera, hold **Volume Up** briefly and release. Look for one **Save** and **Retake** prompt. Wait for it to disappear before using the next shortcut.
3. Press **Volume Down** and release. Check that the red **Stop** timer advances. Move the game camera for a few seconds.
4. Press **Volume Down** again and release. Open **Last clip** to check the recording. With the optional PC copy turned off, you should have one new silent clip. Check that media volume stayed the same.

### Build 69 stop after a viewfinder resize

If the viewfinder changes size while a Volume Down press is waiting for Android to deliver it, the press can still stop the recording you were making. Check that the timer changes to **Saving…** or **Record**. If it keeps counting, tap **Stop**.

Build 68 ignored button presses that began before the resized viewfinder was drawn. That check prevented a new photo from using an old layout, but also rejected a stop during the same clip. Build 69 checks the press against the start of the recording and the identity of the displayed camera. It still requires a focused camera with the video shortcut enabled. A delayed stop from a previous clip cannot start or stop a new one. Starting a recording and taking a photo still require a current viewfinder.

We tested both signed APKs with a moving picture in a disposable Android 16 emulator. After recording began, the test took a photo and [queued a Volume Down event](../android/tests/clip-store/ResizeStop.java) with the photo prompt visible. It reduced the viewfinder height by 160 pixels and delivered the event 250 ms later.

| Build | Result |
| --- | --- |
| 68 | The timer kept running after delivery. |
| 69 | The app entered **Saving**, kept system volume unchanged and saved one moving clip. All 34 frames decoded. The file lasted 2.65 seconds and its longest frame interval was 80 ms. |

A separate signed upgrade from build 68 preserved pairing, Last clip, the exact video bytes and the recording details. The upgraded app passed delayed-frame recovery, a camera route change and saving when moved to the background.

The resize test changes the viewfinder inside the app. It does not establish the cause of the [earlier Fold7 miss](#physical-button-retest). A [physical Fold7 replay](#build-69-on-a-physical-fold7) checked the shortcut and display change in separate recordings.

### Build 69 foldable recording

The signed APK recorded one continuous clip through two open-and-close cycles in a disposable Android 16 Pixel 9 Pro Fold emulator. The [test](../android/tests/camera_emulator.py) checks the reported hinge state and sets each window size explicitly because the emulator can keep the same framebuffer after a hinge change. The cover was 1080 × 2520 and the inner window was 1968 × 2184, both at 420 dpi.

The test starts recording with Volume Down on the cover. A moving target and a different gray patch identify each of the five phases, from the initial cover through the second return to the cover. After Volume Up sends a photo command, the test checks that recording is still active and that Android reports the prompt, **Save** and **Retake** as visible with nonempty bounds. It then sends Volume Down while the prompt is open. The test requires one new silent H.264 clip, a single photo command on the current camera route and no Android volume adjustments.

In two fresh runs, the test decoded every frame with FFmpeg and found all five phases in order, each with 19 distinct target positions. Neither clip had a gap over 250 ms. The duration includes the last frame. The intervals below come from consecutive presentation timestamps in the file.

| Run | Frames | Duration | 95th percentile interval | Longest interval |
| --- | ---: | ---: | ---: | ---: |
| 1 | 160 | 12.713 s | 80 ms | 80 ms |
| 2 | 160 | 12.760 s | 80 ms | 86.7 ms |

The moving test picture arrived over loopback at a nominal 80 ms per frame. These measurements describe saved video continuity. They cannot establish Wi-Fi latency, live game performance or what happens when a physical Fold7 changes displays or locks.

### Build 69 on a physical Fold7

**Volume Down stopped a recording while Save and Retake were visible on the cover screen.** In a separate take, the Fold7 kept recording as it opened and saved one moving clip on the inner display. We have yet to combine the shortcut and display change in one live game recording.

We replayed 300 recorded Vodka camera pictures in a loop at 25 fps through the packaged relay over router Wi-Fi. The temporary preview matched the signed build 69 APK's code and resources. Its package identity and signature differed. Both volume shortcuts were enabled and PC copy was off. Wireless ADB handled setup, observation and file transfer. There was no port forwarding or automated input during the takes.

| [Recording](camera-fold-69.csv) | Frames | Duration | Longest interval | Longest run of consecutive source matches |
| --- | ---: | ---: | ---: | ---: |
| Cover, confirmed Volume Down stop | 213 | 8.524 s | 50.87 ms | 212 |
| Cover, stop input unknown | 81 | 3.239 s | 45.26 ms | 80 |
| Cover to inner display | 686 | 27.445 s | 51.98 ms | 685 |

Both cover recordings sent one photo command each. Android showed the recording indicator turn off before the prompt cleared in both. The tester confirmed the first stop. Media volume was unchanged after that stop and one step lower at cleanup. The tester reported extra volume presses. We left the volume as found at cleanup.

In the third take, Android reported the change from closed to fully open about 14 seconds after the first active recording sample. The display changed from 1080 × 2520 to 1968 × 2184 in the same app process. Recording continued for about 13 more seconds. The next close happened after Stop. These times come from polling and cannot measure the exact instant of a button press or hinge movement.

All three files matched their phone SHA-256 hashes and decoded completely as silent 512 × 512 H.264. After the opening interval, every frame interval was 40 ms in all three files. The [picture comparison](../scripts/benchmark/README.md#native-camera-replay-order) found one skipped source position between the opening still and the second frame of each file. The recorder [starts with the displayed still](camera-start.md). Every subsequent match advanced by one, including all 100 frames from 12 to 16 seconds around the display change. This checks the saved video. A brief interruption on the phone display or a stall during live gameplay could still occur.

We removed the preview and the three test files from the phone. The package and movie inventories matched their starting state.

### Build 68 photo controls

**Save** and **Retake** sit above the camera controls. To check the shortcut during recording, enable both settings, start recording with Volume Down and take a photo with Volume Up. Press Volume Down again while **Save** and **Retake** are visible. The timer should stop and **Last clip** should become available.

On build 67 the Fold7 showed the prompt underneath the recording button. The REDMAGIC tester saw the system volume slider and reported a missed stop. The old layout positioned the prompt a fixed distance from the bottom of the screen. Its buttons overlapped the camera controls in the signed Android 16 test. The app also passed Volume Down to Android while the prompt was visible. We could not attribute every missed press to that condition.

Build 68 places the prompt and the recording controls in separate rows. In the signed emulator test, tapping **Save** sent A to the current game route and **Retake** sent B. A held Volume Down stopped the recording during a photo prompt without changing system volume. The fixture checks the command delivery. It cannot verify a saved picture in the game gallery.

For the handset test we replayed recorded Vodka footage at 25 fps over router Wi-Fi through the packaged relay. Separate preview installs matched the signed APK's code and resources. Android injected the key events. The Fold7 used wireless ADB and REDMAGIC used USB, with no port forwarding. Both phones sent one photo command, stopped the active recording and kept their starting media level. The transferred files matched their handset hashes and decoded with motion.

| Controls during recording | Frames | Duration | Longest interval | Gaps over 250 ms |
| --- | ---: | ---: | ---: | ---: |
| [Fold7](images/camera-prompt-68-fold7.png) | 193 | 9.03 s | 800 ms | 1 |
| [REDMAGIC 9 Pro](images/camera-prompt-68-redmagic.png) | 119 | 4.77 s | 57.17 ms | 0 |

Screen capture and different test durations limit the timing comparison. The Fold7 gap remains unexplained. Neither replay measures live gameplay latency.

#### Physical button retest

The REDMAGIC tester confirmed that both controls were clear and Volume Down stopped the recording. The resulting clip decoded to 97 frames over 3.90 seconds.

**On the Fold7, check that the timer stops. If it keeps counting, tap the red Stop button.** The tester reported one missed Volume Down stop after taking a photo and used the on-screen button. That clip decoded to 400 frames over 16.66 seconds. The cause of the missed press is unknown.

In a separate Fold7 preview with diagnostic logging, Camera Pro received Volume Down for both start and stop. The tester confirmed that the timer stopped. The 140-frame clip lasted 5.61 seconds. The prompt had cleared before recording began, so that run did not exercise a stop during the prompt. The [build 69 cover test](#build-69-on-a-physical-fold7) did. The diagnostic logging is absent from the distributed APK. Media volume stayed unchanged in all three retests.

### Build 67 shortcut checks

Both handsets sent one photo command and saved one silent clip. Media volume stayed unchanged. We used isolated build 67 previews with both shortcuts enabled and PC copy off. Android injected a long press for each of the three actions. We checked the Save and Retake prompt, the photo command at the relay fixture, the red recording indicator twice during each take and the Last clip control afterward.

| Handset | Frames | Duration | Median frame interval | Longest frame interval | Gaps over 250 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fold7 | 207 | 9.39 s | 40 ms | 200 ms | 0 |
| REDMAGIC 9 Pro | 133 | 6.53 s | 40 ms | 360 ms | 2 |

The packaged relay streamed the same recorded Vodka sequence at 25 fps over router Wi-Fi, one phone at a time, without ADB port mappings. We used wireless ADB on the Fold7 and USB on REDMAGIC. Both transferred files matched the handset hashes and decoded fully with motion. The two REDMAGIC gaps lasted 280 and 360 ms. These short runs included screen captures and different recording durations. They cannot identify the cause of the gaps or rank handset performance.

This checks Android key handling. Mechanical button delivery, saving a photo in the game and live response time need separate checks. See the [live paired Vodka recordings](camera-window.md) for a separate investigation of frame gaps.

### Build 63 shortcut checks

The Fold7 and REDMAGIC each ran an isolated Android preview with the build 63 payload. A local fixture replayed recorded camera frames through the RC1 relay over router Wi-Fi with encrypted Android pairing. Both shortcuts were enabled, and the optional PC copy was off. Android injected a long press for each action. We checked the photo command at the fixture, the prompt and red recording control on the handset, and the saved video after transfer.

| Handset | Photo commands | New clips | Frames | Duration | Longest frame interval | Media volume |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Fold7 | 1 | 1 | 236 | 9.46 s | 68.13 ms | Unchanged |
| REDMAGIC 9 Pro | 1 | 1 | 159 | 6.66 s | 80.00 ms | Unchanged |

Both files matched the handset hashes and decoded with motion. The fixture returned the same timed sequence at 25 frames per second. Test automation determined the clip lengths. These checks cover Android's handling of long presses. Mechanical key delivery, in-game photo persistence and live gameplay latency require separate checks.

The [Android emulator test](../android/tests/camera_emulator.py) also checks that a held shutter sends one command to the current camera, a held video shortcut stops a recording started by touch, and a camera switch saves a recording started by a held key. On Android 16, the signed build 63 passed on a fresh install and after a build 62 upgrade. The upgrade retained pairing, both shortcut choices and the previous clip with its original file hash and playback details. See [Reproduction](#reproduction) for the commands.

## Recovery and privacy

- **Waiting for a verified camera frame** means the plugin has not supplied a fresh camera picture matching the active screen. Check that the game has focus. Reopen the camera. The recording path needs PengVIn with frame routes or the updated Vodka VISE plugin. Untagged streams, including the legacy standalone source kit, can still use photos and zoom.
- Switching away from the camera, backgrounding the app, opening a dialog or losing a fresh stream ends recording. Check **Movies/iFruit** for the completed portion. Recording never resumes automatically. If Android stops the process, look for **Recover** when you next open the camera.
- **Recording stopped** with a **Last clip** button means storage ran low and the app saved the playable portion. Tap **Last clip** to check it. **Storage low** means no new clip was saved. A failed attempt keeps your previous Last clip shortcut.
- Free up space on the handset, then tap **Record** to start another clip. The app requires more than 64 MiB free to start. It checks again roughly once per second of incoming video. From build 25, allow roughly twice the size of your clip in addition to that reserve. During saving, the private draft and the final MP4 briefly coexist. The threshold cannot guarantee space if another app fills the disk between checks.
- **Couldn’t save clip** means Android blocked access to Movies and the recorder kept a draft. Tap **Try again** to save it now. Choose **Later** to leave it on this device, then use **Recover** when you’re ready. If this happens in the background, look for **Recover** when you return. Keep the app installed and leave its data intact until you finish recovery.
- If saving still fails, make sure **Movies/iFruit** is a folder and the storage volume is available. Camera Pro does not request access to your photo library. A recording needs a first keyframe and at least a quarter second of video.
- The player remembers the most recent successful save from this installation. A single recording opens directly. For a pair, if one file is missing, you can still open the other. After a move or deletion, use your gallery app to locate other files. A new successful recording updates the shortcut.

### Recover an interrupted recording

Tap **Recover** in Camera or **Recover interrupted recording** near the top of Setup. You can use Setup without opening the game.

- **Save clip** saves the complete portion to **Movies/iFruit**. Open **Last clip** in Camera to check it. The end may be missing. If saving fails, free up space or fix the destination, then try again.
- If **Recording changed** appears after you moved or renamed a video, [save a new copy](camera-recovery-46.md). The existing file stays untouched.
- **Later** leaves the draft on this device. You can still play the previous clip. Resolve the draft before starting another recording.
- **Discard** asks for confirmation. Tap **Keep** to cancel. Saved videos are unaffected.

The app stores one draft in its private, backup-excluded directory. Clearing app data or uninstalling removes the draft. The app cannot recover recordings from older builds, restore frames the encoder never returned or guarantee recovery after power loss.

## Reproduction

The [signed app checks in live games](camera-signed.md) cover clean setup, upgrading from 0.8.0, recording, replay and recovery in Android 16 emulation. They use disposable profiles and the running game’s packaged relay.

Run `bash scripts/check.sh` for the JVM and host regression suites. With a signed, synced APK, an Android 36 emulator image, Pillow, FFmpeg and the project test tools available, run the following in the project root.

```sh
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --storage
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --interruption
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --destination
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --publication
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --resize-stop
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/camera_emulator.py --fold
```

To check [all four volume key settings](#physical-keys), run this loop separately. Each test starts a fresh emulator on its own port so that a previous device still disconnecting from ADB cannot block the next run. Adjust the starting port if needed.

```sh
(
    set -e
    port=5592
    for mode in photos both off video; do
        IFRUIT_EMULATOR_PORT="$port" IFRUIT_TEST_BUNDLED_APK=1 \
            python3 android/tests/camera_emulator.py --shortcuts "$mode"
        port=$((port + 2))
    done
)
```

The test checks both defaults, then looks for one photo command on the current route, a single fully decoded moving clip, or an Android volume adjustment as appropriate. It checks both keys again after the game phone returns. On the Android 16 emulator a first press can open the volume panel without moving the slider. The test checks that Android received that press before trying a second one. A camera shortcut must send no volume adjustment request.

The publication and resize tests build a separate Android instrumentation APK in a temporary directory. It needs the same local test signing key as the app. Set `KEYSTORE` if your test key is outside `android/debug.keystore`. Run these tests only in the disposable emulator harness. The helper is separate from the distributed APK.

Run these separately. To test an upgrade, set `IFRUIT_UPGRADE_FROM` to a trusted earlier APK signed with the same key and run the first command. It records a clip before updating, then checks that the new app reconnects and plays the original file with its recording details.

The interruption test stops the app process during capture. The destination test temporarily puts a file where the output directory should be. The storage test uses `fallocate` inside a fresh Android emulator to leave about 48 MiB free on its small virtual data partition. It checks the emulator identity and available temporary space first. It releases its reservation in a cleanup block and the harness discards the entire AVD. Set `TMPDIR` to a local directory with at least 10 GiB available if your normal temporary directory is small. Never reproduce this by filling a physical phone.

The test uses the APK served by a private relay and a disposable emulator. It feeds a moving marker in the top square and a magenta control panel below it. It inspects the track, timestamps and decoded pixels and checks that an unrelated next screen stays out of the recording. Its loopback connection and generated frames are for functional testing. They cannot measure physical Wi-Fi performance.

To check your own files with FFmpeg installed, run `python3 scripts/benchmark/clips.py path/to/clip.mp4`. The script reads local files, verifies the video format, presentation timestamps and first keyframe, then decodes the entire clip and compares the decoded count with the packet count. Its CSV reports frames per second over the full duration and gaps between consecutive presentation times. The 95th percentile uses nearest rank.

## Preview qualification · December 28, 2026

### Physical handsets, in game

Both phones recorded the same session simultaneously on each runner. The Fold7 used the cover screen, wireless ADB and an injected Volume Down key event. REDMAGIC 9 Pro used USB ADB and a tap on the recording control. The stream went over the normal router WLAN with Android HTTPS and no ADB forwarding or reverse mappings. The desktop model service was paused for gameplay and restored afterward. The phones used temporary, separately named debug packages with the same Java sources and resources as build 19. Their original apps remained installed.

The host used packaged Linux PengVIn and Vodka VISE plugins with separate game profiles, copied saves, a private display and frame generation off. Vodka ran under Proton Experimental with a single graphics queue. In each session the driver got out of the parked truck and opened Camera on foot. Manual recordings included changing the view with camera input and swipes. We stopped both phones, replayed their clips in **Last clip**, then made a second recording and exited Camera on REDMAGIC. Both phones saved that second recording automatically.

| Runner | Handset | Stop | Seconds | Frames | FPS | Median / p95 gap (ms) | Max gap (ms) | Gaps over 250 ms |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PengVIn | Fold7 | Manual | 24.38 | 218 | 8.94 | 91 / 240 | 823 | 10 |
| PengVIn | REDMAGIC | Manual | 24.32 | 210 | 8.64 | 93 / 228 | 836 | 8 |
| PengVIn | Fold7 | Camera exit | 8.80 | 75 | 8.52 | 99 / 337 | 460 | 5 |
| PengVIn | REDMAGIC | Camera exit | 8.91 | 79 | 8.87 | 92 / 332 | 445 | 6 |
| Vodka | Fold7 | Manual | 22.29 | 374 | 16.78 | 50 / 117 | 276 | 1 |
| Vodka | REDMAGIC | Manual | 22.34 | 356 | 15.93 | 52 / 122 | 255 | 1 |
| Vodka | Fold7 | Camera exit | 9.97 | 101 | 10.13 | 54 / 242 | 565 | 5 |
| Vodka | REDMAGIC | Camera exit | 9.91 | 101 | 10.19 | 60 / 310 | 406 | 10 |

All eight files had one H.264 video track, 512 × 512 pixels, a first keyframe and increasing presentation times. FFmpeg decoded all 1,514 frames. We verified each transferred file against its SHA-256 on the phone before removing the test copies from the handset. In-game graphics drawn inside the square, such as focus marks, can appear in the file. The Android control panel is outside the recording.

**Cadence remains uneven.** During the second PengVIn test the host frame counter advanced by 100 over 9.30 seconds. During the second Vodka test it advanced by 203 over 10.17 seconds. These polling intervals start before the recording control is pressed. Counts cover different windows and cannot establish a precise drop percentage. The host captures PengVIn's viewfinder with one outstanding GPU request. Android can coalesce received pictures, caps recording submissions at roughly 30 per second and replaces queued frames if the encoder lags. We have not isolated the contribution of these stages, network delivery or host load. Scene lighting, motion, test duration and game state differed. These runs do not rank the two runners.

**Screen identity.** On Vodka the home screen emitted four sampled frames with no marker. All four sampled camera frames carried generation 2. After exit, the phone was stowed and the observer had no active stream. We reopened iFruit and sampled four unmarked home frames followed by four camera frames marked 4. The app did not restart recording. The VISE plugin stores this generation when scheduling the GPU copy and checks it again after JPEG encoding.

### Signed Android package

A disposable Android 16 emulator installed the signed 0.11.0 APK, version code 19, served from the relay. The test recorded synthetic motion with a contrasting lower panel. Manual stop yielded 32 frames, a switch to another screen yielded 26 and Android Home yielded 28. The three clips decoded upright with the marker in motion and no panel in the sampled pixels. The test also checked replay, a held key, a missing frame marker and an empty pending-file list. Early runs exposed timing problems in the test harness while reading the live timer and opening the player. The passing test checked the button color, retried the player query and checked decoded colors after playback.

The original signed [handset test](../android/tests/handset_emulator.py) drove the emulator gyroscope in opposite directions. At 8 Hz the total absolute camera command movement measured 190.5 counts with stabilization enabled and 572.4 disabled, a 66.7% reduction. Sustained pans measured −389.4 and +389.9 counts with smoothing, against an expected magnitude of 388.8. This measures filter response on virtual input. Physical hand tremor, shutter latency and a frame-by-frame comparison of stabilized footage still need measurement.

[Build 29](camera-gyro.md) adds a smoother pan transition and tests the filter, simulated volume input and low-motion sensor traces from both phones. A faster response at moderate speed comes with more residual tremor.

The JVM tests cover the reserve threshold, too-short and invalid output, stale screens and untagged frames. This early test did not exercise low storage, denied media writes, forced process death, long recordings, thermal impact or physical folding during capture. See [the later low-space test](#storage-recovery--build-24). No release was published.

## Recording cadence in the 1.0.0 preview

[Build 28](camera-clock.md) keeps the publication timeline through delivery delays up to 3.5 seconds. Identical arrival traces from the two phones showed less time held beyond 250 ms, with the same number of long gaps. The relay experiment increased viewfinder age and remains excluded from the package.

In a separate [live test of build 28](camera-clock.md#live-game-recordings), all 24 movies passed full decoding. Long holds remained visible in every file. The longest lasted 995 ms on PengVIn and 1,647 ms on stock Vodka. A successful save confirms file integrity. Use **Details** to check gaps before relying on a take.

A [kernel pacing test](camera-kernel.md) reduced queued bytes but increased viewfinder delay. The [Android Wi-Fi comparison](camera-radio.md) also checks how often both phones fell behind at the same time.

A [Linux traffic class test](camera-class.md) replayed 300 original Vodka pictures on both phones. Marking the camera connection for interactive video increased the average time spent showing old pictures on both devices. The release keeps the system default.

A [Linux send queue experiment](camera-queue.md) reduced very long recording pauses but saved fewer frames and increased the time viewers saw stale pictures. The packaged relay retains its original pacing.

The [camera JPEG update](camera-jpeg.md) reduces the bytes needed for each picture while keeping the same decoded pixels. It runs in the PengVIn and Vodka VISE plugins. Existing phones, JPEG quality settings, pairing and recordings continue to work. No Android update is required for this change.

The live picture and recorder now have separate queues. The preview can still replace frames while Android is busy drawing. Once **Record** starts on a verified picture, the recorder copies incoming compressed JPEGs before preview coalescing. Its worker decodes and crops them off the UI thread. The queue holds up to 12 pictures plus the one being processed. It drops the oldest waiting picture if full. The camera session ends on a missing or different screen ID, an unexpected image size, a compressed picture over 384 KiB, or loss of the stream. An interruption does not start a new recording.

Both desktop plugins can include a second JPEG APP15 segment after the screen identifier. `IFTS1:` and twelve uppercase hexadecimal digits encode monotonic publication time in microseconds. This measures pacing at the desktop plugin. It cannot measure GPU capture time, the age of a displayed frame or touch latency. The recorder maps the intervals onto its own timeline, rate limits near 30 Hz and falls back to arrival time for older tagged hosts. [Build 37](camera-start.md) uses recent timing from the same preview to exclude pictures that predate Record. The still visible at Record opens the movie. It does not generate replacement frames. A capture stall can still appear as a pause in the movie.

The native relay normally keeps just the newest waiting picture. With an Android client requesting camera timing, it can retain a burst of up to eight small timed parts from the same screen (96 KiB per part). There is no wait to form a group. A change of screen, an untimed part or a break of at least 32 ms returns it to the latest picture. A stalled consumer skips queued pictures older than 32 ms when a newer one is available. This limit covers the relay queue only. Socket, Wi-Fi and encoder delays can be longer.

Build 90 and the matching native relay add a recovery path for the Android recorder. The dedicated phone stream requests it with `X-iFruit-Camera-Recovery: 1`. No extra file is saved on the PC. While a write is blocked, up to 16 small timed pictures from the same camera view can wait. When the socket clears, the relay sends a selection of the real pictures with their original timestamps. Among older queued pictures it spaces samples at least 85 ms apart, skips pictures over half a second old when a newer one is available, and returns to live if a recovery write stalls. A new view discards the old queue. There is no delay to fill the queue.

This needs the updated PC relay. The phone can still show a gap if the game itself stops producing frames or the network stalls beyond the recovery window. The recorder keeps the actual timing and the same 250 ms gap threshold.

### Physical Wi-Fi replay · December 28, 2026

This comparison isolates delivery and recording from the game engine. The [replay fixture](../scripts/benchmark/README.md#camera-recording-under-burst-delivery) cycled through the first 300 decoded pictures of the earlier Fold7 Vodka clip. It supplied a 512 × 512 viewfinder above a magenta panel at a controlled 25 Hz. The source timestamps came from the fixture. Both phones recorded simultaneously through the router over pinned Android HTTPS, with verified WLAN routes, wireless ADB on Fold7, USB on REDMAGIC and no ADB forwarding. The two streams began at different times. This was a replay of recorded game footage, with no running game or GPU capture in the measurement.

Each stage used two approximately 12-second trials of each pattern. **Even** delivered one JPEG every 40 ms. **Burst** released six together every 240 ms on the loopback side of the relay. The burst test deliberately stressed the relay as well as the Android app. The control and final stages ran even, burst, burst, even. The Android-only stage reversed the order. The stages ran consecutively. Uncontrolled Wi-Fi conditions could change between them.

| Recording path | Input | Fold7 FPS, two trials | REDMAGIC FPS, two trials | Gaps over 250 ms across both phones |
| --- | --- | ---: | ---: | ---: |
| Previous recorder and relay | Even | 11.81 / 11.92 | 10.59 / 12.27 | 40 |
| Previous recorder and relay | Burst | 4.23 / 4.14 | 4.18 / 4.16 | 67 |
| New recorder only | Even | 23.77 / 24.49 | 24.68 / 21.40 | 3 |
| New recorder only | Burst | 8.27 / 8.17 | 8.27 / 8.53 | 0 |
| New recorder and relay | Even | 24.99 / 24.99 | 24.95 / 25.01 | 0 |
| New recorder and relay | Burst | 24.92 / 24.75 | 25.00 / 24.73 | 0 |

With just the Android change, each phone received 102 pictures in its first burst trial. Neither reported recorder overflow. With both changes the counts reached 306 and 304. The control used the preview app built from `1e890ab`. All handset tests used separate debug preview packages. The final trial relay included the new delivery code. The signed APK and final packages were built and checked separately.

The final continuous test alternated 10 seconds of even delivery and 10 seconds of burst delivery six times without stopping. We checked the network route and relay connection after each interval.

| Phone | Duration | Frames | FPS | Median / p95 interval | Largest interval | Recorder queue overflow |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 | 120.82 s | 3,020 | 25.00 | 40 / 40 ms | 56.88 ms | 0 |
| REDMAGIC 9 Pro | 120.86 s | 3,017 | 24.96 | 40 / 40 ms | 200 ms | 0 |

FFmpeg decoded all 10,842 frames in the [26 recordings](clip-cadence.csv). Each file had one silent H.264 track, a first keyframe, increasing timestamps and visible changes. The largest mean absolute error between a 32 × 32 decoded thumbnail and its closest reference was 1.39 on a 0–255 scale. The motion check detects broad image errors but cannot distinguish nearly identical source positions. Matching SHA-256 hashes verified each file after transfer.

These results show that delayed delivery had been costing the recorder genuine source pictures. They do not establish live game capture cadence, battery cost, or preview responsiveness under the new relay policy. The next study compares published timestamps and phone recordings in free roam.

The signed 1.0.0 preview APK (version code 20, SHA-256 `865a602a3008fb18b67ced43f8495deeb71804ab7eda4a0a93f099b6598a3a0f`) passed the disposable Android 16 emulator test. Manual stop produced 27 frames, a route change 26 and backgrounding 24. The timed fixture kept 80 ms intervals after the initial picture. The older tagged stream without timing also recorded, and the untagged stream was rejected. The emulator logged an unavailable NVIDIA decoder during review. The player displayed the expected picture, reached replay and all three MP4s passed independent FFmpeg decoding.

## Live viewfinder cadence · 1.0.0 preview

The [28 live recordings](clip-live.csv) exposed delivery stalls that the controlled replay missed. In 18 desktop observation windows we saw 5,819 timed camera pictures from PengVIn and 8,784 from stock Vodka. The largest gap between observed publication timestamps was 78.92 ms on PengVIn and 48.96 ms on Vodka. The phones saved **11,179 frames over 632 seconds** with **335 gaps over 250 ms**. Only the two solo REDMAGIC clips on PengVIn had no such gaps.

The table covers the wider sweeps. Each cell with two rates lists two separate recordings. Gap counts sum both recordings in that condition. The last column is the largest interval in either solo recording.

| Game | Handset | Both phones, FPS | Both, gaps >250 ms | Solo, FPS | Solo, gaps >250 ms | Solo worst gap |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| PengVIn | Fold7 | 18.73 / 23.21 | 10 | 23.37 / 20.31 | 15 | 714 ms |
| PengVIn | REDMAGIC | 16.87 / 23.91 | 14 | 25.35 / 25.45 | 0 | 82 ms |
| Stock Vodka | Fold7 | 16.88 / 12.08 | 29 | 19.76 / 20.74 | 23 | 667 ms |
| Stock Vodka | REDMAGIC | 18.72 / 15.43 | 28 | 17.53 / 16.92 | 31 | 887 ms |

### Where the gaps appeared

- **Desktop.** A local relay viewer saw regular game publication times throughout the timed runs. Each host row describes an independent subscription. It can miss pictures too. Publication follows game capture and JPEG encoding. These measurements cannot show when the GPU first drew an image.
- **Delivery.** On solo PengVIn, REDMAGIC received 630 and 645 camera pictures against 631 and 646 in the desktop windows. The maximum sampled TCP smoothed round-trip times were 35 and 50 ms. On solo Vodka it received 654 and 629 against 973 and 957. Peak sampled round-trip times reached 406 and 581 ms. The Fold7 exceeded 330 ms in both solo sessions on each game. A second viewer was unnecessary for the stalls to occur.
- **Recording.** Each clip contained its initial picture plus every picture the recorder admitted. The compressed recording queue reported zero overflows. The sampler limits recording to about 30 Hz, so a faster stream naturally loses some pictures at admission. Several paired runs also had fewer timestamped than received pictures as the app fell back to arrival timing. The gap between desktop and handset counts was already present before sampling.
- **Uncertainty.** A slow TCP connection, relay dropping old pictures under backpressure, or delayed phone reads could all contribute. These traces cannot isolate radio loss, scheduling or receiver pressure. A useful follow-up is to log relay discards and socket write durations by client alongside Android read intervals, then compare a recording-specific bandwidth cap on the same moving sequence.

### Method and limits

We ran the packaged PengVIn and stock Vodka VISE plugins and native Linux relay from the 1.0.0 preview built from `eff40bf`, on isolated game profiles and copied saves. Frame generation was off. Vodka used Proton Experimental and a single graphics queue. The separate Android preview package used the same Java sources as build 20. Both phones used the router's Wi-Fi and HTTPS on the desktop WLAN interface. We checked the peer sockets and routes with no ADB forwarding or reverse mappings. Fold7 used wireless ADB and REDMAGIC used USB ADB. Recording controls used ADB taps, so control delay can change the effective window. The local model service was paused during gameplay and restored afterward.

After loading, we left the truck and opened the game camera. Trials 1–3 used small horizontal look commands on both phones' shared view. Trials 4–5 used wider pans, reversing every 56 commands at roughly 30 commands per second. Trials 6–9 repeated the wider pans with one phone connected at a time. REDMAGIC ran first on PengVIn and Fold7 first on Vodka. We used a nominal 22 seconds of motion per recording. The time of day, view, JPEG sizes and network conditions varied. No old recorder ran alongside this build. These numbers cannot establish a speedup over a prior release, physical stabilization, touch response, battery use, or Android tile performance in the opposite direction.

The [desktop observer procedure](../scripts/benchmark/README.md#live-camera-pro-recording) uses the desktop's monotonic clock between completed start and stop commands. Paired clips share a window. Count each runner and trial only once for host totals. The windows approximate the handset recording periods. Their differences cannot be interpreted as loss rates. The CSV uses `pg` for PengVIn and `vod` for Vodka. `viewers` counts handsets only. TCP figures sample the sending socket roughly every 160 ms. We omit the first three PengVIn windows and first Vodka window because TCP sampling did not cover them fully. A blank field means unavailable.

Each copied MP4 matched its handset SHA-256. FFmpeg decoded every frame and the verifier checked the single silent square H.264 track, opening keyframe, increasing timestamps and frame count. To check movement, we scaled decoded frames to 32 × 32 grayscale. The CSV's `motion_pairs` counts consecutive pairs with mean absolute pixel change above 3 on a 0–255 scale. The small PengVIn pans produced just 6–10 such pairs per clip. Every wider pan produced at least 134. This checks for changing images and cannot establish smooth motion or stabilization.

## Per-viewer camera pacing · build 21

When a native relay socket write takes at least 80 ms, the relay now reduces the rate of timed camera pictures sent to that viewer for three seconds after the last slow write. The target interval follows the compressed picture size at roughly 4 Mbit/s, bounded between 33 and 100 ms. Actual bandwidth can exceed the target. The relay skips whole pictures without sleeping in the capture reader. It admits the first picture after a route change and resumes normal burst delivery when pressure clears. Pacing does not change the user's JPEG quality or the game capture rate.

The optional [Android stream framing experiment](camera-writes.md) changes how the native relay ends each HTTP response. If you want to compare it on your network, set `IFRUIT_CAMERA_CHUNKED=0` on the game process for the embedded relay or on the separate native relay. Restart that process and reconnect. Remove the variable and restart to restore ordinary chunked delivery. Pairing and the recording format stay the same. Live results varied by phone, so chunked delivery remains the default.

Previously the 48 KiB send buffer request only reached plain HTTP sockets because the HTTPS listener wrapped the connection in TLS. The relay now reaches the underlying TCP socket on both HTTPS listeners. It requests that limit for timing-capable subscriptions with pacing enabled. Kernel accounting and bytes already in flight mean observed send queues can exceed this size. Browser streams keep their prior behavior. Set `IFRUIT_CAMERA_PACING=0` before launching the native relay to restore the previous policy. The [measurement guide](../scripts/benchmark/README.md#camera-backpressure) describes optional diagnostics.

### Same-sequence Wi-Fi replay

We looped 300 pictures from a moving PengVIn clip at 44 pictures per second, with both handsets recording over the same router. Changing the replay rate changes playback speed. Each policy had two paired trials of approximately 22 seconds. Both devices ran a separate Android preview package from the build 21 sources. The relay used instrumented builds. For the original socket conditions the lab build omitted the send buffer request while retaining the counters. The first six trials ran in order before, cap, pace, pace, cap, before. The two pacing-only trials followed. One lighter paired trial per endpoint policy used the prior 25 Hz Vodka sequence. Wi-Fi conditions could vary between trials.

| Policy and CSV label | Mean clip FPS | Recorded frames | Gaps over 250 ms | Worst gap | Peak sampled send queue |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original HTTPS behavior · before | 11.08 | 1,023 | 70 | 1,441 ms | 334,203 B |
| Smaller buffer alone · cap | 10.37 | 945 | 80 | 1,555 ms | 169,046 B |
| Pacing alone · only | 14.64 | 1,323 | 26 | 1,514 ms | 331,107 B |
| Smaller buffer and pacing · pace | 15.22 | 1,367 | 27 | 1,102 ms | 208,994 B |

Rates average the four unrounded clip rates per policy. [Phone measurements](flow-phones.csv) cover the recordings. [Relay measurements](flow-relay.csv) sum both subscriptions, including setup and file transfer time, with the maximum write time taken across both clients. A selected picture may be in flight at disconnect. These different windows cannot be subtracted to estimate missing packets.

The combined policy had the best mean cadence and shortest worst gap. Pacing alone had one fewer gap over 250 ms. The smaller buffer by itself hurt cadence in this replay. We kept both changes together for the preview. In the lighter trials (`light1` original, `light2` combined), both phones stayed between 24.97 and 25.01 fps, with zero gaps above 250 ms and zero deliberate pacing skips.

The baseline had socket writes lasting up to 2.60 s. The longest Android pause between finishing one picture and beginning the next was 7.54 ms across all high-load replays. Reading a picture could take more than a second. That locates a delay in delivery and reading, while leaving the radio, OS scheduling, TLS and TCP contributions unresolved. Counting slow reads alone is misleading because deliberate pacing also changes the time until the next picture.

### Live confirmation on both games

We then used the packaged native relay and plugins with the build 21 preview app. Both phones recorded simultaneously in the roadside scene, over HTTPS on router Wi-Fi with no ADB port mappings. We used the same isolated profiles, ADB connections, wider pan commands and host observation method described above. Each game had two 22-second paired sweeps at default JPEG quality 62 and two at the existing lower preset 45. We restored 62 and closed the games after testing. The desktop model service was paused during gameplay and restored afterward.

| Game | Quality | Mean JPEG bytes | Mean clip FPS | Gaps over 250 ms | Worst clip gap | Worst publication gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PengVIn | 62 | 38,403 | 12.60 | 38 | 1,375 ms | 61 ms |
| PengVIn | 45 | 31,478 | 14.95 | 24 | 641 ms | 69 ms |
| Stock Vodka | 62 | 15,681 | 14.53 | 48 | 1,470 ms | 44 ms |
| Stock Vodka | 45 | 13,309 | 17.40 | 27 | 1,294 ms | 44 ms |

Each row summarizes [four files from two shared windows](flow-live.csv). JPEG size averages the two desktop window means. The [relay counters](flow-subscriptions.csv) cover the camera subscriptions across both presets, including time outside recording. Handset numbers indicate disconnect order. Both desktop subscriptions showed zero pacing skips and zero replacements. The relay skipped 3,581 pictures by policy across the two PengVIn handset streams and 3,406 across the Vodka streams. Socket writes still took up to 1.27 s on PengVIn and 1.04 s on Vodka. The longest handoff between Android reads was 10.1 ms.

These live runs confirm the packaged policy engages on both games. They lack a simultaneous control. Trial order was fixed and view content, bandwidth and Wi-Fi conditions changed. The smaller pictures were associated with fewer stalls, but image detail was not scored. Quality therefore stays under player control. The remaining long pauses still warrant work before a smooth recording claim.

All 36 new physical recordings, including the 20 replay files, matched their transfer digests and decoded successfully with FFmpeg. Each contained its initial frame and all admitted pictures, with zero recording queue overflows. The total was 12,275 frames over 816 seconds. We removed the test clips and temporary packages from the phones after verification.

The separately signed 1.0.0 build 21 APK (SHA-256 `b778a8afdd4e6503bdb1c1e33bc01cadd2d8653807dec8cade74e72c71cd000d`) passed the disposable Android 16 test for review, volume control, hold suppression, frame tagging, rejection of untagged input and saving on route change and backgrounding. Manual stop produced 27 frames, route change 26 and backgrounding 25. The emulator again reported an unavailable NVIDIA decoder during playback. The review assertions passed and independent FFmpeg decoding verified all 78 frames.

## Camera delivery comparison · build 22

The [controlled replay and live sweeps](camera-pacing.md) compared stronger backoff and spaced writes with current pacing in 40 clips. Neither candidate consistently improved motion on both games and phones. The packaged relay retains the existing policy. The timing check now reports how long playback held frames beyond 250 ms so a smaller pause count cannot hide longer stalls.

## Saved clip verification · build 23

The signed APK passed the Android 16 emulator recording test with a deliberate four-update interruption. **Details** showed 28 frames, a 400 ms interval at 0.67 s and 150 ms beyond the threshold. FFprobe agreed. The test also exercised the review picture, volume shortcut, held key, rejection of an untagged frame, camera exit and backgrounding. FFmpeg decoded all 78 frames across the three files (28 manual, 26 route change, 24 background). The emulator reported an unavailable NVIDIA playback decoder. The independent software decode and player pixel checks passed.

On both physical phones we upgraded the isolated preview from 22 to 23. Each opened the previous recording without a Details button. Then both recorded the same moving 44 Hz replay on router Wi-Fi through the packaged Linux relay, without ADB port mappings. The new recordings opened with **Details** available.

| Phone | Frames | Longest interval in app | Independent interval | Intervals over 250 ms | Extra time in app | Independent extra time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 | 331 | 545 ms | 545.46 ms | 9 | 1,318 ms | 1,318.18 ms |
| REDMAGIC 9 Pro | 311 | 523 ms | 522.72 ms | 14 | 2,097 ms | 2,096.57 ms |

Both files matched their transfer digests and decoded fully. The phones used the same Android source as the signed build but separate package names and test signatures. This exercise checks upgrade behavior and reporting on a controlled replay. The live comparisons above used the preceding build. Physical hand motion, real storage exhaustion and long recordings remain unqualified.

## Storage recovery · build 24

In build 23 a quick attempt to record again after an automatic stop could leave the previous “clip saved” message visible. The app also announced recording before the storage check finished. Build 24 delays that announcement until after the first frame submission. While the camera is in focus, it distinguishes a saved partial recording from a refused start with separate dialogs.

We ran the signed APK from the relay three times on disposable Android 16 virtual devices. Each run reserved real blocks in the virtual data partition during recording until about 48 MiB remained. Neither test changed a physical phone’s storage.

| Run | Initial clip saved automatically | Refused restart | First new clip after releasing space |
| --- | ---: | --- | ---: |
| 1 | 26 frames | Record button | 24 frames |
| 2 | 26 frames | Volume Down | 23 frames |
| 3 | 26 frames | Record button, then Volume Down | 23 frames |

After each refusal the previous file’s SHA-256 digest matched, playback reached Replay, and the Movies/iFruit folder had no pending files. In the second and third runs we also played the clip directly from the stop dialog. Recording required a new tap after freeing space. FFmpeg decoded all 148 frames in the six files, with the moving test marker visible and the control panel excluded.

The tests crossed the reserve threshold by allocating actual disk blocks on the emulator. They did not force a write at zero bytes free, revoke media access or interrupt finalization by killing Android. Those failure modes remain open.

The normal signed recording test initially lost its emulator during a playback screenshot while two virtual devices were running. A separate run passed the review pixel and gap checks, volume shortcut, route change, untagged rejection and save on backgrounding. We decoded 28, 26 and 23 frames in the three resulting files. The emulator warned that the NVIDIA video decoder was unavailable. The independent software decoder verified all frames.

## Three-minute recording check · build 24

Both handsets recorded the same 300-picture moving PengVIn sequence looped at 44 Hz for a three-minute command interval. They used separate preview installations compiled from the same Java and resource files as build 24. The packaged Linux relay served the replay over HTTPS through the Wi-Fi router. We verified the phone and desktop WLAN routes and peer sockets, with empty ADB forwarding and reverse lists. Fold7 had wireless ADB and REDMAGIC had USB ADB. Both handsets had normal free space. This was a replay, separate from the live game tests.

| Handset | File duration | Frames | Average FPS | Intervals over 250 ms | Worst gap | Time beyond 250 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 | 181.16 s | 2,515 | 13.88 | 90 | 1,168 ms | 15.31 s |
| REDMAGIC 9 Pro | 181.17 s | 2,596 | 14.33 | 73 | 909 ms | 12.89 s |

[Measurements for both clips](camera-endurance.csv) include network reads, queue counts, decoded motion, file sizes and memory observations. Each file matched its transfer hash and decoded completely. **Details** matched the independently measured frame count, maximum gap, pause count and excess time to within display rounding. Each file contained the initial picture and every admitted frame, with zero queue overflows. Long pauses still affected both recordings.

The command interval ran from dispatching the start taps to completing the stop taps. The table uses the actual media durations, including the last frame. Each preview retained one process ID across 12 samples at 15-second intervals. Sampled resident memory ranged from 216 to 234 MiB on Fold7 and 240 to 247 MiB on REDMAGIC. A single run cannot establish long-term memory stability or thermal performance. During recording we could not reliably read the live controls using UI automation. We verified the files, logs and playback details after stopping. We removed the temporary clips and packages after verification.

## Interrupted recordings · build 25

On Android 16, force-stopping build 24 during recording left a 136,520-byte pending file in Movies/iFruit. Relaunching the app left that file in place and offered no recovery.

Build 25 writes complete AVC samples to a private draft on the recording worker. Each record includes the presentation time, keyframe flag and a checksum. The worker flushes the Java buffer after each picture. It stops reading at the first incomplete or damaged record and never joins across a gap. Saving packages the samples into an MP4 without re-encoding. The app tracks the MediaStore destination during finalization so it can distinguish its pending output from an already published clip. It verifies the track before publishing and keeps the draft until the Last clip shortcut is saved.

The JVM test truncates a fixture at every byte boundary and flips a bit in every byte of its sample records. The signed Android 16 test force-stopped the app twice during recording. The first restart showed **Recover** and left the previous video unchanged. After **Later**, we paused the simulated game and saved through Setup. FFmpeg decoded 40 frames over 3.11 seconds with 12 marker positions. The player reported the same count. After the second restart we cancelled a discard, confirmed it on the next attempt and recorded another 23 frames. Both earlier videos retained their SHA-256 digests. No pending file remained.

With about 48 MiB free on the virtual disk, the signed build saved a 26-frame partial clip. It refused new recordings from both the button and Volume Down, kept the existing clip intact and saved a new 23-frame clip after space was released.

The destination test placed a regular file where the Movies/iFruit folder should be. Android created a pending entry but refused to open its backing file. Retrying against the same entry still failed after the obstruction was removed. The revised build checks the owner, path, name and pending flag before replacing a tracked pending entry. After another failed attempt with the obstruction present, removing it and tapping **Save clip** yielded 23 decoded frames over 1.78 seconds. The emulator also passed normal recording, volume keys, playback details, route change, untagged frame rejection and background save.

The in-place upgrade test paired build 24 and recorded 23 frames. We installed the signed build 25 APK over it in the same Android 16 emulator. The app reconnected without pairing again. **Last clip** played the earlier video, its details still reported 23 frames and the file digest matched. The updated app then recorded a new clip.

### Physical recovery and three-minute replay

Both phones used the [same moving PengVIn replay and router setup as build 24](#three-minute-recording-check--build-24). The separate build 25 preview apps used the code before the pending-entry retry fix. The phones had writable output directories and normal free space. The revised pending-entry behavior was tested in the signed emulator build only. The replay used the packaged Linux relay over HTTPS with no ADB forwarding or reverse mapping on either physical phone. Fold7 used wireless ADB and REDMAGIC used USB ADB. Emulator and host tests ran during parts of this replay.

| Handset | Stop | File duration | Frames | Average FPS | Intervals over 250 ms | Worst gap | Time beyond 250 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 | Manual | 181.14 s | 2,390 | 13.19 | 85 | 1,566 ms | 25.70 s |
| REDMAGIC 9 Pro | Manual | 180.92 s | 2,607 | 14.41 | 68 | 1,266 ms | 15.38 s |
| Fold7 | Process stopped | 15.25 s | 216 | 14.16 | 6 | 682 ms | 1.02 s |
| REDMAGIC 9 Pro | Process stopped | 15.22 s | 232 | 15.24 | 3 | 568 ms | 0.61 s |

After checking the three-minute clips, we recorded again and force-stopped both preview processes about 15 seconds after the start taps. Neither handset exposed a new clip before we chose **Recover → Save clip**. FFmpeg decoded all 5,445 frames across the four files. The in-app details agreed with the independent frame counts, longest intervals, pause counts and excess time within display rounding. Every transfer matched the phone's SHA-256 digest. We removed only the verified preview clips and temporary packages and confirmed both original apps remained installed.

The [recording measurements](camera-recovery.csv) leave unavailable fields blank for interrupted clips. Both full recordings included the initial picture plus every sample admitted by the recording queue. Neither queue overflowed. The longest network reads exceeded 900 ms on both phones. Each full recording had fewer pauses over 250 ms than in the build 24 replay, but the total time beyond that threshold rose on both. One run under varying load cannot establish a change in performance. These trials do not measure live gameplay or identify where each pause originated.

These build 25 runs did not exercise power loss, interruption during the final MediaStore update, revoked media access, physical folding during recording or low space on real handsets.

## Live build 25 on both runners

After the replay tests, both handsets recorded live gameplay using the final build 25 source and a separate test relay. See the [TCP comparison](camera-tcp.md) for the 28 recordings, the repeated Vodka windows, and the limits of attributing a delay to the network. We removed the verified temporary clips and preview packages and confirmed both original applications remained installed.

## Blocked saves and finalization · build 27

**December 28, 2026.** Camera Pro keeps the encoded frames in an app-private draft until the MP4 is ready. If Android refuses access to Movies, build 27 explains how to retry or keep that draft. Older builds suggested checking storage even when Android returned an access error. If a second attempt fails before the previous dialog has closed, the app waits for focus before showing the choices again.

![Camera Pro dialog explaining that Android blocked access to Movies and offering Later or Try again](images/clip-denied.png)

### Android 16 results

The [emulator test](../android/tests/camera_emulator.py) paired the signed build 27 app through the local relay. A [separate test component](../android/tests/clip-store/ClipTest.java) intercepted recorder file operations. The app used its normal encoder and a real MediaStore. In each case FFmpeg decoded the recovered MP4 and the test checked the viewfinder crop, timestamp order and motion. The clips contained 12 distinct marker positions each.

| Failure during save | Result after retry or restart | Decoded frames |
| --- | --- | ---: |
| The test redirected one non-truncating open to a video entry created by the Android shell. Android refused access with a SecurityException. | **Try again** saved the draft to a new entry owned by the app. | 29 |
| Android stopped the app just before the final update. | The unfinished file was still pending. **Recover** produced one public clip and cleared the pending file. | 29 |
| Android stopped the app just after the final update, before it recorded the Last clip shortcut. | **Recover** kept the existing MP4 with the same SHA-256 and created no duplicate. | 28 |
| The test injected a SecurityException at the final update twice. | The recovery dialog returned on the second failure. **Later**, restart and **Save clip** recovered the recording. All three earlier files retained their digests. | 29 |

The force-stop checks pause the recorder before or after the Android call, then stop its process from the emulator controller. They leave a crash inside the media provider or a power failure untested. The redirected open exercised a real access refusal on an entry the app did not own. The update failures were injected. The test did not revoke access to an app-owned file on a physical Fold7 or REDMAGIC.

The build 26 to 27 upgrade kept the existing connection settings, the original 24-frame video, its digest and its playback details. Build 27 then passed manual recording, volume-key stop and hold suppression, a change of camera route, rejection of untagged frames, and a background save.

### Storage and file checks

With about 48 MiB free in the virtual data partition the recorder stopped and saved 26 frames. Both the screen button and the volume key refused new recordings. Freeing space allowed a new 24-frame clip. A separate emulator had a file blocking creation of the Movies/iFruit directory. Saving and the first retry failed. Removing the obstruction allowed the next retry to save 25 frames.

Across the four final suites, FFmpeg decoded [11 MP4s containing 294 frames](clip-save-27.csv) with strict error detection. One clip was made before the upgrade. All files contained one silent 512 × 512 H.264 track, with timestamps increasing from zero. The emulator printed decoder warnings during playback. The in-app replay, frame checks and independent file decodes passed.
