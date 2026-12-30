# Camera Pro with the signed 1.0.0 app

The signed build 51 app recorded live gameplay from PengVIn on Linux and stock Vodka under Proton. On both games we saved the phone recording and optional PC copy, interrupted a separate recording, then recovered it without changing either earlier file.

**For players upgrading from 0.8.0** the app can keep the old connection. To enable the PC copy, use **Pair Android securely** in desktop setup, open that link on Android, review the address, and turn on **Also save a copy from the PC**. Confirm the new pairing. An existing HTTP connection stays HTTP until you switch it. See [recording instructions and limits](camera-pro.md#save-a-second-video-from-the-pc).

## What the checks covered

We used disposable Android 16 x86-64 emulators with the Pixel 6 profile. Each took the APK from the running game’s desktop listener. Its bytes matched the pinned app and the installed package digest matched that download. The app opened the secure QR link, paired with the actual game through the emulator’s virtual network and streamed the camera without ADB forwarding. No phone release install was changed.

We used isolated game profiles with the [local camera diagnostics packages](camera-decisions.md#diagnostic-access-and-packaging). Each runner started its own relay. The user interface test enabled the volume shortcut and PC copy, tapped **Record**, checked the red recording control, made four touch pans, then sent the Android volume-down key event. In **Last clip** it played each version, inspected **Details**, and checked that closing the player returned to the comparison.

During a second take we force-stopped the app after the pans while the recording indicator was still active. The test checked for unexpected public videos and pending files, reopened the app, selected **Recover** and **Save clip**, and played the result. It verified both earlier file hashes again. Recovery saves complete frames from the draft. The test does not establish that a force-stop preserved the very last picture.

### Upgrade and re-pairing

The signed 0.8.0 build 15 APK matched the installed package hashes on both Fold7 and REDMAGIC. In a separate fresh emulator we connected that APK to a desktop loopback test service with synthetic credentials and turned off haptics. We installed build 51 over it without clearing data. The new version reopened the video stream and made authenticated status requests without re-entering the settings. Haptics remained off on the new secure pairing screen. The old test service was closed before secure pairing with Vodka.

A later fixture-only repeat missed the haptics toggle during first boot. The test now waits for two consecutive layouts with matching control positions before tapping. Two more clean-emulator upgrades passed the connection and haptics-toggle checks. These repeats stopped after reconnecting to the fixture. They contributed no recordings to the table.

| Package | SHA-256 |
| --- | --- |
| 0.8.0 build 15 | `fd79661df35cebf039e114ace85cca4587a4e3cd7a2966a04b6530f08b45d84c` |
| 1.0.0 build 51 | `ba26e79f1c5b5414e8cf46da176722a72beb58089638302895f36b5c67403c02` |

## Measured results

| Game and install | Phone frames | PC copy frames | Recovered frames | Intervals over 250 ms across all three files | Longest interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| PengVIn, initial clean run | 94 | 93 | 100 | 9 | 393 ms |
| PengVIn, repeat clean run | 98 | 96 | 96 | 9 | 500 ms |
| Stock Vodka, clean run | 185 | 184 | 175 | 0 | 107 ms |
| Stock Vodka, upgrade | 196 | 195 | 182 | 0 | 75 ms |

All 12 silent 512 × 512 H.264 files matched their on-device hashes and decoded fully with FFmpeg, 1,694 frames in total. Each showed movement. Android completed playback and reported the expected frame count and time span for each file. The PC copy did not resolve the pauses seen in these PengVIn clips. Each pair had four long intervals in the original and four in the copy. Each separate recovered take had one. See the [per-file results](camera-signed.csv) for durations and timing.

The emulator reported decoder initialization and “no frame” warnings. To check for blank playback, we added a pixel check to the test after the first PengVIn run. When playback finished and the player sought back to the start, we compared its visible image with the first frame decoded independently from that file. Luma correlations on 64 × 64 thumbnails ranged from 0.9975 to 0.9998 across the nine subsequent videos. The check rejects blank images and requires at least 0.90 correlation. It verifies the returned picture at the start of the clip. It cannot detect every brief glitch during playback. Those nine videos also passed the independent longest interval, pause count and excess hold checks in **Details**.

PengVIn 0.3.3 ran on Linux. Stock Vodka ran with VISE 0.9.8 under Proton Experimental. The upgraded Android app was tested against Vodka. The recorded takes lasted about six to eight seconds. These are functional checks on a shared host with emulated input, graphics and networking. The scene and load differed. Do not use the table to rank the games, estimate Wi-Fi delays or claim hardware volume-button, native Windows or physical handset upgrade coverage. The [two-phone Wi-Fi tests](camera-decisions.md) used separate preview apps.

Both game profiles were restored. All 108 live save checksums matched. The original package paths and movie lists on both phones were unchanged. No APK was installed on either physical device in this test.

## Repeat the checks locally

The current [build 54 test](camera-seek-54.md) also checks a paused seek. Pick a scene where panning reveals a different view near the middle of the recording. A blank wall or a view that repeats the opening cannot establish whether the player moved.

Use an isolated test profile and disposable saves. Start the packaged game with a private IPv4 address reachable by the emulator, enable the Android listener and leave the in-game camera open on a scene with visible detail. The test moves the game camera and redeems a pairing code. It never edits the game installation. Supply the Android HTTPS origin shown in desktop setup. The example assumes the default Android port.

Install the [emulator prerequisites](camera-pro.md#reproduction), Android 36 default x86-64 image, Android command-line tools, Python 3.10 or later with Pillow, FFmpeg, ffprobe and zbarimg. Run from the project root.

```sh
python3 android/tests/test_live_camera.py
python3 android/tests/live_camera.py --isolated-game https://192.168.1.20:9768
python3 android/tests/live_camera.py --isolated-game https://192.168.1.20:9768 \
    --upgrade-from /path/to/trusted-0.8.0.apk
```

Run one test at a time. Use `--desktop-port` for a non-default desktop setup port. The [test](../android/tests/live_camera.py) creates a new emulator, refuses an occupied ADB serial, checks the AVD identity and removes temporary storage at exit. Use only an earlier app you trust, signed by the same key. The upgrade check uses the emulator’s host alias for a local fixture. Existing game and phone profiles are unnecessary.

### Keep the same pairing across a desktop update

Use [live_upgrade.py](../android/tests/live_upgrade.py) to test two signed packages against the same game profile. Use an isolated profile with backed-up saves, a fixed Android address and port, and a copy of each trusted APK outside the installation. The previous and current APK must differ and support the same Camera Pro shortcuts. Keep this emulator running until all three launches finish. The test uses the same prerequisites as above.

1. Start the earlier plugin and open Camera on a detailed scene. Start the test below. It checks the APK served by the game against the earlier file and pairs a fresh emulator using the desktop QR payload.
2. At the first prompt, close the game, upgrade the desktop plugin, relaunch and reopen Camera. Leave the pairing files alone. Press Enter in the test terminal. The script checks the new download, updates Android in place and opens Camera without a new QR.
3. At the second prompt, close the game and roll back **only the desktop plugin**. Reopen the same scene in Camera. Press Enter to test the newer Android app against the earlier host.

```sh
python3 android/tests/live_upgrade.py --isolated-game https://192.168.1.20:9768 \
    --previous-apk /path/to/earlier/iFruitCompanion.apk \
    --current-apk /path/to/newer/iFruitCompanion.apk --long
```

Each launch must produce a moving Android recording and a PC copy. The test fully decodes both videos and checks the file list and SHA-256 digests again after each change. The emulator and its recordings are temporary. The script never changes the installed desktop plugin itself.

- Omit `--long` for a six-file test. Use `--long` for one additional pan after the update or `--long 2` for two consecutive pans without restarting the app. Each extra take must run past 70 seconds and save only the Android video.
- Keep a well-lit landmark in view. The script checks for motion in each of the first seven ten-second intervals, including the one after the PC copy deadline. It counts adjacent 32 × 32 grayscale thumbnails that differ by more than three levels on average. Both frames must fall within the same interval.
- A dark vehicle door can fail even when the camera moves. Keep that result, check that the game responds to a swipe and try again facing a lit sign or building. Passing this check rules out entire static intervals. It cannot rule out shorter pauses. Inspect the reported longest frame interval and number of gaps above 250 ms as well.

A failure leaves the desktop at the last step you performed. Close the isolated game before using the [installer recovery instructions](installer-recovery.md#upgrading-from-rc1). This procedure exercises an Android update. Downgrading the APK or clearing app data would invalidate the test.

## Two consecutive long takes on build 65

On December 29, 2026, we ran `--long 2` with the signed local build 65 APK. **All four videos showed motion in every ten-second interval we checked.** Each saved just the Android recording past the [PC limit](long-recording.md). Every file decoded as silent 512 × 512 H.264. No frame interval exceeded 250 ms.

| Game | Take | Duration (s) | Frames | Frame interval p95 (ms) | Longest interval (ms) | Fewest changed pairs in a ten-second interval |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PengVIn | 1 | 73.30 | 1,340 | 76.89 | 189.80 | 44 |
| PengVIn | 2 | 73.44 | 1,331 | 78.69 | 187.98 | 36 |
| Stock Vodka | 1 | 74.71 | 1,888 | 60.37 | 75.16 | 87 |
| Stock Vodka | 2 | 74.59 | 1,899 | 58.76 | 89.32 | 71 |

We opened the game camera on foot and used automated horizontal swipes. A second local subscriber watched during each run. Each runner had its own disposable Android 16 emulator. The two takes ran in the same app session after an in-place upgrade from signed build 63. We used copied saves with frame generation off and paused the local model to reduce memory use. The shots, game conditions and memory pressure differed. This checks recording continuity on these setups. It cannot rank the runners or predict physical handset performance over Wi-Fi.

### What went wrong on PengVIn

- During an initial RC1 trial, 119 frames decoded in 5.95 seconds, but no adjacent pair passed the motion threshold. The view faced a dark vehicle door. We kept the failed result and repeated setup in another disposable emulator with a lit billboard in view. The passing RC1 original and PC copy each had 28 changed pairs. We kept the same threshold. See also the [earlier dark-scene trial](camera-timeline.md#pengvin-and-memory-pressure).
- After the [desktop rollback](pengvin-setup.md#manual-rc1-upgrade-in-gameplay), Android reconnected without another QR. The test process ended with status 143 before verifying the last two files. We restarted the same emulator disk. Both files were already present. We verified all six earlier hashes, decoded both rollback files and independently reproduced all eight sets of video measurements. This was a recovered verification run. The cause of the process exit is unknown.

### Stock Vodka on a fresh Proton prefix

We created an empty prefix with Proton Experimental 11.0 (20261209), then copied the game profile, saved game and populated cache into the isolated environment. VISE 0.9.8 loaded the [expected plugin](installer-recovery.md#playing-after-an-rc1-upgrade) each time. The game reported its connection at 52.92, 52.76 and 54.97 seconds from launch on RC1, the update and the rollback respectively. This single prefix reached gameplay on the first attempt. It does not resolve the [earlier intermittent startup issue](vise-startup.md) or test a cold shader cache.

### Recording evidence

[Download the measurements](live-upgrade-65.csv). The table includes the failed dark trial. Each runner then contributed eight verified videos from three launches. The `windows` column lists changed pairs for 0–10, 10–20 and subsequent ten-second intervals through 60–70 seconds. A blank entry means the clip was a short take. The `changes` column covers the whole video, including the partial interval after 70 seconds and comparisons spanning interval boundaries.

Both games served the original build 63 APK again after desktop rollback. The updated Android app stayed installed and connected with saved pairing. Both sets of earlier videos retained their hashes. All 108 files in the two original save inventories and the original desktop plugins matched their baseline hashes after testing. We used the QR data directly, injected input on emulated Android and tested actual game rendering. The [physical-phone Wi-Fi recordings](camera-rc1.md) cover a different build and environment.
