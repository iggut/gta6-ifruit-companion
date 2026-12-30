# Recording beyond the PC copy limit on Vodka

**The countdown applies to the extra PC copy.** Keep recording on your phone for as long as you need, subject to available storage. After the limit, build 58 shows **Original saved · PC copy limit reached** when the phone finishes saving. Open **Last clip** to review it. For both versions of a shot, stop before the countdown runs out. [Set up recording and PC copies](camera-pro.md#save-a-second-video-from-the-pc).

![REDMAGIC recording controls showing the saved original and expired PC limit](long-recording-saved.png)

## Why the message changed

On a Fold7 running build 57, the red Stop timer continued past the 60-second limit. The phone saved one playable 196.65-second video, then logged a request error. The app had queued a download announcement and sent the expired recording through its error handler. The test controller stopped near the end of the three-minute replay. We checked the visible red button and stopped the recording separately. The last few seconds include that delay.

Build 58 checks the elapsed time at Stop against the limit confirmed by the PC. Once the original is published, an expired recording skips the download prompt and reports that the original is ready. The PC can confirm 30 seconds even when the phone requests 60. A Stop exactly at the confirmed limit remains eligible. Failed setup and cancelled transfers retain their separate messages.

## What the long videos contained

All three long takes produced exactly one new silent 512 × 512 H.264 file each. Both build 58 phones showed **Phone only · PC limit reached** above the red timer at 1:05 and 2:03. Both showed the new save confirmation with **Last clip** available. Neither logged a failed PC request. The recorder reported zero queue overflows in all three takes.

| Phone and Android build | Duration (s) | Decoded frames | Frame interval p95 (ms) | Longest gap (ms) | Gaps over 250 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fold7 · 57 | 196.65 | 4,172 | 68.02 | 326.59 | 9 |
| REDMAGIC 9 Pro · 58 | 182.35 | 4,637 | 49.31 | 68.02 | 0 |
| Fold7 · 58 | 183.15 | 3,960 | 69.82 | 358.24 | 4 |

**The Fold7 still has pauses.** A second subscriber on the desktop saw 8,029 pictures during the Fold7 replay on build 58. Its largest gap was 45.6 ms. Android logged 204 camera reads longer than 100 ms and a maximum read of 330.6 ms. REDMAGIC had no reads longer than 100 ms. Its desktop subscriber recorded 7,936 pictures with a maximum gap of 50.3 ms.

The desktop measurements span the 180 seconds of movement. The Android files also include time starting and stopping. These are independent subscribers, so the figures cannot isolate a wireless hop or give a frame-by-frame delay. The builds ran at different times with different scenes and movement traces. The Android change affects the result after saving. These measurements do not establish a performance improvement.

## Short recording after the deadline test

After the long Fold7 take, REDMAGIC recorded the game again on the same second launch. This time we stopped before the deadline. The phone saved a 20.33-second original with 519 frames and a 20.30-second PC copy with 518. Both decoded fully, showed movement and had no gaps over 250 ms. Each file was pulled from the handset and checked against its SHA-256 digest.

## Signed APK and installation

The [30-second test](../android/tests/source_copy_emulator.py) used the bundled, signed build 58 APK with the local relay on a disposable Android emulator at 200% font size. The [limit notice and Stop timer](long-recording-large.png) remained readable. The original decoded to 418 frames over 33.35 seconds. We required an encoder completion log from the app and rejected both a PC copy failure and an unexpected PC copy. This was a separate loopback test.

Two package builds matched across all nine artifacts. The upgrade from the previous local build, rollback, reinstall, removal and restore passed on disposable PengVIn, stock Vodka and Bogdy profiles on Linux. Only stock Vodka ran these in-game recordings. Native Windows installation remains unverified.

## REDMAGIC build 73 on stock Vodka

We recorded game footage on REDMAGIC 9 Pro over router Wi-Fi with a separate build 73 preview. Its code and assets matched the signed APK. We used the same [stock Vodka session](phone-mods.md#palmshift-touch-on-stock-vodka) with all three touch integrations active. After leaving the truck we opened Camera on foot. The desktop replayed three minutes of motion by alternating the direction of six seconds of previously recorded REDMAGIC movement.

The test harness could not read the Android UI hierarchy at the planned stop. We tapped the visible Stop control after the replay, so the recording includes extra time at the end. The silent 512 × 512 H.264 file lasted 210.47 seconds. All 3,792 frames decoded. The 95th percentile frame interval was 118.19 ms. We counted 46 gaps over 250 ms, with a longest interval of 402.22 ms. We verified the file against its SHA-256 on the handset. The [per-minute results](recording-73.csv) count intervals by the later frame's timestamp. A changed pair means the mean absolute difference between consecutive 32 × 32 grayscale thumbnails exceeded three levels. This is one recording. We did not compare a PC copy, measure live display latency or test hand motion or physical buttons in this run.

## How we checked the recordings

We launched stock Vodka twice under Proton Experimental on Linux on December 29, 2026. Both launches used a private display, a copy of the same story save, a character on foot, frame generation off and the normal camera stream. The desktop and phones used router Wi-Fi without ADB port mappings. The Fold7 used wireless ADB and REDMAGIC used USB. Diagnostic screenshots over wireless ADB could add traffic on the Fold7. The local model service was paused during gameplay.

The first launch used the packaged VISE plugin with build 57 (SHA-256 prefix `b3bb781042cec270`). The second used the rebuilt package with build 58 (`4fa3bcf4cc88bdc0`). Each handset ran the app under a separate package name and signing key to protect the existing installation. We compared its sources, resources and manifest against the project. The second launch used fresh pairing.

Each three-minute replay alternated the direction of a six-second section of that handset’s previously recorded movement. The desktop sent the commands locally. The game video went to the phone over Wi-Fi. This tests sustained recording, excluding live hand movement and mechanical button operation.

We checked for one silent 512 × 512 H.264 stream, a leading keyframe, strictly increasing timestamps and successful decoding of every frame. Each recording had movement in all three intervals, including at least 196 changed pairs in its last interval. A pair counts when the two 32 × 32 grayscale thumbnails differ by more than three intensity levels per pixel on average. The final interval includes any extra time spent stopping. The build 57 desktop columns are blank because the interrupted controller did not preserve the exact replay window.

[Per-minute measurements](long-recording.csv) · [Relative times and motion data](long-recording.json.gz) · [Repeat the checks](../scripts/benchmark/README.md#long-camera-pro-recordings)
