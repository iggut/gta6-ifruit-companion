# Review the same moment in the PC copy

After [saving both versions](camera-pro.md#save-a-second-video-from-the-pc), open **Camera → Last clip**. In local Android build 65, scroll to **Phone gap** to compare moments when the phone held a picture for more than 250 ms and the PC saved additional pictures.

1. The longest matching pause is selected first. When several pauses qualify, **Previous gap** and **Next gap** move in time order and wrap around. The count includes only pauses with extra PC pictures.
2. Choose **Review original**. Close the player and choose **Review PC copy**. Both start up to a second before the selected pause. The phone and PC times can differ because the recordings started at different moments.
3. To play a whole file, use **Play phone recording** or **Play PC copy**. Inside each player, **Review gap** still jumps to that file’s own longest pause, which can be a different moment.

If there is no match, the two full videos remain available. Upgrading keeps the one shortcut saved by builds 63 and 64. Those builds did not retain the other matches.

| Build 65 comparison | Build 65 at 200% text |
| --- | --- |
| ![The first of two phone gaps has nine extra frames in the PC copy. Four buttons navigate gaps and review either video.](images/compare-65.png) | ![The enlarged comparison shows separate phone and PC times with both navigation and review controls.](images/compare-65-large.png) |

## Checking playback in build 65

A disposable Android 16 emulator recorded a moving marker through a test relay. The relay withheld two intervals from the phone and a longer 1,200 ms interval from both tracks. The selector skipped the shared pause. We played each shortcut, paused the player and matched the visible marker to decoded pictures from the saved MP4s.

| Phone pause | Extra PC pictures | Phone start | Paused phone picture | PC start | Paused PC picture |
| --- | ---: | ---: | ---: | ---: | ---: |
| 800 ms | 9 | 2.864 s | 2.704 s | 2.800 s | 2.640 s |
| 560 ms | 6 | 4.784 s | 4.464 s | 4.720 s | 4.560 s |

At 200% text, all six buttons could be reached by scrolling and had at least 48 dp of visible width and height. The start columns refer to the pause in each video. Playback had already advanced when the test paused it. This measures where the player landed relative to the gap. It does not measure Wi-Fi delivery, physical buttons or playback on a specific handset.

A second emulator recorded a pair on signed build 63, then upgraded to build 65. The two MP4 hashes stayed the same and the app reconnected without a new pairing. Both shortcuts played the previously saved 800 ms pause, at 2.816 s in the phone file and 2.800 s in the PC copy. No navigation controls appeared for the second pause because build 63 saved only the first match.

We also interrupted a transfer and recovered a 1.28-second PC copy for an 8.38-second original. The shorter copy ended before the pause, so no matched playback or gap navigation appeared. Both files played, and the original remained playable after the test removed the recovered copy.

## Earlier comparison in build 63

| Build 63 comparison | Build 63 with 200% text |
| --- | --- |
| ![The PC copy includes nine frames during the shorter phone gap at 0:02.84. Both videos have a longer pause.](images/compare-63.png) | ![The frame count and two-line Review phone gap in PC copy button at 200% text size](images/compare-63-large.png) |

A frame count alone cannot establish whether the scene changed. Watch both versions before deciding which to keep. These shortcuts leave the recordings and live stream unchanged.

See the [build 63 in-game checks](camera-rc1.md) for examples with and without extra PC frames on Fold7 and REDMAGIC.

## When both videos pause

One 45.83-second [Fold7 recording on PengVIn](camera-pressure.md) had two pauses. Both files held a picture for 349 ms near the beginning. At 39.15 s the phone held a picture for 311 ms while the PC saved six more pictures. Builds 61 and 62 checked only the first pause and offered no shortcut. Build 63 skips shared pauses when another interval has extra pictures. It still reports the full timing of each recording.

## Pausing playback

In build 61 the paused image could be ahead of the clock. A test showed the PC picture from 2.16 seconds while the clock still read 0:01. The player had kept the last quarter-second update. Build 62 reads the player position again when you pause or open **Details**. The clock displays whole seconds. When you drag the slider, it follows your finger.

## How the app matches the videos

The first frame on the phone is a snapshot of the live preview. The PC copy starts with the first picture the relay returns. Using the same player time in both files can miss the scene.

1. With PC copies enabled, the app keeps up to 2,048 timestamps per track in 32 KiB of arrays. It retains full game timestamps for the phone and relative microseconds for the saved video timelines. A mismatched sample count, an out-of-range time or a difference above 1 ms between the encoder and the saved MP4 disables the shortcut. Each video can still be saved.
2. The app checks each phone interval over 250 ms. Both ends need known game timestamps. The PC copy has to span the entire interval and contain at least one picture strictly inside it. Pictures at the endpoints do not count.
3. The app subtracts the first PC publication time from the start of each qualifying interval. Build 65 saves the relative playback positions, duration and extra frame count for each match together with the last pair. The first match wins a tie for the longest pause. Saving another recording clears the earlier comparison.
4. A recovered draft without its live index has no match. Older saved matches still open at their original location. The separate [Review gap](camera-review-54.md) control continues to use the longest interval in the selected video.

## Timing replay in build 65

The [regression test](../android/tests/ClipMatchTraceTest.java) uses the [saved frame times](camera-rc1-pts.csv.gz) from all 16 files in the [eight build 63 sessions](camera-rc1.md). The four Vodka pairs produced 12, 14, 8 and 9 selectable pauses, with 330 extra PC frames altogether. The original four recommendations stayed the same. None of the 16 long PengVIn intervals produced a match. In those cases both files paused together.

The fixture stores relative MP4 presentation times in microseconds and the offset to add to each PC timeline. We checked all 15,817 timestamps against the archived files using FFprobe. The offset is the median difference in the dominant cluster of corresponding timestamps. The test reconstructs a common clock by treating times within 25 µs as the same picture. It checks every result against a separate count excluding pictures within 1 ms of either endpoint on the unadjusted samples after alignment. This tests selection and saved timing metadata. It cannot recreate the original game clock or change a previously saved clip.

## What the tests showed

### Physical phones on router Wi-Fi

We replayed the [300 archived Vodka pictures](camera-class.md) at 25 pictures per second to the two phones through a test relay. It stopped forwarding live pictures for 1.20 seconds after adding them to the PC buffer. Each connection had its own clock. Both phones used separate preview packages verified against the executable and resources of the signed build. The desktop and phones used Wi-Fi. Test control used wireless ADB for the Fold7 and USB for REDMAGIC, without forwarding or reverse mappings on either phone.

| Handset | Original / PC frames | Phone gap (s) | Corresponding PC interval (s) | Pictures inside | Paused clock |
| --- | ---: | ---: | ---: | ---: | ---: |
| Galaxy Z Fold7 | 351 / 419 | 8.524–9.764 | 8.480–9.720 | 30 | 0:08 |
| REDMAGIC 9 Pro | 347 / 421 | 9.075–10.315 | 8.680–9.920 | 30 | 0:08 |

Both shortcuts opened the PC player. We paused it soon after opening and checked the whole-second clock. We verified the four file hashes after transfer and decoded every picture. Each PC copy had 40 ms intervals. Each original had three intervals over 250 ms. Only the longest on each phone was the intended interruption.

The independent [picture comparison](../scripts/benchmark/clip_offset.py) matched 274 distinct pairs on the Fold7 and 262 on REDMAGIC. The median offsets were 44.39 and 395.37 ms. We also matched the four seconds of decoded pictures immediately before and after each gap separately. Both boundaries agreed with the count on each screen. This replay tests navigation through recordings. It cannot identify a Wi-Fi bottleneck or predict frame delivery during gameplay.

### Earlier disposable Android 16 emulator checks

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

To test the saved comparison across an upgrade, supply a signed build 63 or 64 APK from the same signing key. The test creates a new pair on the older build in the disposable emulator, then installs the bundled build.

```bash
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/source_copy_emulator.py --upgrade-match /path/to/older/iFruitCompanion.apk
```
