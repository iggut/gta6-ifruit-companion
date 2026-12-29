# Camera Pro recording comparison on build 63

**Use the PC copy when it has pictures the phone missed.** In these four stock Vodka recordings the PC kept capturing while the phone paused. On PengVIn the same long pauses appeared in both files. The app correctly withheld the shortcut for those shared pauses. These results describe eight recordings on one desktop. They do not predict how often either runner will pause.

To check your own footage, enable [Also save a copy from the PC](camera-pro.md#save-a-second-video-from-the-pc) before connecting. After recording, open **Last clip**. If **Review phone gap in PC copy** appears, play the suggested moment and compare the two files before deciding which to keep. Extra frames can show a stationary scene. Neither file replaces the other.

## Results over router Wi-Fi

A gap means more than 250 ms between consecutive video frames. The final column counts PC frames inside the longest phone gap that the app offered to review. A dash means the app showed no count.

| Runner | Phone | Take | Phone duration (s) | Phone gaps | PC gaps | Longest phone interval (ms) | Longest PC interval (ms) | PC frames at review point |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| PengVIn | Fold7 | 1 | 45.09 | 1 | 1 | 285.48 | 285.48 | — |
| PengVIn | REDMAGIC | 1 | 44.87 | 12 | 12 | 392.73 | 392.73 | — |
| PengVIn | REDMAGIC | 2 | 45.06 | 3 | 3 | 305.59 | 305.59 | — |
| PengVIn | Fold7 | 2 | 45.61 | 0 | 0 | 191.21 | 191.21 | — |
| Vodka | Fold7 | 1 | 46.04 | 12 | 0 | 452.31 | 66.91 | 11 |
| Vodka | REDMAGIC | 1 | 45.04 | 14 | 0 | 446.91 | 71.21 | 11 |
| Vodka | REDMAGIC | 2 | 44.93 | 8 | 0 | 377.79 | 55.78 | 10 |
| Vodka | Fold7 | 2 | 45.63 | 9 | 0 | 418.03 | 69.88 | 10 |

[Measurements in launch order within each runner](camera-rc1.csv) include the full recording durations, frame counts, timing of the scripted motion, memory pressure and camera exit checks. On both runners, the Fold7 ran first and last, with two REDMAGIC takes in between.

- **Stock Vodka** — The four PC files had 330 frames inside 43 long phone intervals. During scripted movement, the longest observed interval between game publications was 47.59 ms. The whole title group spent at most 0.05 ms per pan stalled on memory. A recording gap alone cannot separate network delays from handset scheduling or recording delays.
- **PengVIn** — No PC frame fell inside any of the 16 long phone intervals. During the first REDMAGIC pan, the observer saw 12 intervals over 250 ms and the title group spent 4.71 seconds stalled on memory. During the second it saw two such intervals and 1.85 seconds of memory stalls. The [memory pressure comparison](camera-pressure.md) explains why these coincident stalls do not establish a cause. The phones ran at different times under different conditions.
- **Return to the game phone** — All eight exits rejected a command for the closed camera with HTTP 409. The desktop observer received the returning portrait within 193–267 ms. This measures delivery to the observer. It excludes drawing on the handset.

## Test scope and checks

The Linux tests used the plugins from [RC1](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v1.0.0-rc.1). PengVIn ran natively and stock Vodka ran under Proton Experimental. Each handset ran an isolated Android preview with the matching build 63 payload. No existing phone app was replaced. Each recording used one handset over router Wi-Fi without ADB forwarding. The optional PC recording limit was set to 60 seconds. The test panned the in-game camera for about 40–42 seconds during each recording. This exercised neither physical motion nor the phone cameras.

The tests verified transfer hashes, decoded all 16 H.264 files and checked their presentation timestamps. To compare files with different start times, the analysis aligned matching timestamp sequences and checked matching pictures at 32 × 32 in grayscale. It excluded PC frames within 1 ms of either endpoint of a phone gap. All four displayed counts agreed with this independent check. The CSV uses zero for an absent review count. Full-file gaps include time outside the scripted pan. Observer and Linux memory-pressure measurements cover the pan only.

One interrupted Fold7 capture on Vodka was excluded and repeated. A PengVIn attempt needed another trip to the phone home screen before recording could start. One fresh Vodka profile also needed a [startup retry](vise-startup.md#when-startup-stops-during-phone-setup). The camera tests do not establish native Windows gameplay, in-place APK upgrades, touch latency or battery life.
