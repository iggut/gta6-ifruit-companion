# Review the same moment in the PC copy

Open **Camera → Last clip** after saving [both versions](camera-pro.md#save-a-second-video-from-the-pc). If the phone held a frame longer than 250 ms, look below the PC copy’s timing. **Review phone gap in PC copy** starts playback up to one second before the corresponding moment in the PC video. In build 63 the app chooses the **longest gap with extra PC pictures**. The time beside the count refers to the phone recording. A larger pause may appear in the timing summary if both files held the same picture. Close the player to compare the original. The regular playback buttons still start at the beginning.

| Build 63 comparison | Build 63 with 200% text |
| --- | --- |
| ![The PC copy includes nine frames during the shorter phone gap at 0:02.84. Both videos have a longer pause.](images/compare-63.png) | ![The frame count and two-line Review phone gap in PC copy button at 200% text size](images/compare-63-large.png) |

A frame count alone cannot establish whether the scene changed. Watch both versions before deciding which to keep. The shortcut plays a separate file. It leaves the original and live stream unchanged.

See the [build 63 in-game checks](camera-rc1.md) for examples with and without extra PC frames on Fold7 and REDMAGIC.

## When both videos pause

One 45.83-second [Fold7 recording on PengVIn](camera-pressure.md) had two pauses. Both files held a picture for 349 ms near the beginning. At 39.15 s the phone held a picture for 311 ms while the PC saved six more pictures. Builds 61 and 62 checked only the first pause and offered no shortcut. Build 63 skips shared pauses when another interval has extra pictures. It still reports the full timing of each recording.

## Pausing playback

In build 61 the paused image could be ahead of the clock. A test showed the PC picture from 2.16 seconds while the clock still read 0:01. The player had kept the last quarter-second update. Build 62 reads the player position again when you pause or open **Details**. The clock displays whole seconds. When you drag the slider, it follows your finger.

## How the app matches the videos

The first frame on the phone is a snapshot of the live preview. The PC copy starts with the first picture the relay returns. Using the same player time in both files can miss the scene.

1. With PC copies enabled, the app keeps up to 2,048 timestamps per track in 32 KiB of arrays. It retains full game timestamps for the phone and relative microseconds for the saved video timelines. A mismatched sample count, an out-of-range time or a difference above 1 ms between the encoder and the saved MP4 disables the shortcut. Each video can still be saved.
2. The app checks each phone interval over 250 ms. Both ends need known game timestamps. The PC copy has to span the entire interval and contain at least one picture strictly inside it. Pictures at the endpoints do not count.
3. The longest eligible interval wins. A tie goes to the first one. The app subtracts the first PC publication time from the start of the selected gap. It saves the two playback positions and the frame count with the pair’s existing shortcuts.
4. A recovered draft without its live index has no match. Older saved matches still open at their original location. The separate [Review gap](camera-review-54.md) control continues to use the longest interval in the selected video.

## What the tests showed

### Physical phones on router Wi-Fi

We replayed the [300 archived Vodka pictures](camera-class.md) at 25 pictures per second to the two phones through a test relay. It stopped forwarding live pictures for 1.20 seconds after adding them to the PC buffer. Each connection had its own clock. Both phones used separate preview packages verified against the executable and resources of the signed build. The desktop and phones used Wi-Fi. Test control used wireless ADB for the Fold7 and USB for REDMAGIC, without forwarding or reverse mappings on either phone.

| Handset | Original / PC frames | Phone gap (s) | Corresponding PC interval (s) | Pictures inside | Paused clock |
| --- | ---: | ---: | ---: | ---: | ---: |
| Galaxy Z Fold7 | 351 / 419 | 8.524–9.764 | 8.480–9.720 | 30 | 0:08 |
| REDMAGIC 9 Pro | 347 / 421 | 9.075–10.315 | 8.680–9.920 | 30 | 0:08 |

Both shortcuts opened the PC player. We paused it soon after opening and checked the whole-second clock. We verified the four file hashes after transfer and decoded every picture. Each PC copy had 40 ms intervals. Each original had three intervals over 250 ms. Only the longest on each phone was the intended interruption.

The independent [picture comparison](../scripts/benchmark/clip_offset.py) matched 274 distinct pairs on the Fold7 and 262 on REDMAGIC. The median offsets were 44.39 and 395.37 ms. We also matched the four seconds of decoded pictures immediately before and after each gap separately. Both boundaries agreed with the count on each screen. This replay tests navigation through recordings. It cannot identify a Wi-Fi bottleneck or predict frame delivery during gameplay.

### Disposable Android 16 emulator

The signed build recorded a moving yellow marker. A gap from 2.853 to 3.653 seconds in the phone file matched 2.800 to 3.600 seconds in the PC copy. Nine distinct intermediate marker positions were present. The control opened the PC player and pausing shortly afterward showed 0:02. At 200% font size all three buttons were reachable by scrolling with at least 48 dp of visible height.

After an interrupted transfer, a recovered 1.28-second PC copy ended before the 8.37-second original’s longest gap. The shortcut was absent. Both files played independently. Removing only the copy in the test emulator left the original playable.

## Repeat the checks

Follow the [Android test setup](../android/README.md#tests). Use the matching pinned APK from this checkout. Run one emulator at a time.

```bash
bash android/tests/run.sh
export IFRUIT_TEST_BUNDLED_APK=1
python3 android/tests/source_copy_emulator.py --tail
python3 android/tests/source_copy_emulator.py --shared-gap
python3 android/tests/source_copy_emulator.py --recover
```
