# Where paired Camera Pro recordings paused on Vodka

**The desktop kept producing pictures during all 15 long pauses in the saved videos.** Across those pauses, the relay spent 4.89 of 5.01 seconds (97.6%) between picture selections in socket writes that took at least 32 ms. Android had no recording queue overflows. The recorder could only save pictures that reached the phone.

For an important shot, start with one viewer. If a second phone needs the live view, try a short pan and check **Last clip → Details** on both phones. The [PC copy](camera-pro.md#save-a-second-video-from-the-pc) can preserve pictures that a phone missed. This test used the standard per-viewer settings and phone recordings only. It does not compare PC copies, viewer counts or [optional bandwidth sharing](camera-pro.md#two-phones-on-the-same-wi-fi).

[Clip results](camera-paired-65.csv) · [Individual pauses](camera-paired-65-gaps.csv) · [Numeric traces](camera-paired-65.json.gz) · [Reproduce the results](../scripts/benchmark/README.md#paired-camera-delivery-on-build-65)

The [build 67 follow-up](camera-window.md) measured the desktop TCP counters during a new set of paired takes. Those counters were unavailable for the recordings below.

## Six simultaneous takes

Both phones recorded the same moving game view for approximately six seconds per take. A gap is an interval strictly over 250 ms between consecutive MP4 picture timestamps. Timing uses the saved video, so it can differ from the spacing between pictures arriving at the handset.

| Phone | Recorded frames | Gaps by take, 1 through 6 | Longest gap | File durations | Pictures recovered at Stop |
| --- | ---: | --- | ---: | ---: | ---: |
| Fold7 | 803 | 2, 3, 0, 1, 1, 0 | 435 ms | 5.871–6.027 s | 6 |
| REDMAGIC 9 Pro | 802 | 2, 3, 0, 1, 1, 1 | 394 ms | 5.777–6.027 s | 9 |

All 12 files passed transfer hash, decode and timing checks. Each had one silent 512 × 512 H.264 track and at least 60 changed pairs of adjacent thumbnails. All 2,549 logged phone receipts matched the independent desktop observer. In four movies the [manual Stop window](camera-phone-stop.md) admitted another 15 pictures within the original recording range. The largest gain was 396 ms on Fold7 in take 5. The final admitted read finished 589 ms after Stop. That file was still about 129 ms short. The second REDMAGIC file was about 223 ms short despite gaining 202 ms.

## What the relay saw

For each gap, we located the two saved pictures in the phone's recording log. We used their publication timestamps to find the corresponding relay selections. On the relay clock we measured the interval between the selections and how much of it overlapped slow writes on that connection. Each overlap is clipped at both endpoints. A socket write can contain part of a picture or span multiple records.

| Phone | Gaps | Between selections | Overlap with slow writes | Skipped by pacing | Replaced in queue | Discarded as stale | Received but unsampled |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fold7 | 7 | 2,275.3 ms | 2,273.4 ms | 27 | 47 | 13 | 0 |
| REDMAGIC | 8 | 2,732.9 ms | 2,614.2 ms | 24 | 49 | 28 | 3 |

Across the 15 gaps, the largest step in the independent desktop publication timeline was 34.4 ms. Of 191 intermediate pictures counted per phone, the relay skipped 188 and Android received the other three without encoding them. Every intermediate picture had a matching decision. Twelve gaps had no intermediate picture selected for delivery. There were no cases of an intermediate selection missing from the phone log.

**Fold7 take 4** illustrates why arrival spacing alone is misleading. The saved pictures were 435.4 ms apart. The relay selected them 433.6 ms apart, with 433.3 ms of that interval overlapping slow writes. Android logged the two pictures just 0.58 ms apart. The MP4 preserved the gap in the game timeline even though the two pictures reached the recorder in quick succession.

Slow writes covered 82.95% to 99.96% of each affected selection interval. The 97.6% figure across all intervals weights longer selections more heavily. These totals count concurrent phone waits separately. They describe work on the two connections, so they can exceed elapsed wall time. This measurement cannot distinguish receiver delays, OS buffering, link contention or radio loss. It also cannot explain the [earlier build 60 gaps](camera-phone-stop.md#paired-wi-fi-checks) individually.

## Scope and checks

On December 29, 2026 a private stock Vodka 0.9.0-rc.2 profile ran VISE 0.9.8 under Proton Experimental with a copied save and populated game cache. We checked the loaded plugin against the local build 65 VISE package (SHA-256 prefix `453154fcab67acc5`) and verified the served APK against the packaged APK. The phones used a separately signed build 65 recording preview (`cf51c9f7aaa0038b`) with automated Record and Stop, a screen wake flag and timing logs. The desktop sent in-game pan commands. The phones used no physical camera or mechanical buttons.

The desktop and both phones used router Wi-Fi without ADB port mappings. REDMAGIC used USB debugging and Fold7 wireless debugging. The latter adds traffic. The phones alternated which connected first. The desktop logged a third local stream and buffered timings in RAM. The local model was paused. Two attempts stopped before recording, once while waiting for the game to be ready and once when the Camera icon check failed. The six completed takes all returned to portrait and rejected commands on the retired Camera route.

We matched both anonymous relay reports to each pair of movies using **all** picture receipts, including unsampled ones. In take 3 each phone received 261 pictures, with 260 in common. Both reports covered either phone. Those two rows keep the video results and leave the individual relay fields blank. Every gap came from a uniquely matched pair. No trace reported an eviction.

These results cover one game session with two simultaneous viewers. They leave long recordings, single-viewer performance, physical controls and other hosts to separate tests.
