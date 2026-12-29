# PengVIn camera pauses and memory pressure

**Changing the RAM reservation alone is not a reliable fix.** The game stayed below both tested memory ceilings. We saw fewer memory stalls with a larger allowance in this session, but delivery to the phone could still pause. Keep the launcher's normal settings unless you are running a controlled comparison.

## Which recording paused?

Use **Last clip** to inspect the two videos after [saving a PC copy](camera-pro.md#save-a-second-video-from-the-pc). When the PC video includes movement missing from the phone, use [Review PC copy](camera-match.md). If both files held a picture at the same time, check game frame pacing and the [optional renderer helper](camera-readback.md). Neither recording can supply pictures that were never captured.

In the third take below, both recordings had a 349 ms gap before the scripted pan. The phone also had a 311 ms gap at 39.15 s. The PC recorded six intermediate pictures during the second pause. Build 62 only looked at the longest interval and missed the second one. This is the case covered by the build 63 comparison change.

## Four recordings on December 29, 2026

The same stock Linux PengVIn executable and packaged build 62 plugin ran twice with copied saves, 1080p and frame generation off. The Galaxy Z Fold7 ran a separate preview verified against the signed app's code and resources. Both the host and phone used router Wi-Fi with no ADB forwarding. The local model was paused during both launches. The only intended settings change was the RAM reservation. Each launch used two takes with the same scripted turns, with a target duration of 45 seconds per take.

| RAM reserved for other applications | Game ceiling (MiB) | Take | Full memory stalls in game (ms) | Longest observed publication interval (ms) | Phone gaps | PC gaps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 14 GiB | 17,439 | 1 | 20.74 | 87.41 | 0 | 0 |
| 14 GiB | 17,439 | 2 | 7.65 | 76.72 | 5 | 0 |
| 18 GiB | 13,343 | 1 | 474.45 | 178.76 | 2 | 1 |
| 18 GiB | 13,343 | 2 | 431.28 | 172.01 | 1 | 0 |

The two rightmost columns count intervals strictly over 250 ms across the full MP4 files. The observer and pressure columns cover the scripted movement only, about 41 seconds within each file. We checked the handset file hashes and decoded all eight movies. No pan hit the title group's memory.high or memory.max limits or recorded an out-of-memory event. Sampled memory use peaked at 6,179 MiB across the pans. We ran both 14 GiB takes before either 18 GiB take. The scenes differed in traffic and visible motion, and the second take with 14 GiB reserved had fewer image changes. These observations cannot separate memory policy from launch order, desktop load or scene changes.

## Repeating the check

Use the [benchmark instructions](../scripts/benchmark/README.md#pengvin-memory-limits-during-camera-pro) with a private title scope. Linux pressure counters should come from the game process's group. The separate launcher process has its own counters, and system-wide pressure includes background work. Count limit events independently. A stall can occur without a limit event. Repeat the two settings in reverse order before drawing conclusions about memory policy.
