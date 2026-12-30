# Did phone receive windows explain the Camera Pro gaps?

**The desktop TCP stack reported too little receive-window limitation to explain the gaps.** In six paired takes on Vodka, 11 gaps exceeded 250 ms. Slow writes overlapped 3,826 ms of the 3,941 ms between the affected selections (97.1%). Even charging the full receive-window timer to these waits gives at most **7 ms** of overlap (under 0.2%).

Keep the existing streaming settings. If the shot matters, [save a PC copy](camera-pro.md#save-a-second-video-from-the-pc) as well. These measurements give no reason to increase phone buffers. The [smaller desktop queue](camera-kernel.md) also performed poorly in a separate test.

[Clip results](camera-window.csv) · [Numeric traces](camera-window.json.gz) · [Replay instructions](../scripts/benchmark/README.md#window-limits-during-camera-pro-recording)

## In-game results on December 29, 2026

| Phone and viewers | Frames | Gaps by take | Longest gap | Between selections | Slow write overlap | Window timer cap during overlap |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| Fold7 alone | 555 | 0, 0, 1, 1 | 267 ms | 565 ms | 540 ms | 2 ms |
| Fold7 paired | 800 | 0, 0, 2, 2, 1, 0 | 389 ms | 1,750 ms | 1,698 ms | 3 ms |
| REDMAGIC 9 Pro paired | 793 | 0, 1, 2, 2, 1, 0 | 490 ms | 2,191 ms | 2,128 ms | 4 ms |

All seven paired connections with gaps showed zero whole milliseconds of receive-window limitation. The **7 ms cap** allows for truncation on each of those connections. Separately, Fold7 in paired take 2 reported **7 ms** of receive-window limitation but had no gap. That reading contributes nothing to the cap.

We checked transfer hashes, full decode, frame timestamps and motion for all 16 movies. Each had one 512 × 512 H.264 track and at least 71 changed thumbnail pairs. File durations ranged from 5.726 to 6.029 seconds. Android recorded no queue overflows. All 3,307 logged receipts matched the independent desktop observer. Both phones in paired take 6 received 247 pictures. Either anonymous relay report covered both sets of receipts, so the CSV leaves the subscription number, write total and relay byte count blank for those two gap-free clips.

## What the counter can tell us

The [Linux TCP counters](https://github.com/torvalds/linux/blob/master/include/uapi/linux/tcp.h) distinguish time the sender reports as limited by the advertised receive window from time it reports as limited by its own send buffer. [iproute2](https://github.com/iproute2/iproute2/blob/main/misc/ss.c) prints these cumulative times in whole milliseconds and omits zero values. Each take began with a loopback check on this desktop. A reader drained the socket, then stopped reading with a deliberately small buffer. The second phase had to register at least 150 ms of additional window limitation while acknowledgments stopped.

We sampled each connection from before pairing until both files were checked, with the previews still connected. We used the same endpoint matching and 32 ms write threshold as the [earlier paired recordings](camera-paired-65.md). For each gap strictly over 250 ms between encoded picture timestamps, the timing analysis uses the two corresponding relay selections. It clips every slow write to that interval and adds the overlap across disjoint intervals on that connection.

For each socket, we counted **all** reported receive-window time through the final poll against that overlap, even time spent outside the recording. We allowed another millisecond per socket for display truncation and capped the result at the overlap itself. This gives an upper bound on the contribution of the **reported timer**. It needs no clock alignment between Linux, the relay and Android. We count simultaneous waits separately for the two sockets.

The sampled window minimum can miss brief closures. The cumulative counter can include waits for updated window information. Neither measurement rules out phone scheduling, delayed acknowledgments, congestion, wireless retries or desktop scheduling. The send-buffer counter measures a different condition from the duration of an application write. A long interval without ACK progress can also occur outside the movie. The data do not isolate the access point or either radio.

## Scope

The test used stock Vodka under Proton Experimental, the packaged VISE plugin and separate Android build 67 previews with automatic Record and Stop. A repeatable moving game camera supplied the footage. We kept adaptive pacing on, with separate viewer budgets, normal framing, packing off and the guard off. The desktop and both phones used router Wi-Fi. Fold7 instrumentation ran over wireless ADB and REDMAGIC instrumentation over USB. There were no ADB port mappings. Polling, instrumentation and clip transfer can affect the measurements.

The four Fold7-only takes ran first. The paired takes alternated which phone connected first. Each automatic recording requested Stop after six seconds. This order cannot establish a causal effect of viewer count. These results concern game-to-phone Camera Pro streaming. They do not measure phone-to-game Android mirroring, native Windows, other runners, camera stabilization or the release-signed handset app.

The Linux 7.3.10 desktop used iproute2 7.3.0 and recorded timings in RAM with the model service paused. The ten loopback controls measured 0 ms while draining and 221–246 ms of additional limitation during the blocked phase. The largest span from the start of a poll to the end of the next was 108.021 ms. TCP polling does not measure touch latency or frame age.

The first launch [stopped during VISE setup](vise-startup.md#when-startup-stops-during-phone-setup). Retrying the same profile reached the game. One pairing attempt stopped before recording because the REDMAGIC was locked. The successful session used VISE 0.9.8 and the loaded plugin matched the local package (SHA-256 prefix `99944489323b3b10`). The preview APK prefix was `18e8589177a98cbe`. All ten camera exits returned to the game phone and rejected input for the old camera route. We removed the previews and their test movies, checked the original phone inventories, verified all 108 live save hashes and confirmed the model service was healthy again.
