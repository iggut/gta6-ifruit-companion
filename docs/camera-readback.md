# PengVIn camera readback

**Reusing a completed GPU buffer reduced allocation time on both phones' test runs.** In the Fold7 session, the two fresh-allocation recordings had six pauses over 250 ms. Neither reuse recording had one. In the REDMAGIC session all four clips stayed below that threshold. These results support making reuse available in the optional PengVIn renderer helper. They do not establish a general Wi-Fi fix or a benefit on Vodka.

The [PengVIn exit follow-up](pengvin-exit.md) tracks Back presses, game ticks and returning portraits on REDMAGIC with buffer reuse on and off.

[Enable the helper](guide.md#optional-renderer-helper) · [Original investigation](camera-timeline.md) · [Relative timings](camera-readback.json.gz) · [Repeat the experiment](../scripts/benchmark/README.md#pengvin-camera-readback)

## What changes for players

A compatible renderer keeps one square image and its mapped buffer available for the next camera capture. A request can use them only after GPU completion and the CPU consumer have finished, and only at the same size and on the same Vulkan context. A busy or incompatible pair causes a fresh allocation. The spare expires after two idle seconds. The same rules cover other eligible single-region square grabs from 128 to 2160 pixels per side.

There is no change to pairing or the Android app. To compare with fresh allocation, launch the patched game with `IFRUIT_CAMERA_READBACK=0` in its environment. Remove the variable and relaunch to restore reuse. With `IFRUIT_CAMERA_TRACE=1` the renderer logs the allocation and reuse counts at idle. The per-picture benchmark probe is separate from the packaged patch.

## Current PengVIn helper on build 73

**Check the actual executable.** An older version of the renderer helper selected `d0ee89f12dca-f6fc5f24-ifruit-40befe5ada15` on this machine. That binary (`f89f3c62dfa8`) contained the page capture and phone view changes. It lacked the camera reuse and post-paint patches. This includes the [previous smooth repeat](long-recording.md#four-minute-pengvin-repeat). The version suffix alone did not tell us which patches applied.

On PengVIn unstable `d0ee89f12dca`, the upstream launcher now makes its phone picture module visible within its crate and starts a capture worker before submitting GPU work. The previous patch context no longer matched. The updated helper preserves both changes. The [helper commands](../pengvin/ifruit-companion/README.md#automatic-updates-on-linux) let you check for camera reuse markers, activate the helper and switch back to stock.

We built the new executable (`60066029abc4`) from a private copy of the same unmodified source with all four packaged patches. The helper selected the new build, kept it selected on a second sync and restored the unmodified executable in a disposable profile. The same patches also applied, were recognized on the second check and reversed cleanly on copies of `921253f5`, `0c69f3a9`, `d99fc845`, `ea4357c8` and `8462b442`. On `772690b0` only page capture and camera readback applied. Those older revisions received source checks only in this comparison.

We tested the same executable twice on Linux, first with `IFRUIT_CAMERA_READBACK=0`, then with `IFRUIT_CAMERA_READBACK=1`. Both processes had `IFRUIT_CAMERA_TRACE=1`, the same copied save, VISE, Palmshift, VICEHUSTLING and Companion libraries, frame generation off, 1920 × 1080 output and a 15,391 MiB memory limit. The desktop issued the same recorded REDMAGIC movement over 20 alternating six-second sections in each run. The separate REDMAGIC build 73 preview received game video over router Wi-Fi. A local viewer logged game publication times before Wi-Fi delivery. Both recordings include setup and stop time outside the 120-second replay.

| Buffer reuse | Desktop publications | Longest desktop interval | Decoded frames | Phone p95 interval | Longest phone interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 2,967 | 76.32 ms | 2,850 | 64.04 ms | 93.08 ms |
| On | 3,020 | 77.15 ms | 2,957 | 60.17 ms | 90.50 ms |

Both runs sent all 6,280 commands. Both 122.45-second MP4s matched the phone hashes, decoded fully and had zero intervals over 250 ms. The idle trace for the entire reuse session counted one allocation and 7,119 reuses, including time outside the replay. These are intervals on two independent clocks. They cannot measure touch latency.

The earlier [stalls](long-recording.md#four-minutes-without-the-renderer-helper) did not recur. Full memory stalls for the game totaled 0.94 ms with reuse off and 0.24 ms with it on, while system-wide totals were 6.48 and 6.27 seconds. We excluded a first attempt interrupted by button presses. Warm-up time and camera paths differed, and we ran each setting once. These results confirm the helper worked. They cannot establish a speedup or rule out stalls under pressure.

**Physical controls.** In a separate live check with reuse on, the REDMAGIC tester confirmed that the view moved and settled with a slow turn, Volume Up showed Save and Retake and Volume Down stopped recording. The phone trace showed the photo controls and recording in separate samples. It did not resolve the precise timing of the button presses. The 9.12-second clip matched its on-device hash and decoded 218 frames with motion. The longest interval was 88.75 ms. The media volume overlay appeared during the session and the level measured 11 out of 15 before and after. This was the separate preview app. The signed production APK has its own emulator upgrade check.

## Eight recordings on December 29, 2026

We used two disposable PengVIn 0.3.3 sessions on Linux, each starting from a copy of the same save. The instrumented runner was built from `921253f5386f` with the existing renderer changes. The packaged companion plugin ran at 1080p with frame generation off. The local model service was paused during each game. No desktop kernel or router settings changed.

The Fold7 used Standard pacing and REDMAGIC used Early. We confirmed each setting on the phone. Both used the secure Wi-Fi connection through the router. There was no ADB port forwarding. Debugging used wireless ADB on Fold7 and USB on REDMAGIC. The diagnostic Android preview used build 53 recording code and a separate package name.

Each recording used eight alternating six-second replays of that handset's previously measured rotation in a nighttime parking lot. The desktop issued the recorded look commands to the game locally. The actual moving game feed went to the phone over Wi-Fi. The phone recorded the viewfinder and saved a silent 512 × 512 H.264 MP4. The view and camera route stayed active between takes. Each phone reversed the other phone's mode order. This is a paired capture and recording test. It cannot measure live sensor response, LCD or OLED scanout, or Android-to-PC screen sharing.

| Take | Buffer | Grabs | Acquire p95 (ms) | Total p95 (ms) | Game stalled (ms) | Frames | Changed pairs | Pauses | Longest (ms) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 1 | Reuse | 1,117 | 0.001 | 19.11 | 0.1 | 1,096 | 114 | 0 | 90.72 |
| Fold7 2 | Fresh | 1,010 | 5.193 | 20.50 | 1102.6 | 967 | 116 | 4 | 941.99 |
| Fold7 3 | Fresh | 1,085 | 7.223 | 19.75 | 140.2 | 1,060 | 97 | 2 | 286.89 |
| Fold7 4 | Reuse | 1,163 | 0.001 | 18.68 | 0.0 | 1,108 | 122 | 0 | 183.20 |
| REDMAGIC 1 | Fresh | 1,125 | 2.234 | 19.54 | 9.2 | 1,051 | 193 | 0 | 92.46 |
| REDMAGIC 2 | Reuse | 1,136 | 0.001 | 18.53 | 0.4 | 1,066 | 159 | 0 | 105.66 |
| REDMAGIC 3 | Reuse | 1,174 | 0.001 | 18.23 | 0.3 | 1,101 | 137 | 0 | 95.42 |
| REDMAGIC 4 | Fresh | 1,135 | 2.163 | 19.32 | 0.0 | 1,052 | 136 | 0 | 103.53 |

The desktop columns cover the 48-second pan. Grabs count successful on-time completions by start time. Acquisition includes allocating or retrieving the GPU image and CPU-readable buffer. Total time includes submission, worker startup, fence wait and the CPU callback. The p95 of the total comes from each grab's summed duration. Game stalled is the increase in the game cgroup's memory PSI full counter across the samples bracketing the pan, rounded to 0.1 ms. A value of 0.0 can include a small nonzero interval. This is a measure of memory pressure, separate from game frame time.

The video columns cover the entire recording, including the short checks around each pan. We verified the SHA-256 digest of each handset export, decoded all 8,501 frames across 408.45 seconds, and matched the packet times to the recorder's selected samples. Changed pairs count adjacent 32 × 32 grayscale thumbnails differing by more than three levels on average. Pauses count adjacent presentation timestamps strictly more than 250 ms apart. No recorder queue overflowed.

## Where the pauses occurred

All 4,590 completed grabs in the reuse windows used the spare. All 4,355 control grabs allocated fresh buffers. The warm-up period before each recording excludes initial allocation and mode switching. On REDMAGIC a faster acquisition translated to roughly one millisecond lower p95 total readback time. There was no consistent reduction in the longest saved-video interval.

The local observer saw every distinct publication received by either phone. Of 9,466 phone arrivals, one was an unsampled repeat of the previous publication during Fold7 take 2. Both desktop and handset traces contain the repeat. Counting it as a new picture would hide part of the longest pause. The relay retained its last 4,800 decisions per session and evicted 1,981 and 1,585 respectively. All retained decisions matched observer stamps. The comparison uses the observer across the whole recording.

Each of the six long MP4 intervals contained a gap above 250 ms in the observed desktop publications. Those six desktop gaps totaled 2.515 seconds. Approximately **1.993 seconds** overlapped an acquisition during the measured pans. One gap began before the pan. To align publication time with the host monotonic clock we use the smallest observed arrival minus publication time in each take. Delivery takes time even on the same machine, so the overlap is an estimate. No handset clock synchronization is assumed.

The largest allocation was 905.62 ms in the take with a 941.99 ms video gap. The game group accumulated 1.252 seconds of memory stalls over the four fresh windows and less than 1 ms over the four reuse windows. Background memory use varied, and only one session per phone ran. Test longer sessions, different scenes, GPU resets and other drivers before treating desktop stalls as resolved. The [Vodka delivery gaps](camera-timeline.md) remain a separate investigation.
