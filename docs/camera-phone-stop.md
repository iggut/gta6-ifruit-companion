# What gets saved when you tap Stop

A delayed picture can reach Android after you tap **Stop**. A game stall can also leave the camera without a new picture to send. The first case is sometimes recoverable. The second leaves a pause in the movie.

## How the recorder chooses the last picture

Build 58 detached the phone recorder at Stop. The [paired recordings](camera-render-gap.md) showed that two phones could both lose nearly 0.8 seconds of a six-second shot. No encoder queue overflow occurred.

Starting in build 59, a manual Stop freezes the timer and the PC copy request. If the last selected picture is at least two recording intervals behind, Android checks for recent, continuous publication timestamps from the same Camera screen. It uses the best observed delivery time in the recent history, leaving one frame interval of margin. This estimates a conservative upper bound in the game's clock. It cannot establish the exact physical time of a tap or the age of the displayed picture.

For up to one second, the recorder can accept previously published pictures within that bound. Their presentation times must fit inside the original recording. An out-of-range picture, changed screen, clock reversal, missing timestamp or lost stream ends the wait. The encoder can finish even if the socket stays silent. Automatic stops still detach immediately. No new recording starts and no duplicate pictures are generated. The optional PC copy keeps its original independent range and recovery rules.

## Why file length also changed

On stock Vodka, the fourth paired run with build 59 saved a REDMAGIC picture at 5.989 seconds. Its interval from the preceding picture was 254 ms. The MP4 held the last picture for another 254 ms and reported a length of 6.244 seconds. On Fold7, the corresponding final hold was 152 ms. Both files had genuine pictures inside the requested window.

Android's [MediaMuxer documentation](https://developer.android.com/reference/android/media/MediaMuxer#writeSampleData(int,java.nio.ByteBuffer,android.media.MediaCodec.BufferInfo)) explains how MP4 infers the final sample duration. Build 60 writes an explicit end timestamp one nominal 30 Hz interval after the final picture. It leaves the earlier frame intervals untouched, including any gaps. This also applies when publishing a recovered draft or a PC copy. Existing saved videos keep their original timing.

## Paired Wi-Fi checks

The Fold7 and REDMAGIC 9 Pro recorded the same moving game view at the same time. Each row covers five paired runs, ten six-second clips total. Stock Vodka 0.9.0-rc.2 and experimental Bogdy VIctory AMD fac3da1a ran under Proton Experimental with VISE 0.9.8. A third, local observer recorded publication times.

| Android preview | Game | MP4 duration range | Clips with late pictures | Recovered pictures | Largest gain | Clips with a gap over 250 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 59 | Stock Vodka, cold launch | 5.934–6.244 s | 2 | 3 | 254 ms | 3 |
| 60 | Bogdy, cold launch | 5.937–6.029 s | 4 | 12 | 520 ms | 9 |
| 60 | Stock Vodka, warm launch | 5.704–6.026 s | 2 | 4 | 93 ms | 7 |

**The gain compares timestamps within one take.** It is the last admitted presentation time after waiting minus the last one at Stop. All 19 additional pictures matched desktop publication timestamps. The REDMAGIC's first Bogdy recording ended at 5.947 seconds of pictures instead of the 5.428 seconds available at Stop. Its last accepted read finished 299 ms after Stop. Each of the 20 build 60 MP4s had a 33.33 ms last frame. The three sessions used different cache and network conditions. Comparing their duration ranges cannot establish the effect of either change in isolation.

**Two build 60 files were more than 100 ms short.** On the first stock run the Fold7 saved 5.704 seconds and the REDMAGIC saved 5.747. Both gained two pictures but stopped receiving eligible pictures at the same source timestamp. A local viewer saw 12 more publications before the estimated Fold7 cutoff and 10 before the REDMAGIC cutoff. The traces cannot tell which of those pictures the relay selected for each phone or what happened on the wireless link.

**Gaps inside the movie remain.** Of the 32 build 60 gaps over 250 ms, one preceded the first timed sample. In 30 others there were additional timestamps between the saved pictures and no interval over 250 ms in the combined desktop and handset observations. This points to a need to trace individual relay decisions. It does not prove packet loss. Across the measured viewfinder windows, Linux memory pressure stalled all active tasks in the game control group for at most 0.196% of a window. System-wide full memory pressure reached 4.578%. These window averages cannot exclude a short stall.

The [build 65 paired test](camera-paired-65.md) traced each relay subscription on stock Vodka. All 15 long recording intervals overlapped slow socket writes. The earlier sessions lack the individual traces needed to assign the same explanation to them.

## Reproducing the measurement

1. On a separate game profile, install the VISE kit from the local build 58 package. Verify the plugin loaded from that profile. Use the default relay settings, with shared pacing and camera packing disabled. Pair two temporary instrumented apps using the [recording probe](../scripts/benchmark/README.md) and the normal secure QR flow. Compare the network routes on both ends and check that no ADB forward or reverse rules are active. The desktop used router Wi-Fi, as did both phones. ADB was wireless on the Fold7 and USB on the REDMAGIC.
2. Alternate connection order on successive takes. Open the in-game Camera from the confirmed iFruit home screen. Trigger the normal Record button on the first confirmed Camera picture and Stop on the same recording six seconds later. Pan in both directions during the shot. Do not enable the optional [PC copy](camera-stop.md). Leave the viewfinder open during saving. Exit afterward and check a look request with the retired ID. All 15 exits returned to a portrait picture and rejected the old request with HTTP 409.
3. Verify each MP4 after transfer and decode every frame. Check the per-picture phone log against the MP4 and the local subscriber on the same screen. The [results](camera-phone-stop.csv) include the decoded frame count, changing thumbnail pairs, gaps, timing and queue overflow. All 30 clips had movement, increasing timestamps, one silent 512 × 512 AVC track, no overflow and an explicit Stop. The desktop recording windows use the first and last timed local observations on the route. Pressure samples bracket these windows at approximately 100 ms intervals.
4. Run the command below on the [numeric evidence](camera-phone-stop.json.gz) to check the admission window and recorded packet times. The evidence excludes videos, addresses and pairing details. It uses a common offset per clip for handset and desktop publication times. It cannot replace decoding the original files.

```sh
python3 scripts/benchmark/record_timeline.py docs/camera-phone-stop.json.gz --manual-stop
```

These game tests used instrumented Android previews and the previously packaged desktop plugin. They do not establish results for PengVIn, longer recordings, simultaneous PC copies or a newly rebuilt release archive.

## Signed emulator check

A separate signed build 58 to 60 upgrade in a disposable Android 16 emulator preserved pairing, the last recording, its bytes and its details. The [camera test](../android/tests/camera_emulator.py) held a moving sequence across Stop and released the delayed pictures after the volume key command returned. The resulting file passed the packet, motion, timing and last-frame checks. Route changes and backgrounding still saved the active clip. The emulator uses a local fixture and simulated keys. This test cannot establish physical button response or live Wi-Fi performance.

The embedded build 60 APK also passed separate emulator tests for forced interruption and draft recovery, insufficient space, a blocked destination and denied or interrupted MediaStore publication. These runs used disposable storage. The [test commands](camera-pro.md#reproduction) cover each condition separately.
