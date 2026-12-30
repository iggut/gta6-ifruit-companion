# In-game camera timing tools

These optional Linux tools support the [two-minute Wi-Fi measurements](../../docs/ram-wifi.md). They require Python 3, NumPy, util-linux and tmpfs. They are separate from the shipped app and relay. Game launchers, private compositor checks, phone consent and the instrumented preview builds are lab-specific.

## Recording

Start a new private workspace for each suite. The recorder checks the filesystem, ownership, permissions and free space. It refuses a disk fallback. The 6,000-sample cap bounds one raw strip to 1,333,800,000 bytes. Allow extra space for traces, the OS and game. A tmpfs allocation can still swap under pressure.

```bash
umask 077
BENCH_TMPFS=$(python3 scripts/benchmark/ram_capture.py) || exit 1
export BENCH_TMPFS
export TMPDIR="$BENCH_TMPFS"
export PYTHONDONTWRITEBYTECODE=1
export PYTHONPATH="$PWD/scripts/benchmark${PYTHONPATH:+:$PYTHONPATH}"
```

Use the existing isolated game capture loop. Check the window owner and geometry on each sample. Feed only the 570 × 240 P6 RGB game crop containing the replay clock. This example shows the callbacks for a single trial.

```python
from ram_capture import record_strip, trial

def save_samples(name, verified_samples, clock_probes, traffic):
    folder = trial(name)
    with (folder / "time").open("x") as timing, (folder / "strip.rgb").open("xb") as strip:
        clock_probes(timing)
        traffic(timing)
        for i, (start_ms, end_ms, ppm) in enumerate(verified_samples):
            record_strip(strip, ppm)
            print("frame", i, start_ms, end_ms, file=timing)
        traffic(timing)
        clock_probes(timing)
```

Write three `clock host_before_ms host_after_ms phone_uptime_ms` lines at each end. Use the host monotonic clock for frame times and `traffic host_ms received_TLS_bytes`. Route the instrumented phone log to `$BENCH_TMPFS/net/$name/avc` and the relay, HUD and network probes under the same tmpfs root. Each `BenchAvc: input stripe_ms encode_start_ms pts_us` line supplies an exact acceptable timestamp. The combined game and phone traces can contain private data. Export only the allowlisted measurements.

Once all writers for that window have stopped, run the decoder. A missing clock probe, truncated recording, or less than half the samples matching prevents successful completion. Keep the raw strip for troubleshooting if decoding fails. Release each successful strip before the next trial fills memory.

```bash
name=rp-1-r-udp
python3 scripts/benchmark/read_strip.py "$name" &&
  rm -- "$BENCH_TMPFS/metrics/$name/strip.rgb"
```

## Replaying the numeric analysis

Unpack the evidence archive. Run these commands from the repository root.

```bash
mkdir -p /tmp/ifruit-report
python3 scripts/benchmark/analyze.py /path/to/unpacked/evidence /tmp/ifruit-report
python3 -m unittest discover -s scripts/benchmark
```

The analyzer reads one directory per window. The optional `vod-` prefix selects Vodka. The suffix `-r-` or `-f-` before the protocol denotes REDMAGIC or Fold7. It detects actual transport from the relay records. Each directory contains the following numeric data.

| File | Fields |
| --- | --- |
| time | Clock, frame and traffic records above, optional `hud sample fps frame_ms` |
| epoch | Host wall and monotonic times in ns before and after recording |
| age.csv | Validated observations from the strip reader, including repeats |
| hud.txt | Optional PengVIn OCR samples, frame number, fps and ms |
| codec | Input records above, `output pts_us output_ms bytes`, or `udp/tcp seq capture_ms write_start_us write_end_us` on the phone elapsed clock |
| relay | `packet read_ms seq frag bytes kernel_us read_us`, `complete assembled_us seq capture_ms bytes`, `tcp/udp start_ms body_ms reply_ms bytes status [seq gap]`, or `late rejected_ms bytes` in host wall time except the phone capture stamp |
| ping | Target label, aligned host wall time in ms, sequence and RTT in ms. Phone and router are host probes. Uplink is phone to router |
| transport | Host monotonic and wall ms, TLS bytes in/out, signal dBm, station TX retries/failures, beacon loss, TCP out-of-order packets and host retransmitted bytes |
| latches | Optional Vodka wall ms, recorded revision, submitted revision, pending µs and update µs |
| pressure | Optional host monotonic ms, available KiB, swap pages in/out and cumulative some/full stall µs for memory, I/O and CPU |

In the event CSV, `interior_writes` counts writes after trimming half the minimum clock RTT plus 10 ms from each end of the gap. `adjacent_write_ms` uses the UDP picture numbers on either side of a gap. `burst_pictures_10ms` counts distinct picture numbers in the next 10 ms. Capture and submission gaps give the longest overlapping interval between samples. A burst of overlapping socket waits counts as a single event.

## Fold7 picture spacing

For the [USB-only follow-up](../../docs/fold7-usb.md), unpack the combined evidence archive and run the following from its root. The older subset contains only the four Fold7 UDP windows required for the spacing comparison.

```bash
python3 scripts/benchmark/bunching.py previous/evidence evidence > spacing.csv
cmp spacing.csv docs/fold7-usb-bunching.csv
```

The two spacing thresholds are descriptive. The script counts consecutive sequence numbers with both timestamps, ignores gaps in sequence numbers and reports reordering separately. Missing or repeated sender sessions require separate trial directories.

## Adaptive video

The [adaptive trial archive](../../docs/adaptive-video.md) contains four current runs and the numeric submission timings from four earlier Vodka UDP windows. Run the standard analysis above on `evidence`. For the extra timing table, run the following from the extracted root.

```bash
python3 scripts/benchmark/presentation.py previous/fold previous/ram evidence > latches.csv
cmp latches.csv docs/adaptive-090-latches.csv
```

The five fields in each latch trace are host time in milliseconds, the revision at command recording, the revision submitted, microseconds from recording to preparation and microseconds in preparation. A revision can change between submissions even when the revision selected at recording is still current at submission. The first sample has no preceding submission to compare against.

## Bounded-memory recording and recovery checks

The [recovery comparison](../../docs/recovery-video.md) decoded the stripe after each capture. To use compact mode in the capture loop above, open `folder / "symbols"` in exclusive text mode instead of opening the binary strip. Call `read_strip.record_symbol(stream, ppm)` once per sample, including unreadable frames. Retain the same capture times, six clock probes and encoder log. Each row stores the decoded timestamp and contrast margin, or `-1 0` for an unreadable sample. Keep a sample cap on the loop. The same reader accepts either format and refuses a mixed or truncated recording. This saves RAM at the cost of doing the stripe search during recording.

Each separate pause trace contains three pairs of `hold host_ms seq` and `resume host_ms seq` around a 93 ms publisher sleep. The socket reader continues normally. The file also contains `complete` and `udp` rows as defined above. Run from the extracted evidence root.

```bash
python3 scripts/benchmark/recovery.py bursts > pauses.csv
cmp pauses.csv docs/recovery-090-pauses.csv
python3 scripts/benchmark/presentation.py evidence > presentation.csv
cmp presentation.csv docs/recovery-090-presentation.csv
```

Counts include pictures assembled before resume with a sequence above the triggering picture. Assembly timestamps have microsecond resolution, publisher timestamps millisecond resolution. A skipped picture may have been superseded by a keyframe. The time to the first accepted AVC picture uses the relay's game reply timestamp. Blank times mean no acceptance was observed before the next pause or end of the trace.

## Android projection comparison

In the [direct capture comparison](../../docs/gpu-video.md), `cpu` means the ImageReader and bitmap staging path and `gpu` means SurfaceTexture with GPU scaling. Both use a hardware AVC encoder. From the extracted evidence directory's parent, run

```bash
python3 scripts/benchmark/capture.py evidence > capture.csv
cmp capture.csv docs/gpu-090-capture.csv
```

Each row uses the phone's elapsed clock in milliseconds. Join the input to its matching codec output by presentation timestamp, then take the pump start from the corresponding TCP or UDP write. Keep the last completed input for each distinct replay timestamp seen on the desktop. The replay clock starts in the test player before Android composites the timestamped picture. The pump interval includes change detection and the lab timestamp probe. Encoder time starts just before submission to the codec surface. Percentiles are calculated separately for each interval.

For mixed Auto runs, UDP packet spacing excludes pairs with an intervening TCP video body. TCP body spacing likewise excludes pairs containing UDP video packets. This keeps a 30-second TCP fallback from being counted as a single UDP stall. Full display age and sender write spacing still cover transitions. An adjacent UDP write interval is left blank when a sequence number repeats across sessions and the sender match would be ambiguous.

## Repeated scheduling measurements

The [two-minute trials](../../docs/steady-video.md) use `a` and `b` for repeats of the first configuration on each phone. Vodka also has `c` and `d` for background uploads. All use Auto and GPU projection. Each numeric `schedule` row stores the producer timestamp, first pending callback, worker start, updateTexImage completion and GPU comparison completion in microseconds. The last four values use the phone's monotonic clock. The producer timestamp comes from the newest latched SurfaceTexture image. It can refer to a later image than the first callback and its time base depends on the producer. Treat the producer offset as a diagnostic. Replay and display timings use the independently matched stamps.

The refresh table counts consecutive UDP 205 responses as one incident. It measures the time from the first refresh reply to the next game acceptance, leaving the value blank at end of trace, transport switch or error. It excludes the initial delay before the receiver asks for a refresh.

From the extracted evidence root, run

```bash
mkdir -p report
python3 scripts/benchmark/analyze.py evidence report
for f in wifi receiver events; do
    cmp "report/ram-090-$f.csv" "docs/steady-090-$f.csv"
done
for f in capture schedule presentation refresh; do
    python3 "scripts/benchmark/$f.py" evidence >"report/$f.csv"
    cmp "report/$f.csv" "docs/steady-090-$f.csv"
done
```

## Adaptive AVC and queue diagnostics

In the [fixed and adaptive comparison](../../docs/rate-video.md), each trial records the following additional numeric data.

- `rates` contains codec PTS (µs), requested bitrate (bit/s), keyframe flag, Annex B bytes including parameter sets, dynamic update availability and adaptive mode. The datagram estimate divides each access unit by 1,160 bytes, rounding up. It excludes acknowledgements. For keyframe writes, join the codec output by PTS to the following UDP write. For arrival spans, require an assembled picture matching the sequence, capture timestamp and size, plus one kernel timestamp for every expected fragment. Exclude partial or ambiguous groups.
- `sf` contains the test app's actual frame start and end, the matching SurfaceFlinger display frame's start and end in nanoseconds, a buffer-stuffing flag and a late-display flag. Match Android FrameTimeline surface and display records by display token and restrict the surface to the test player. Replay matches require a complete 1 ms elapsed-time bucket inside exactly one app slice. A projection callback can precede physical display presentation.
- `gpu` contains host submission time (epoch ms), revision, submission to pre-copy GPU timestamp, elapsed GPU time across the copy and barriers, CPU calibration call span, and the CPU timestamp returned by calibration relative to call start. Durations use microseconds. The probe resolves two D3D12 timestamps into a per-slot readback buffer and reads after fence completion.

From the extracted evidence root, run the commands in the preceding section with `steady-090` changed to `rate-090`, then run

```bash
for metric in rates sf gpu; do
    python3 scripts/benchmark/bitrate.py evidence "$metric" >"report/$metric.csv"
    cmp "report/$metric.csv" "docs/rate-090-$metric.csv"
done
```

## Frame and packet pacing

The [pacing study](../../docs/pace-video.md) uses the same numeric tables as the adaptive AVC study with the prefix `pace-090`. Run its commands with this prefix and then run

```bash
python3 scripts/benchmark/pacing.py evidence > report/pacing.csv
cmp report/pacing.csv docs/pace-090-pacing.csv
```

- `bursts` stores the UDP picture sequence, number of positive pacing requests and sum of requested nanoseconds. Scheduling may change the actual time slept.
- `pulse` stores the asynchronous flag and heartbeat duration in µs where instrumented. A missing file means uninstrumented. The sender logs include about five seconds beyond the desktop measurement.
- `admission` stores Vodka script time in epoch ms, latest revision, recorded uploads, submitted uploads with unfinished fences, whether the new policy was active, and whether it requested a draw. Count deferrals only when enabled.
- Packet density is the maximum number of fragments from one picture in a half-open 250 µs window at the desktop kernel. The analyzer includes only complete pictures of more than eight fragments with one observation for each fragment index. Kernel timestamps also reflect host batching.

The PengVIn fullscreen HUD crop contains the bottom six rows of each numeral. The pacing evidence includes the five 7×6 grayscale glyphs per sample in `digits`, preceded by the sample index. The reference rows in `evidence/templates` represent digits 0 through 9 from 25 full HUD samples. The analyzer checks both FPS digits and all three frame-time digits independently. It requires mean absolute intensity error below 0.5, a margin above 24 to the next match and an FPS × milliseconds product within 50 of 1000. The desktop replay timestamp reader operates separately.

## Presentation and recovery

The [presentation study](../../docs/flight-video.md) uses the pacing tables with prefix `flight-090`. Run the earlier commands with that prefix, then run the two analyses below from the extracted evidence archive.

```bash
for metric in stalls loss contention; do
    python3 "scripts/benchmark/$metric.py" evidence > "report/$metric.csv"
    cmp "report/$metric.csv" "docs/flight-090-$metric.csv"
done
```

- `faults` pairs a deliberately omitted UDP picture (0) with the next omitted keyframe (1) by sequence number. This experiment runs only in the preview. The relay must never see either sequence. Gaps run from the last acceptance preceding the omission to the first following it. Negative-to-accept time starts at the first 205. An empty duration indicates an unobserved endpoint. The sums include normal picture spacing.
- `ticks` records the host wall clock at entry to the VISE callback, elapsed time inside it (both µs, with entry rounded down to 100 µs), thread ID and cumulative thread CPU time (µs). The timer stops before logging. CPU counters are compared only for consecutive calls on the same thread. Thread runtime can include unrelated work between callbacks.
- `hitch` records the host log timestamp in epoch ms followed by the reported frame interval, Present, GPU wait, preparation, pre-preparation, frame wait pipeline wait, thin wait, heap feed, residency, copy and copyback durations in ms. These measurements may overlap. The instrumented runs use a 1 ms hitch threshold.
- A script gap exceeds 50 ms. We count a concurrent host gap when one reported interval over 50 ms overlaps at least half the script gap. Native log timestamps approximate interval ends. A completed UDP picture during the gap confirms arrival before decoding. Neither association establishes causality.

For the separate loading comparison, run `python3 scripts/benchmark/stalls.py startup > report/startup.csv` and compare against `docs/flight-090-startup.csv`. The `base` and `fast` directories contain the first 45 seconds from the first callback at each launch. The arrival column is blank because the phone was not yet streaming. The profile table records process and swapchain settings. The limit is configuration, and the debug-only outstanding-present counter was unavailable in this build.

The contention report uses five-second intervals starting at the first pressure observation. The `pressure` records contain monotonic milliseconds, available KiB, swap-in and swap-out pages, then cumulative microseconds of some and full pressure for memory, I/O and CPU. `cpu_some_pct` measures the share of the sampled interval in which runnable tasks waited for CPU time. It is a system-wide indication of contention. The epoch pairs map monotonic screen observations to wall-clock runner events. The final interval may end early. Sample counts and coverage accompany the percentiles.

## Camera recording under burst delivery

This measures the forward recording path using a local replay source. It cannot measure the game's rendering rate or live input latency. Use a game-only clip containing at least 300 moving frames that you are comfortable displaying on both handsets. The fixture decodes the first 300 pictures, ignores their original time intervals and loops them at exactly 25 source pictures per second. It places a contrasting magenta panel below the camera square.

Use Python 3 with Pillow and NumPy, FFmpeg, two already-paired test devices or fresh disposable test apps, and a matching local native relay. Use an isolated directory and a private test configuration. Keep the test relay on your trusted LAN. The game fixture binds only to loopback.

```sh
umask 077
python3 - <<'PY'
import json, secrets
with open("fixture.json", "x") as file:
    json.dump(dict(token=secrets.token_hex(24), pin=secrets.token_hex(6)), file)
PY
python3 scripts/benchmark/clip_source.py input.mp4 fixture.json
```

In another terminal in the same folder, substitute the desktop's private Wi-Fi address for `LAN_IP`. Open the desktop setup page on port 28767 and use **Pair Android securely**. Confirm each one-use code before generating another. The test Android listener uses pinned HTTPS on port 53317.

```sh
dist/v1.0.0/ifruit-relay-linux-x86_64 --config "$PWD/fixture.json" \
  --address LAN_IP --vodka-port 28768 --desktop-port 28767 --port 52317
```

Verify each phone's route to the relay and the absence of ADB forward and reverse mappings. Record at least 12 seconds on both phones together. Create an empty file named `burst` beside the fixture config to release six parts together every 240 ms. Remove only that test flag to restore even delivery. Keep the mode fixed through each short recording. Repeat both conditions. For a continuous test, change modes every ten seconds. Use an isolated capture directory and verify transferred files by SHA-256 before removing the test copies. Stop both local processes when finished.

```sh
OPENBLAS_NUM_THREADS=1 python3 scripts/benchmark/clip_motion.py input.mp4 recordings/*.mp4
```

The report includes [clip cadence](clips.py) and comparison against decoded 32 × 32 RGB reference thumbnails. `nearest_positions` counts distinct best matches by squared pixel distance. Similar source pictures can share a match. `max_mean_error` is the worst mean absolute per-channel discrepancy with the nearest match on a 0–255 scale. `visible_steps` counts transitions where mean absolute change reaches one intensity level. These checks help identify wrong pictures and frozen output. They cannot prove perfect frame identity.

### Native camera replay order

For short clips recorded with `clip_source.py --native`, keep the numbered source JPEGs and run the following command with the same folder. Use moving footage with visually distinct frames.

```sh
python3 scripts/benchmark/clip_sequence.py native-folder recordings/*.mp4
```

The [sequence check](clip_sequence.py) validates the 300 timed JPEGs, crops their top camera squares and compares each decoded recording frame to all 300 positions using 48 × 48 grayscale thumbnails. It reports [file timing](clips.py) and the following estimates.

* `opening_step` measures the advance between the first two nearest matches modulo 300. A blank means a tie. The recorder can start on a displayed still and skip an earlier publication.
* `longest_run` counts consecutive uniquely matched frames, including 299 → 0. A repeat, jump or tie breaks the run. `ties` counts ambiguous frames. `repeats` and `jumps` count adjacent unique matches that stayed at the same position or advanced by a value other than zero or one, including the opening step.
* `worst_mean_error` is the largest mean absolute pixel difference from the nearest reference on a 0–255 scale. Similar pictures or compression can produce a wrong nearest match. Inspect the error and the frame intervals alongside the run length. A whole loop lost between pictures is invisible to the position check.

### Live Camera Pro recording

Open the in-game camera. Use a separate desktop viewer on the relay host to observe the same native stream as the phones. Have an authenticated client request `/stream` with `X-iFruit-Camera-Timing: 1` and pipe the unbuffered multipart response body to the observer. Keep credentials and pictures out of logs. Only the desktop viewer should use a local connection. Verify the phones have LAN connections to the relay's HTTPS port, with no ADB port mappings.

```sh
python3 scripts/benchmark/camera_trace.py > host.csv
python3 scripts/benchmark/camera_trace.py --window host.csv "$start_us" "$end_us"
python3 scripts/benchmark/clips.py --motion clip.mp4
```

Record the start and end of each interval on the desktop with `time.monotonic_ns() // 1000` when the respective phone taps have been sent. Stop the observer after the last interval. The window is half open. The observer keeps arrival times, route numbers, host publication timestamps and JPEG lengths only. Untimed parts contribute no rows. Use the native fixed-length multipart format and keep each run on one camera route. A missing picture at the desktop viewer can inflate the reported publication gap. The count is a lower bound on publications observed during the run. Do not subtract host and handset clocks or interpret nominal window counts as exact packet loss.

For a paired run, trigger the same action concurrently on both devices and record one window. Also run each device alone with the other connection closed. Compare received, sampled, overflow and encoded counts from the Android `Camera clip` log with MP4 packet counts and source intervals. Verify movement in the decoded image. Report the JPEG sizes and scene changes since identical pan commands can produce different traffic.

Use both the number of long gaps and the time they cost. In the clip CSV, `over250` counts consecutive presentation timestamps more than 250 ms apart. `excess250_ms` sums just the excess above that threshold. A 600 ms gap contributes 350 ms. A gap of exactly 250 ms contributes zero. Compare groups using `sum(excess250_ms) / (10 × sum(seconds))` for the percentage of clip time spent waiting past 250 ms. This excludes time after the last picture and cannot detect repeated images with fresh timestamps. Check motion and frame rate as well.

### Camera backpressure

The native relay has two environment switches. Set them before starting the process.

* `IFRUIT_CAMERA_TRACE=1` logs one anonymous summary when a timing-capable subscription closes. Each summary covers the entire subscription including setup and transfers. Keep the rest of the relay log private.
* `IFRUIT_CAMERA_PACING=0` restores previous delivery, including the OS send buffer on HTTPS. Leave it unset for normal pacing. It is independent of tracing.

To repeat the stress replay, follow the camera replay procedure above with `--fps 44` on `clip_source.py` and no burst file. Use one reference throughout the comparison. This changes the publication interval and playback speed. The default remains 25 pictures per second. Use only the disposable configuration and test package. Run the same two handsets concurrently with fresh connections per trial. Alternate policies and repeat in reverse order. Periodically sample the relay's sending sockets with `ss -Hnti` and record the peer, send queue, smoothed RTT and bytes sent. Discard identifiers before sharing any results.

In a relay summary, `input` counts complete pictures parsed on the game side. `replaced` counts pending pictures displaced by newer ones. `stale` counts pictures the downstream reader skipped because a fresher one was available after 32 ms. `paced` counts intentional omissions during backoff. `selected` counts pictures picked for transmission, including a possible partial last write. A few pictures may still be pending at shutdown. `socketBytes` counts bytes written to TCP including TLS overhead. `writes80ms` and `maxWriteUs` measure socket calls. They do not measure acknowledgements or individual frame latency.

On Android, filter the app's own log for `Camera clip`. Read time includes waiting for data, TLS, parsing a complete multipart picture and thread scheduling. The first read is clipped to the recording start. Handoff time spans from completion of one read until the next begins, including queuing work. The two counters use a strict 100 ms threshold. Compare these values against the desktop observer and decoded MP4s. Deliberate pacing can also create slow reads.

### Live TCP congestion control comparison on Linux

Use a private test profile and the Android HTTPS Camera Pro stream. The relay test below changes only the sending socket for each secure viewer requesting camera timing. It does not change the host default. Check that both algorithms are available to unprivileged processes with `cat /proc/sys/net/ipv4/tcp_allowed_congestion_control`. Skip the comparison if either is missing.

From the repository root, build into a new directory. The Go overlay leaves the release relay and its sources unchanged. The test executable reads the selector in that directory by absolute path. Keep the directory private and in place.

```sh
python3 scripts/benchmark/build_camera_tcp.py ./tcp-lab
```

Launch `./tcp-lab/relay` in place of the packaged relay with the same arguments. Start with BBR on PengVIn and CUBIC on Vodka. Use a separate desktop observer as above. On the desktop substitute your phone addresses and the **HTTPS** port, then start the trace.

```sh
python3 scripts/benchmark/camera_tcp.py --port 53317 \
  --peer "fold=$FOLD_IP" --peer "red=$RED_IP" > tcp.csv
```

Change the selector between windows. Replace `cubic` with `bbr` for the other policy.

```sh
printf '%s\n' cubic > tcp-lab/next
mv tcp-lab/next tcp-lab/mode
```

Wait at least five seconds after each switch. Check both sockets and the relay log. Use six alternating paired windows, the same camera motion, quality and duration throughout. Keep the connections open within each game. Record start and stop in desktop monotonic microseconds. After collection, check every window for each phone against its intended policy.

```sh
python3 scripts/benchmark/camera_tcp.py --window tcp.csv fold "$start_us" "$end_us" cubic
```

The observer samples established sockets with `ss` about every 150 ms, excluding connections below 500,000 bytes sent. Peer aliases replace network addresses. The validator rejects multiple connections for an alias within a window, policy mismatches, counter resets and observation gaps over 500 ms. Byte deltas cover the first to last observed sample. Smoothed round-trip times come from the sender's TCP state.

An ACK hold requires at least three consecutive samples spanning more than 250 ms with unchanged acknowledged bytes and outstanding segments at each sample. A gap over 250 ms breaks a hold. The recorded duration spans only the observations. It omits the unseen edges and cannot establish whether forward delivery or return acknowledgements were delayed. Compare with the camera publication trace and the actual video files. A socket observation cannot identify a specific frozen video frame.

To compare a hold on one phone with the other phone and desktop, add the other alias and the timing-only trace from `camera_trace.py`. Use the same desktop monotonic clock throughout.

```sh
python3 scripts/benchmark/camera_tcp.py --window tcp.csv fold "$start_us" "$end_us" cubic \
  --holds red host.csv
```

Each row gives the start offset from the recording window, observed hold duration, desktop pictures received during the interval and the change in acknowledged bytes on the other phone. The collector samples both phones from one socket dump. Only endpoints matched within 2 ms are accepted. Check the desktop trace independently for observer stalls. If a window fails validation, retain its clip results, flag missing observations and repeat both policies.

## Driving dashboard speed comparison

The [build 26 driving checks](../../docs/driving.md#live-driving-checks--build-26) use Python 3.10+ and the standard library. Run from the project root.

```sh
python3 scripts/benchmark/drive_trace.py docs/drive-26-pg.csv.gz
python3 scripts/benchmark/drive_trace.py docs/drive-26-vod.csv.gz
python3 scripts/benchmark/drive_trace.py docs/drive-26-pg.csv.gz --intervals
```

Supply one session per CSV, optionally gzip compressed. Poll the authenticated status endpoint roughly every 100 ms. Use the midpoint of the request on the desktop monotonic clock relative to the start of the session as `t_ms` and the elapsed time as `rtt_ms`. Record `vehicle` as 1 or 0. Copy `remaining_ms`, `vehicle_mps` and `ground_mps` from the drive object and leave missing fields blank. Retain rows with no vehicle. Exclude credentials, device addresses and other status fields such as messages. The example files retain the phone visibility flag and anonymized in-game route measurements for spot checks. Their time origins precede the included windows.

For the current host’s 3,000 ms lifetime, estimate sample time as `t_ms + remaining_ms - 3000`. This has millisecond rounding and network uncertainty. The tool selects the shortest round trip among polls within 30 ms of the same sample. Expired or missing vehicle data and polls over 30 ms break a sequence. Intervals must span 250–1,200 ms with valid native speeds at both ends and a valid displacement estimate at the end. The report keeps intervals with mean endpoint speed at least 3 m/s and uses nearest rank for p95. This comparison cannot establish absolute accuracy or screen latency.

## Camera Pro recording clock and viewfinder freshness

Use the [build 28 experiment](../../docs/camera-clock.md) to separate missing source pictures from pauses introduced by the recorder. For a deterministic comparison, the published input traces contain relative microseconds only. Each row is one received JPEG. To compare two implementations for the same Fold7 window, run from the repository root with the Android SDK and Java 17 available.

```bash
lab=$(mktemp -d)
git show 5a7a67a:android/src/com/gta6/ifruit/ClipQueue.java >"$lab/ClipQueue.java"
gzip -dc docs/camera-clock-input.csv.gz | awk -F, '$1=="base3" && $2=="Fold7" {print $3, $4}' >"$lab/input"
bash scripts/benchmark/replay_clip_clock.sh "$lab/ClipQueue.java" <"$lab/input" >"$lab/before"
bash scripts/benchmark/replay_clip_clock.sh <"$lab/input" >"$lab/after"
for trace in "$lab/before" "$lab/after"; do
  awk 'NR>1 {gap=$1-last; if(gap>max) max=gap; if(gap>250000) extra+=gap-250000} {last=$1} END {print NR, max, extra+0}' "$trace"
done
```

The three numbers are frames, longest interval and total microseconds beyond 250 ms. The test supplies a valid camera header on one route, drains every admitted sample immediately and includes the initial still at zero. Use it only for traces without recording queue overflow. It models admission and timing, not media codec scheduling or frame loss before the reader.

For new tests, run the [replay fixture](clip_source.py) with `--host-clock --fps 44` and a separate private pairing config. The marker then carries the scheduled desktop monotonic time in microseconds. The original zero-based mode remains available. Use the packaged relay as the control. For a disposable comparison binary, run `python3 scripts/benchmark/build_camera_history.py "$lab/relay"`. This applies a temporary Go overlay and runs its race tests before building. Keep pacing enabled and set `IFRUIT_CAMERA_TRACE=1` to count additional pictures. History applies only to timed camera streams. The release relay contains no history code.

Use a separate preview application. In `ClipQueue.offer` log the source timestamp and elapsed microseconds just before the sampling threshold. Subtract the first source timestamp from each source value when exporting the clip. In `MjpegStream`, immediately after `listener.onFrame`, record the source timestamp and Android elapsed realtime in microseconds. Buffer these records locally. Reject missing prefixes, reconnects, incomplete logs and nonmonotonic handoffs. Verify the number of clip observations against the recorder’s received count.

Call [camera_age.measure](camera_age.py) with ordered pairs of (scheduled time, handset handoff), eight clock triples (desktop start, desktop end, handset uptime), and the desktop start and stop marks. Use integer microseconds throughout. Take four ADB uptime reads before and four after the window. The routine samples the most recent handoff every 10 ms, so stalls continue contributing age. Do not pass relative timestamps or compare this metric directly with optical display latency.

### Matching saved pauses to live pictures

Use the [live build 28 traces](../../docs/camera-live-28.json.gz) to compare the actual movie with the pictures available to each phone. From the repository root, regenerate all the events, check the event table and print the age measurements.

```bash
trace=docs/camera-live-28.json.gz
tool=scripts/benchmark/camera_gaps.py
python3 "$tool" "$trace" | cmp - docs/camera-live-28-intervals.csv
python3 "$tool" "$trace" --age
python3 "$tool" "$trace" --input vod 1 REDMAGIC | bash scripts/benchmark/replay_clip_clock.sh
```

The last command prints the timestamps that the current queue admits for one clip. Pass the older queue file as in the previous section for comparison. Use `pg` or `vod`, trial number 1–6 and `Fold7` or `REDMAGIC`. The gzip file holds a JSON array of clips. Each clip has its own time origins. All timestamps are integer microseconds.

* `host` lists publication timestamps seen by a separate desktop viewer, relative to the first phone read's publication. Include a margin on both sides. `reads` contains that same publication clock, time since recording started at read completion, and the recorder’s mapped time before sampling. Log the third value even when sampling rejects the picture.
* `admitted` contains the output from the build 28 Java replay. `saved` contains actual MP4 packet timestamps from FFprobe. Verify no queue overflow, identical counts and agreement within 1 ms before matching. The match uses exact pre-mux times and rejects ambiguous source pictures. Count pauses strictly longer than 250 ms on the saved clock. Frame indices start at zero.
* `handoffs` pairs host publication time with decoder handoff. Host times use the desktop start mark as zero. The first handset uptime probe sets the handset origin. Subtract these same origins from `clocks`. Set `stop` to the window duration on the desktop. For each continuous route, estimate the host origin of the publication clock using the minimum desktop observation time minus the corresponding publication stamp. This leaves out the shortest desktop delivery delay.
* `opening` has no source ID for the initial still. `host_only` means the desktop saw at least one intermediate picture the phone did not read. `reader` means the phone received intermediate pictures and none were unique to the desktop. `neither` means neither viewer observed an intermediate picture. Per-viewer pacing, transport delays and publication stalls can all affect these counts. A missing ID alone cannot identify packet loss.

## Linux camera send queue comparison

[Build the test relay](build_camera_ack.py) in a private directory on Linux. Supply the same APK assets and Go version as the packaged relay. The builder uses a temporary Go overlay and runs its race tests. No global TCP settings change.

```bash
lab=$(mktemp -d)
python3 scripts/benchmark/build_camera_ack.py "$lab/ack"
python3 scripts/benchmark/camera_ack.py docs/camera-queue.json.gz
```

Use the 44 Hz [camera replay](clip_source.py) with `--host-clock`, identical input footage and a fresh private test pairing. Leave both `IFRUIT_CAMERA_PACING=1` and `IFRUIT_CAMERA_TRACE=1` enabled. Restart the fixture, relay and separate Android preview for each trial. Use the packaged Linux relay for A and the test binary for B. Run A B B A B A A B with the same two phones. Only timed camera pictures sent on secure TCP connections use the experimental queue check.

For each trial, take clock probes, record both phones together for 22 seconds and collect the handoffs as in the [clock experiment](#camera-pro-recording-clock-and-viewfinder-freshness). Sample Linux `ss -Hnti` on the camera port every 150 ms during the window. Use the long-running stream connection on each handset. Require a single stable peer and increasing sample times. Read the sender queue from the Send-Q column, and use `bytes_sent`, `bytes_acked` and `bytes_retrans` from the TCP information. Reject missing coverage or counter resets. Check for an active candidate using the relay's `camera wait` messages. Run [clips.py](clips.py) with `--motion` on all saved movies.

The compressed archive uses one object per clip. Each has a trial number, policy and device name. Handoffs and clocks use the same local origins as the live camera traces. After checking connection continuity, use `camera:1` in place of each peer, subtract the first value from each TCP counter, and store socket sample times relative to the desktop start mark. Store the MP4 packet times in microseconds as `pts`. The replay command recomputes the age, send queue and excess interval fields of [the results](../../docs/camera-queue.csv). The source clip, credentials, device addresses and raw logs stay private.

## Linux camera traffic class comparison

Use a private test folder and the [camera pairing fixture](clip_source.py) with a disposable config as above. For faithful traffic replay, export 300 consecutive native JPEGs from a camera observation, in publication order. Name them `000.jpg` through `299.jpg`. Keep both APP15 segments. The fixture validates a single nonzero route, increasing timestamps and 512 × 1024 JPEGs. It replaces only the start marker, route and time, retaining the original compressed picture data. The initial MP4 replay mode still works without `--native`.

```bash
python3 scripts/benchmark/build_camera_class.py "$lab/class-relay"
python3 scripts/benchmark/clip_source.py "$lab/frames" "$lab/fixture.json" --native --host-clock --fps 44
```

Launch the test relay in another terminal with the same fixture config and Android HTTPS pairing procedure as above. Run the same binary for both policies. Keep normal camera pacing and trace counters on. For A set `IFRUIT_TEST_CAMERA_CS4=0`, for B set it to `1`. The overlay checks the accepted secure IPv4 socket of each timed camera stream and logs the readback as `camera dscp=0` or `camera dscp=32`. Reject the window if either stream reconnects, a class is unavailable or the reported values disagree with the requested policy. Socket readback cannot verify Wi-Fi priority mapping on the network.

For each of A B B A B A A B, restart the relay, fixture and two test phone processes. Record both phones together for 22 seconds, following the [clock procedure](#camera-pro-recording-clock-and-viewfinder-freshness) for decoder handoffs. Collect the [send queue samples](#linux-camera-send-queue-comparison) at the same time. Verify each file with FFmpeg. Retain all packet timestamps in microseconds, including the initial preview at zero. Count thumbnail changes with `clips.movement`.

Recalculate the [traffic class comparison](../../docs/camera-class.md) from the published relative timestamps and counters.

```bash
python3 scripts/benchmark/camera_class.py docs/camera-class.json.gz
python3 scripts/benchmark/camera_ack.py docs/camera-class.json.gz
```

The first command checks the two recording orders in each adjacent pair and reports per-device totals. The second prints each recording separately, including holds above shorter thresholds. Each trace uses a relative desktop clock with recording start at zero and a separate relative phone clock. For each device subtract the same handset uptime origin from all its clock probes and decoder handoffs. Keep one socket alias per peer and subtract the first value of each cumulative byte counter. Keep queue occupancy in bytes. Omit addresses, file names, pairing data, images and original timestamps.

## Kernel packet pacing and Android Wi-Fi mode

Follow the [traffic class procedure](#linux-camera-traffic-class-comparison) for the private JPEG sequence, HTTPS test pairing, order, socket observations, uptime probes, two simultaneous recordings per trial and decoder handoffs. These two experiments each have their own baseline windows. Never combine one experiment's candidate and the other's baseline.

### TCP packet pacing

Build the diagnostic relay on Linux x86-64. The temporary Go overlay leaves both Android builds and the normal relay unchanged.

```bash
python3 scripts/benchmark/build_camera_pace.py "$lab/test-packet-rate"
python3 scripts/benchmark/camera_class.py --pacing docs/camera-kernel.json.gz
```

Run the same test binary for A and B with `IFRUIT_CAMERA_TRACE=1` and `IFRUIT_CAMERA_PACING=1`. For A leave `IFRUIT_TEST_PACKET_PACE` unset. For B set it to `1`. Check the two socket readbacks in each window. The recorded host default was `rate=-1 unsent=0` (unlimited and use system default). B uses `rate=768000 unsent=4096`. Reject a failed setting, failed restore or reconnect. Include `notsent` bytes and the current `pacing_rate` in bits per second from each Linux TCP sample. The latter is the first number before any slash. Verify the limit following the slash independently. A sender may queue more than the low watermark in one write. The threshold determines when writers should resume.

### Android Wi-Fi mode

Use the unmodified packaged Linux relay for A and B. Build the isolated diagnostic APK with a fresh debug key. The preview builder adds timestamp logging, the low-latency request and its required manifest permission only to a private copy.

```bash
python3 scripts/benchmark/build_camera_lock.py "$lab/phone"
env -u KEYSTORE bash "$lab/phone/build.sh"
python3 scripts/benchmark/camera_class.py --radio docs/camera-radio.json.gz
```

Install this preview only if `com.gta6.ifruit.preview` is absent. Before each fresh launch, with the process stopped, use `run-as com.gta6.ifruit.preview` to remove the private file `files/radio-trial` for A or create it for B. Keep the screen on and the test app foregrounded. Check the preview process's `RadioTrial` events before and after the recording. Require exactly one activation with `request=false held=false` or `request=true held=true` respectively. Verify the same process remained active. Leave the camera or background the preview and confirm `inactive held=false` before closing the test process. A held request does not prove a change in radio firmware behavior. Restore both devices after verifying the transfers.

For both studies the relative traces also work with `camera_ack.py`. The files contain socket counters, timings and reported settings. The raw video, original desktop frames and phone IDs stay private.

### Compare simultaneous delays

Run [camera_overlap.py](camera_overlap.py) once per experiment to reproduce the paired old-picture counts.

```bash
python3 scripts/benchmark/camera_overlap.py docs/camera-class.json.gz class
python3 scripts/benchmark/camera_overlap.py docs/camera-kernel.json.gz pacing
python3 scripts/benchmark/camera_overlap.py docs/camera-radio.json.gz radio
```

The output reports percentages of the recording window. The difference column is in percentage points. The offset check moves one old-picture series by up to four 10 ms samples relative to the other and restricts each comparison to the common interval. It does not wrap the last picture to the start. See [the interpretation and limitations](../../docs/camera-radio.md).

## Camera JPEG size and encoding time

The [JPEG measurement tool](camera_entropy.py) supports two comparisons. Both require Pillow. Use trusted test footage. Neither command writes the pictures to the report.

**Live JPEGs.** Subscribe to a separate timed camera stream during the recording window and read each exact Content-Length as in [camera_trace.py](camera_trace.py). Keep a private sample of every tenth complete timed JPEG starting with the first inside each window. Supply the samples in order. The tool uses `jpegtran` from libjpeg-turbo to encode the same quantized coefficients with standard and optimized entropy tables. It checks full RGB equality for both results. It also measures top-square crops separately. Metadata order may change on re-encoding. Keep these files out of the game protocol.

```bash
python3 scripts/benchmark/camera_entropy.py --live "$samples"/*.jpg
```

**Encoder cost.** The [Rust fixture](camera-jpeg/src/main.rs) imports both host implementations from this checkout. Build it using the locked dependencies on Linux with system TurboJPEG available. Use a 512 × 512 Camera Pro recording with at least 200 frames. Set the runner to `pg` or `vod` and repeat for quality 45 and 62.

```bash
set -o pipefail
bench=scripts/benchmark/camera-jpeg
cargo build --locked --release --manifest-path "$bench/Cargo.toml"
ffmpeg -v error -threads 2 -i "$clip" -frames:v 200 -enc_time_base demux -fps_mode passthrough \
  -f rawvideo -pix_fmt rgba - |
  "$bench/target/release/camera-jpeg" vod 62 |
  python3 scripts/benchmark/camera_entropy.py > paired.csv
```

The input is tightly packed RGBA. The tool restores each runner’s flat lower panel and alternates which encoder configuration goes first. It times both JPEG encodes of each frame, then sends a flag, elapsed nanoseconds, size and JPEG bytes to the verifier. It excludes the capture, route and time markers, network and Android decode. A byte-identical decode is required for each pair. The source itself has already passed through the game and phone codecs. Compare only the two encodes of the same frame.

Use `/usr/bin/python3 -m unittest discover -s scripts/benchmark -p 'test_camera_entropy.py'` for stream corruption, image mismatch and host encoder checks. The last checks need Cargo and Pillow. The PengVIn case needs Linux with system TurboJPEG.

## Gyro filter response

[GyroResponse.java](GyroResponse.java) feeds known motion through the Android camera filter in isolation. Run from the repository root with a JDK that supports Java 11. The build 28 and 29 inputs come from their respective Git revisions. Use a build 30 checkout for the final run.

```sh
lab=$(mktemp -d)
source_file=android/src/com/gta6/ifruit/Handset.java
git show "7386ba1:$source_file" > "$lab/Handset28.java"
git show "5d9d3f9:$source_file" > "$lab/Handset29.java"
cp "$source_file" "$lab/Handset30.java"
for build in 28 29 30
do
    javac --release 11 -d "$lab/$build" "$lab/Handset$build.java" scripts/benchmark/GyroResponse.java scripts/benchmark/GyroTrace.java
    java -cp "$lab/$build" com.gta6.ifruit.GyroResponse > "$lab/$build.csv"
done
```

Each file contains 145 trials. The [build 29 notes](../../docs/camera-gyro.md) describe the CSV columns. See the [build 30 comparison](../../docs/camera-gyro-30.md) for sensor replay and app measurements.

### Replay an input trace

[GyroTrace.java](GyroTrace.java) reads one continuous trace from standard input. Each line must contain two whitespace-separated numbers, elapsed seconds since the previous sample and relative yaw in radians after tilt weighting. Discard the first absolute orientation. Start a separate trace after a reset or missed interval. Keep sensor data private. Supply at least seven seconds. An incomplete final window is discarded.

With the classes above, run the following to compare the same trace on the host. A synthetic 50 Hz trace with zero background motion is sufficient to check the workflow.

```sh
awk 'BEGIN { for(i=0;i<1000;i++) print "0.02 0" }' > "$lab/example.txt"
for build in 29 30
do
    java -cp "$lab/$build" com.gta6.ifruit.GyroTrace < "$lab/example.txt" > "$lab/replay-$build.csv"
done
```

To test a packaged build on a developer device, compile the benchmark classes into their own DEX with Android SDK d8. Include the app classes only on the compiler classpath. Running the test DEX with the signed APK second on the Android Runtime classpath loads the real filter from the package. Use a new temporary folder, verify the transferred files, set the files read-only and remove just those files when done. Redirect the two-column input to the test over standard input. No app install, camera permissions or forwarding are required.

For an independent check through the Android sensor stack, run the signed handset suite in a disposable Android 16 emulator after syncing the matching relay.

```sh
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/handset_emulator.py
```

The first two mixed-pan lines use stabilization. The last two have smoothing disabled. The reported amplitude comes from the 8 Hz component of the received motion commands over two seconds. Arrival time includes batching and host scheduling. Check the command counts and both directions before comparing builds.

## Independent Vodka presentation settings

The [presentation comparison](../../docs/swapchain.md) varies two settings separately. The compressed input contains numeric timing traces for each launch. To regenerate the tables from the repository root, run the following with NumPy installed.

```bash
report=$(mktemp -d)
python3 scripts/benchmark/swapchain.py docs/swapchain-input.json.gz "$report"
for table in runs effects loading; do
    cmp "$report/swapchain-$table.csv" "docs/swapchain-$table.csv"
done
```

For a new trial, save a separate Proton log per launch with `VKD3D_DEBUG=info`. Run `python3 scripts/benchmark/swapchain.py --check-log /path/to/proton.log` to print the game's buffer count and maximum latency in frames. The parser matches creation and synchronization on the same process and thread. It ignores auxiliary 64 × 64 surfaces, requires a 3840 × 2160 surface for this experiment and rejects missing or conflicting latency records. Check the running game's `LARP_PRESENT_MAX_INFLIGHT` separately. That value is a requested limit. Neither the Proton log nor the GPU timestamp probe measures the number of unfinished runner presents.

### Input format

The input has two sections. `startup` contains the first 45 seconds of callback and frame rows per launch, relative to the first callback. Each `vod-<profile><repeat>-<phone>-auto` entry in `trials` contains one recorder window. Profiles are `ref`, `host`, `both` and `swap`. Each phone (`f` Fold7, `r` REDMAGIC) has repeats 1 and 2. Times are relative to the first recorder traffic read unless specified below. No QR codes, phone identifiers, footage or game frames are required.

| Field | Columns or meaning |
| --- | --- |
| `profile` | Runner SHA-256, runner limit, Proton latency, swapchain width, height and buffer count |
| `duration_us`, `samples`, `clock_us` | Recorder span, desktop observation count and six phone clock probe round trips in µs |
| `observed` | Matched sample index, replay stamp relative to the first match in ms, frame age in µs, capture duration in µs and desktop midpoint in µs |
| `frames` | Host log time in µs followed by the twelve interval and work durations in ms from `hitch` above |
| `ticks` | Callback entry in µs, callback duration in µs, thread number and cumulative thread CPU time in µs |
| `gpu` | Probe time in µs, revision, submission wait, barriers and copy, calibration span and calibration offset in µs. Results can arrive out of order. |
| `pressure` | Elapsed ms from first pressure read, available KiB, swap pages in and out, then memory, I/O and CPU pressure counters in µs (some and full). All counters start at zero. |
| `sent` | Sequence, capture stamp in ms relative to the first observed replay stamp, full AVC payload length including headers, replay stamp in ms relative to that same origin |
| `received` | Sequence, relative capture stamp in ms, payload length and relay assembly time in µs |
| `udp_bytes`, `tls_bytes` | Received UDP bytes and change in the TCP receive counter for this phone |
| `udp_pictures`, `tcp_pictures`, `refreshes` | Motion pictures by transport and requests for a refresh |

For each Android upload, match successive input, encoder output and UDP write records from the preview. Require the same codec presentation timestamp on input and output. Get the full encoded size from the rate record for that timestamp. Use the UDP sequence number, capture stamp and payload size to identify the corresponding relay completion. Only a unique replay stamp can identify which transmission appeared on the desktop. Measure to the first matched desktop observation and omit ambiguous or unobserved pictures. This interval uses the desktop clock at both ends. The first two columns of `epoch` are used to translate desktop monotonic time into the relay's wall time.

The analysis reuses the existing GPU calibration and callback overlap checks. Frame age includes repeat observations. The effects table uses the mean of each pair of run statistics so a faster desktop cannot give one window extra weight. The two runner contrasts hold Proton at three and two frames respectively. The two Proton contrasts hold the runner limit at zero and one respectively. Each difference subtracts the less constrained setting from the more constrained setting.

## Android touch to desktop

[Touch results](../../docs/touch-response.md) use the same crop as the clock strip. Rebuild the CSVs from the archived observations with Python 3.10+ and NumPy.

```sh
out=$(mktemp -d)
python3 scripts/benchmark/touch_response.py docs/touch-input.json.gz "$out"
for file in runs events; do
    cmp "docs/touch-$file.csv" "$out/touch-$file.csv"
done
```

### Make a new trial

1. Build the [test grid](../../android/tests/share-grid/build.sh) with the same local Y4M footage as in the other camera trials. The default build has no permissions. Select a spare device that has no pre-existing grid package. Set `ANDROID_SERIAL` to that device and use a new positive integer for each run.

   ```sh
   target=$(mktemp -d)
   GRID_CAMERA_Y4M=/path/to/local.y4m bash android/tests/share-grid/build.sh "$target/grid"
   adb install --no-incremental "$target/grid/ShareGrid.apk"
   adb shell am start -W -n com.gta6.ifruit.testgrid/.GridActivity --ei touchRun 101
   ```

2. Open the in-game Android tile and share **only** the test grid with Auto and hardware H.264. Confirm the marker reads Touch 0. Establish the router route and confirm no ADB tunnel. Use the private RAM session described above. Create the trial directory with `ram_capture.trial("pengvin-fold7-1")`. This checks available space and refuses duplicate trials.
3. Take 32 clock probes, then record the game strip and timestamp every grab. Wait for at least two baseline samples. Tap the grid 24 times about 0.8 s apart, while the footage continues. A hand tap or a single `adb shell input tap X Y` inside the focused test grid works. Verify focus before **each** injected tap. Do not inject into the consent dialog or another app. This test uses the timestamp from Android, so command launch time is outside the result. The counter stops at 31 and logs overflow. Leave a second of unchanged marker before ending the recording. Take 32 more probes.
4. Return to iFruit. Confirm the transport and picture count in **Last stream**. Check the complete Touch log for overflow, restarted processes or extra taps. Save the following three files in the trial directory.

| File | Contents |
| --- | --- |
| `events` | Filter `adb logcat -d --pid=PID -v raw -s TapProbe:I` for the chosen run. Keep **all** its lines in order. Expect alternating `down run tap event_ms dispatch_ms` and `draw run tap bits draw_ms replay_frame`. Use the PID of the test grid. |
| `time` | 32 lines of `clock before_ms after_ms phone_ms`, then one `frame index before_ms after_ms` per desktop observation starting at zero, then 32 more clock lines. |
| `strip.rgb` | One 570 × 130 RGB strip per observation. Use `ram_capture.record_strip` on each private 570 × 240 game crop at (1020, 290) on the 1920 × 1080 desktop. Check the expected game owns the crop before each grab. |

Use desktop monotonic milliseconds immediately before and after each grab or probe. For probes, keep one `adb shell -T` open with the command below. For every line written to its stdin, flush and wait for one response. Convert the seconds to integer milliseconds. Vary the interval by a few milliseconds to sample different positions in the 10 ms tick.

```sh
while read request; do
    read u rest < /proc/uptime
    echo "$u"
done
```

5. Convert the traces to relative numbers. Give one `--record` argument per trial, using `pengvin` or `vodka`, then `fold7` or `redmagic`, then the repeat number. The archive must be a new file. Check the results before removing the RAM session. Use `--ei touchRun 0` to restore tap-to-pause in the grid.

   ```sh
   python3 scripts/benchmark/touch_response.py "$out/new.json.gz" "$out" \
       --record pengvin-fold7-1=101
   ```

The archive contains the two probe arrays, each event's three phone times, relative replay frame and marker, and each grab's two desktop times, observed symbol and contrast. Desktop times start at the first clock request. Phone times are relative to the centisecond containing the first touch. The clocks retain their separate origins. Only the initial reduction from pixels needs the raw strips. The scripts reject malformed input, invalid clock intervals, non-advancing replay frames and out-of-order markers. An unconfirmed response has blank timings and stays in the event count.

## Camera Pro recording start

With build 37 the clock replay accepts optional preview rows. Arrival time is relative to Record in microseconds. Keep one route, nonnegative publication times and increasing arrival times. The first negative arrival below supplies the preview clock. The next picture arrives during recording but predates it. The expected output is 0, 40000, 80000 and 480000.

```bash
printf '17000000 -1000000\n17400000 200000\n18040000 400000\n18080000 410000\n18480000 481000\n' |
  bash scripts/benchmark/replay_clip_clock.sh
```

For queues before build 37, omit preview rows. The script loads a matching build 36 or 37 Java harness from local git history when a supplied queue predates the current clock API.

To compare short, local Camera Pro recordings of the same scene, install NumPy and FFmpeg with ffprobe. First check each file with `clips.py --motion`, then use the original and the optional PC copy in that order.

```bash
OPENBLAS_NUM_THREADS=1 python3 scripts/benchmark/clip_offset.py original.mp4 copy.mp4
```

The script reports the number of matching pictures and the 10th, 50th and 90th percentiles of original minus copy presentation time in milliseconds. It compares 32 × 32 grayscale thumbnails within 2.5 seconds, up to 2,000 pictures per movie. Both pictures must select each other as nearest neighbours. Mean squared error must be below 2, with the next match for the original worse by more than 1. The script declines estimates below ten matches. Check the spread, motion and scene repetition before drawing conclusions. Static scenes or repeated loops can be ambiguous. An offset measures alignment of saved video, not transport latency or the number of missing pictures.

## UDP feedback and the first keyframe

Replay the [build 39 and 40 measurements](../../docs/feedback.md) from the repository root. The first command needs only the Python standard library.

```sh
python3 scripts/benchmark/feedback.py docs/feedback-40.json.gz
python3 -m unittest discover -s scripts/benchmark -p test_feedback.py
```

The gzipped JSON contains one object per continuous UDP burst. Each `phone` and `host` row has elapsed microseconds, an event number, the picture sequence and a numeric value. Time origins are independent. A new UDP connection needs a new object because sequence numbers restart.

| Event | Measurement point | Value |
| --- | --- | --- |
| Phone 0 | Entry to the nonblocking feedback poll, sequence is last picture sent | Last acknowledged sequence |
| Phone 1 | Start of a send, before fragment encryption | AVC bytes |
| Phone 2 | After the final fragment write | Capture time in ms relative to first video capture |
| Phone 3 | After authenticating a fresh reply | Response code |
| Phone 4 | Requesting a refresh, sequence is last picture sent | Most recent status in this poll, zero for silence |
| Host 5 | Complete picture just before insertion in the relay queue | AVC bytes |
| Host 6 | After writing the reply datagram | Response code |

The `receiver` rows contain elapsed milliseconds from the start request, request type and body length at the HTTP fixture. Nonempty `frame` requests are decoded stills and `avc` requests carry encoded video. Heartbeats are excluded. No media, addresses, ports, pairing codes or absolute device timestamps are in the input.

For new measurements, buffer the phone events locally until the share stops. Keep the relay trace in RAM. Use a monotonic clock on each endpoint. Replay the same moving clip through single-app projection and obtain **Last stream** after each run. Check that the video counts and the last 256 samples' p95 agree with the joined trace. Build 40 additionally shows the count and maximum across all timed acceptances. Allow for rounding and the small interval between recording each diagnostic event and the corresponding app measurement. Do not combine two sessions or treat a missing final poll as a rejected picture.

## In-game H.264 startup

Reproduce the [build 40 study](../../docs/startup.md) with the standard Python library from the repository root.

```bash
python3 scripts/benchmark/startup.py docs/startup-40.json.gz | cmp - docs/startup-40.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_startup*.py'
```

### Instrumented builds

On Linux, run `bash scripts/benchmark/build-startup.sh /tmp/ifruit-startup-qa` with an unused output directory. This takes the Android and relay files from the current commit, applies [the probes](startup-probes.patch) in a disposable directory and produces a local debug preview and timing relay. The Android SDK, JDK and Go are required. The relay still bundles the regular APK. Install the separate preview only on a test phone with the preview package name free. Use the same preview install for both conditions. Avoid replacing anyone's installed app or changing their game setup.

Use the [RAM workspace](#recording), private game sessions, the timestamped Parkrun replay and the in-game Android tile. The preview reads a pixel row from the GPU before encoding each picture. Its stamp coordinates assume a 438-pixel-wide replay on Fold7 and 460 pixels on REDMAGIC in the 512-pixel-wide encoder input. Verify alignment before using another layout. This debug preview is only for capturing the test player.

- Give each trial a directory named like `pg-redmagic-c1` or `vod-fold7-v2`. The parts identify PengVIn or Vodka, the device, control or build 40, and the repeat number.
- Between shares, create `files/control` inside the preview's private storage for the control. Remove just that file for build 40. The service reads it once when the share starts. Clear the preceding preview timeline before each run. On the test device use `adb -s "$device" shell run-as com.gta6.ifruit.preview` followed by the file operation. ADB must have no forward or reverse mapping. Check WLAN routes and the active phone connection separately.
- Select Auto and hardware AVC. Start the desktop recorder before selecting the single test app in Android's capture chooser. Keep recording for at least 17 seconds after the first still. Stop sharing, wait for the timeline to finish writing, then collect it with `adb -s "$device" exec-out run-as com.gta6.ifruit.preview cat files/timeline > "$trial/timeline"`.
- Save just the relay's `trace` lines for this one share as `relay`. Exclude other clients, setup requests, URLs, device identifiers and credentials. Event 8 records the game's still response. Event 5 records UDP assembly. Event 6 records the reply handed to the socket, including the initial sequence zero negotiation.
- Use the game recorder's `time` and `symbols` files. Include one `epoch WALL_NS MONOTONIC_NS` pair at the start and another at the end of `time`, using consecutive calls to `time.time_ns()` and `time.monotonic_ns()`. Include three `clock BEGIN_MS END_MS UPTIME_MS` probes before and three after the observation window. Each probe brackets a phone uptime read with desktop monotonic timestamps. Write one `frame INDEX BEGIN_MS END_MS` around every desktop capture. Ignore unrelated HUD and traffic lines during the join.
- Each line of `symbols` contains the decoded 32-bit timestamp and its contrast margin, with `-1 0` for an unreadable crop. For the dim background, use `read_strip.decode(rgb, leader_tolerance=5)` on each 570 × 130 RGB strip. To compare a second pass with the original reader, store the second pass in `corrected` in the same format. It replaces the corresponding prefix of `symbols` in order. Keep the strips in RAM and discard them after checking the output.

Collect the trial directories in a separate folder, then run the following commands with a new output filename.

```bash
python3 scripts/benchmark/startup_trace.py runs.json.gz "$BENCH_TMPFS"/trials/*
python3 scripts/benchmark/startup.py runs.json.gz > runs.csv
```

### Numeric trace format

The outer JSON keys are the trial names. Desktop times are microseconds relative to the first still response. Phone stamps are milliseconds relative to the first video input, with wraparound handled before export. This gives two independent time origins. Subtracting one directly from the other gives a meaningless interval.

| Field | Contents |
| --- | --- |
| control, setup, deferred | Control flag, opening preparation time in ms and whether the old picture was skipped |
| clocks, epoch_change_ns | Desktop probe start and end plus relative phone time, then change in the desktop wall-to-monotonic offset |
| jpeg | Replay stamp and game response time for each still |
| avc | Picture number, replay stamp and encoded byte count |
| relay | Desktop time, event type, sequence and byte count or reply status |
| observations | Desktop capture start and end, matching input stamp or null, and contrast margin |

The last included sequence is the highest assembled by second 17. Earlier gaps remain in the counts. The last picture may still be encoding when Android stops capturing. The export never invents a send or a reply for that picture. A byte mismatch, ambiguous sequence, missing time interval or clock shift of at least 1 ms fails the check. The [study](../../docs/startup.md) explains why some desktop fields are empty.

## Repeated presentation trials

Run these commands from the repository root. The first comparison checks each window against the relative timing traces. The second rebuilds the [build 44](../../docs/queue-44.md) group table using the launch plan and frame-time readouts.

```sh
python3 scripts/benchmark/startup.py docs/queue-44.json.gz | cmp - docs/queue-44.csv
python3 scripts/benchmark/replay_groups.py docs/queue-44 | cmp - docs/queue-44.groups.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_replay_groups.py'
```

For a new series, use the startup probes above with the shipping policy for every share. Keep a separate launch log. Verify the settings in the game process and check the Proton game surface with `swapchain.display_profile`. Assign a unique trial ID to every attempt and preserve execution order in the plan. An attempt with missing data needs its own explanation and a fresh ID for a repeat. The plan maps each included trial to a launch, profile and phone. The frame-time CSV uses the same trial IDs and includes the sample index, observation midpoint in ms, FPS and the frame-time readout in ms. Leave unreadable values blank.

`replay_groups.py` computes one median per column across runs on the same profile and phone. It sums counts, preserves missing age percentiles if a run lacks coverage, and weights each run equally regardless of desktop capture speed. The payload rate counts bytes at the relay's complete-picture event, including subsequently rejected pictures, from second 1 inclusive through second 17 exclusive. It excludes network overhead, feedback and incomplete pictures.

## Controlled UDP fallback

Use a disposable phone preview and private game profile for the [build 45 recovery comparison](../../docs/fallback-45.md). The optional second argument applies a test-only patch in the temporary source copy. Do not distribute this preview. It deliberately interrupts every UDP burst that reaches picture 85.

```sh
bash scripts/benchmark/build-startup.sh /tmp/ifruit-fallback-qa --fallback
python3 scripts/benchmark/fallback.py docs/fallback-45.json.gz | cmp - docs/fallback-45.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_fallback.py'
```

Follow the [startup procedure](#in-game-h264-startup) for sharing one app, selecting Auto, checking real Wi-Fi routes and collecting numeric data. Use a 12-second desktop capture, leader tolerance 5 and minimum contrast 25. In this experiment, both policies defer the first picture on a slow start. The test sender reports a single zero-byte write on picture 36 and persistent zero-byte writes on 85. It performs real socket writes for every other picture.

Use `adb -s "$serial" shell run-as com.gta6.ifruit.preview` with the following arguments before starting a fresh share. These flags affect the instrumented preview only.

| Suffix | Commands in the preview sandbox | Expected response |
| --- | --- | --- |
| c1, c2 | `rm -f files/reject-sync` then `touch files/control` | Release and recreate the encoder |
| v1, v2 | `rm -f files/reject-sync files/control` | Reuse the encoder and request a keyframe |
| r1 | `rm -f files/control` then `touch files/reject-sync` | Withhold the requested picture and exercise the safe restart |

Place `time`, `symbols`, `relay` and `timeline` in a directory per run, such as `pg-redmagic-v1` or `vod-fold7-c2`. Keep only filtered timing events in `relay`. Export using `python3 scripts/benchmark/fallback.py NEW.json.gz /path/to/trials/* > NEW.csv`. The extractor replaces phone timestamps with unique input numbers. The numeric trace contains no images. Phone events and relay events have independent origins. All trace times use microseconds. Desktop samples share the relay clock.

The extra phone event codes are 12 for the single simulated zero write, 13 for each blocked attempt, 14 for the requested transition, 15 for the outgoing encoder result and 16 for the withheld picture. A type 15 event contains an independent-picture flag and byte length. The analyzer checks for an independent restart, the expected still count and a compatible encoded byte length for the first accepted TCP picture. The game image check uses the replay stamp. A missing still observation leaves the corresponding duration blank.

### Record a guided handheld motion trial

Use the [separate trial app](../../android/tests/motion-trial) on a consenting developer's phone. It has no permissions. It saves relative yaw and pitch changes, tilt weights, cue numbers, sample and callback times relative to the start, and filtered changes. Keep the CSV private. Start with an unused local directory and confirm the test package is absent. Run these commands from the repository root with one selected device.

```bash
set -eu
umask 077
lab=$(mktemp -d)
pkg=com.gta6.ifruit.motiontrial
device() { adb -s "${ANDROID_SERIAL:?select a device}" "$@"; }
test -z "$(device shell pm list packages "$pkg")"
bash android/tests/motion-trial/build.sh "$lab/app"
device install "$lab/app/trial.apk"
device shell am start -W -n "$pkg/com.gta6.ifruit.MotionTrial"
```

Hold the phone upright, tap **Start** and follow the 29 seconds of cues. Make small turns and pause at each hold. Keep the test visible. Wait for **Done**. In the same shell, copy the file, verify its hash and remove only the trial package installed above.

```bash
device exec-out run-as "$pkg" cat files/motion.csv > "$lab/motion.csv"
test -s "$lab/motion.csv"
test "$(sha256sum "$lab/motion.csv" | cut -d' ' -f1)" = \
     "$(device shell run-as "$pkg" sha256sum files/motion.csv | cut -d' ' -f1)"
device uninstall "$pkg"
javac --release 11 -d "$lab/classes" android/src/com/gta6/ifruit/Handset.java scripts/benchmark/GyroMotion.java
for mode in verify raw
do
    java -cp "$lab/classes" com.gta6.ifruit.GyroMotion "$mode" < "$lab/motion.csv"
done
```

Run `verify` with the filter used for capture. It compares every filtered change within 0.0000001 rad. Recompile with a candidate Handset.java and use `replay` on the same file. For an APK comparison, use the DEX procedure above with GyroMotion as the entry point and the mode as its argument. Reject trials with discontinuities, missing turns or incomplete coverage. The [build 50 report](../../docs/camera-motion-50.md) defines the measurement windows.

### Measure game picture movement during gyro replay

[GyroMotion](GyroMotion.java) checks sensor output. [gyro_picture.py](gyro_picture.py) scores the resulting in-game pictures independently. The [build 51 experiment](../../docs/camera-motion-51.md) used isolated game profiles and a private relay on loopback. Keep source pictures and movement traces private.

1. Capture a stationary scene with textured surfaces, clear of passing traffic. Leave the character on foot with the game camera open. Keep the same zoom, route and viewer throughout a comparison. Include no-input periods and opposite constant-speed pans.
2. Replay a continuous trial through each filter from the beginning, keeping both axis states. The angle changes for a step are the return values of the two calls to `step` in GyroMotion. Select the original intervals **after** filtering. For the default gain, multiply both changes in radians by −1800. Omit a pair only if both magnitudes are below 0.05. Send `dx` and `dy` rounded to two decimals with the active `route_id` using the companion's authenticated look endpoint. Use the sensor timestamp relative to the start of the window as the target time. Each interval in these recordings exceeded 16 ms. Faster traces also need the Android batching rule.
3. Read complete JPEGs from the companion camera stream with timing enabled. Save the files in a private scratch directory as `<arrival_us>.jpg` and record the [camera trace](camera_trace.py) header and rows in `frames.csv`. Use the same desktop monotonic clock for whole-picture arrivals and the command schedule. The publication timestamp is only checked for continuity.
4. Write a schedule with header `label,start,end,commands,late_ms,route`. Give every trial a distinct label. Start and end are scheduled microseconds, commands is the number of look requests, late_ms is the largest dispatch delay in milliseconds and route is the active camera route. Leave 350 ms between windows. Keep recording before the first and beyond the final window.
5. Use a Python environment with NumPy and OpenCV. Run the following from the repository root, substituting your private trial folder. Repeat with delays of 0 and 100 ms as a sensitivity check.

```bash
python3 -m unittest discover -s scripts/benchmark -p test_gyro_picture.py
python3 scripts/benchmark/gyro_picture.py "$trial" "$trial/series.csv" --delay-ms 50
```

A route change, non-increasing publication times, missing images, an arrival gap over 150 ms, or too few consistent tracks invalidates the measurement. Confirm that opposite calibration pans move the picture in opposite directions. Inspect the scene if the subject can move independently of the camera. A tiny reported path with similarly small no-input motion cannot establish an improvement. This analysis does not measure handset display timing.

### Match Camera Pro recordings to desktop pictures

[gyro_clip.py](gyro_clip.py) checks a private instrumented phone recording against the local observer described above. It needs FFmpeg and FFprobe on PATH, Python, NumPy and OpenCV. The release app does not export this trace.

1. Use a separate test package. Keep the observer's `frames.csv` and original JPEGs. Log one row at the end of each accepted `ClipQueue.offer`, just after assigning the timestamp. Use the header `route,published_us,received_us,pts_us`. Record the active route, JPEG publication time, handset monotonic time at admission in microseconds and the queue presentation time. Exclude the preview picture. Reject an overflow, partial file or changed route.
2. Verify the phone and transferred MP4 hashes. Keep the private folder out of version control. Run the following with the observer folder, queue CSV and recording paths set.

```bash
python3 scripts/benchmark/gyro_clip.py "$trial" "$queue" "$clip" --gaps > gaps.csv
python3 scripts/benchmark/gyro_clip.py "$trial" "$queue" "$clip" --top 336 --mark-untracked > steps.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_gyro*.py'
```

The first command checks every MP4 packet and decode, then reports gaps longer than 250 ms. Frame zero has no source timestamp. Blank fields in that row mean that the earlier source boundary is unknown. The second command compares matched source and decoded displacements between consecutive queued pictures. The default top edge is 24. Choose one fixed edge to exclude unrelated moving objects in a scene. By default any failed displacement stops analysis. With `--mark-untracked`, exclude windows containing a missing step from movement statistics. Keep those gaps for timing statistics.

#### Replay schedule used for the [Wi-Fi study](../../docs/camera-wifi.md)

Use the full filtered output from each handset. The preview stopped the real rotation listener. The first recording-ready callback set a replay origin 750 ms ahead. Schedule each filtered pair on the main thread, rounded to the nearest millisecond, feeding the same gain, accumulation and flush logic as a sensor event. Log callback times with the same monotonic clock as picture admission. Use no inputs between blocks.

- Use the two holds at [3.50, 5.85) and [27.25, 28.85) seconds in the original trace. Begin at 700 ms after the replay origin. Play both from rest (`cold`), then both including 800 ms of preceding samples (`warm`) for A. Use warm then cold for B. Include 700 ms of silence after each segment. Score only the original holds.
- At 13,200 ms start a 150 counts/s horizontal pan, reversing at 15,200 and stopping at 17,200. At 18,000 ms start at 300 counts/s, reverse at 19,000 and stop at 20,000. Use 20 ms increments with horizontal angular change equal to signed speed divided by −90,000. A starts positive in counts and B starts negative. Request stop at 21,300 ms.
- For response, subtract the actual first callback time of each pan or reversal from the arrival time of the first admitted picture with at least 0.2 px of decoded horizontal motion in the commanded direction. Positive input moves the picture left. Use no scoring offset. Reject an untracked step before detection.
- To score movement, also log the queue's elapsed microseconds from recording start. Map the replay origin to the MP4 by subtracting the median of admission time minus elapsed time from the origin. Score half-open windows at offsets of 100 ms (primary), 0 and 200 ms. Sum lengths of steps with **both** endpoints inside the window. Compute horizontal speed from signed displacement divided by first-to-last frame time. Sum both holds before averaging the two orders.
- For the full desktop comparison, add the median of publication time minus queue PTS to the MP4 origin, then select all same-route publications in each 100 ms offset window. Check local delivery continuity with [gyro_picture.py](gyro_picture.py). This alignment is approximate when playback timing has been corrected.

#### Reproduce the published motion comparison

Run these commands from the project root. They need only the Python standard library and the anonymized delivery, motion, source and gap tables.

```sh
python3 scripts/benchmark/gyro_summary.py docs/camera-wifi
python3 scripts/benchmark/gyro_summary.py docs/camera-pan
python3 scripts/benchmark/gyro_summary.py docs/camera-pan --offset 200
```

Each pair of recordings has one delivery total repeated on three rows. Desktop covers all observed pictures, selected uses the source pictures admitted by the phone and video uses their decoded MP4 counterparts. The full desktop table exists only at the default 100 ms offset. Speed columns are in pixels per second. Valid counts show how many of the four pans contributed. A missing step removes that pan from the median or leaves the affected hold total blank. The optional match table supplies `outside_100us`, the number of queued timestamps outside the strict matching tolerance per pair. A blank means there is no validation table. The report checks for both recording orders, a complete set of windows and agreement between gap counts and the pause list.

### Separate desktop delivery from Wi-Fi delays

[Camera path results](../../docs/camera-path.md) compare router response times, the local relay stream, Android decoder handoffs and saved movies. Reproduce the checks and combine the three repeats per condition with

```bash
python3 scripts/benchmark/camera_path.py docs/camera-path.json.gz
python3 scripts/benchmark/camera_path.py --summary docs/camera-path.json.gz
python3 scripts/benchmark/camera_path_plot.py docs/camera-path.json.gz > camera-window.svg
```

Each series uses three blocks of three 22-second recordings. Run Fold7 alone, both phones, REDMAGIC alone, then REDMAGIC, Fold7, both, then both, REDMAGIC, Fold7. Start a fresh native relay, 44 Hz timed JPEG replay and separate instrumented Android preview for each window. Use router Wi-Fi and pinned HTTPS. Collect clock probes, handoffs, TCP counters and file timing as in the [clock experiment](#camera-pro-recording-clock-and-viewfinder-freshness). Set `IFRUIT_CAMERA_TRACE=1`. For the first series set `IFRUIT_CAMERA_PACING=0`. For the second series unset it. Between series run three desktop-only windows with pacing off and the phone previews stopped.

For every window, keep a separate authenticated viewer on the desktop using its local route to the test relay. Read complete JPEGs and store the scheduled publication and monotonic receipt time of each. Use temporary test credentials and discard the images. In parallel, send one small echo request every 200 ms to the desktop's own default router using Linux `ping -n -D -i 0.2`. Begin before the window and continue past its end. Record the difference between the desktop's wall and monotonic clocks before and after. Subtract the mean offset from the printed reply timestamps, then subtract the same monotonic window start used for the local viewer. Round trips are in milliseconds in the ping output. Strip addresses and convert to microseconds for analysis.

The gzipped JSON contains one entry per window, with all desktop timestamps relative to zero at recording request. Each `local` pair is [scheduled, received]. Each `gateway` triple is [sequence, received, round trip]. `offset_change` is the change in host clock offset. `paced` contains one frame count from each handset stream's full relay log, including warmup. `phones` contains the relative traces accepted by [camera_ack.py](camera_ack.py). The analyzer checks receipt times and permits reordered replies. It reports missing sequence numbers across the entire probe train separately and never assigns a round trip to a missing reply. A control window with no handsets leaves phone statistics blank. In paired windows the two CSV rows share the router observations. Count those once per trial.

Use `--shift -40` through `--shift 40` in steps of 10 ms to check the effect of clock error. A positive value samples the phone later. Only reply-aligned age counts change. The analyzer drops positions outside the phone window and retains the original router statistics. The two sample counts give the denominators for `old_prompt` and `old_slow`.

### Compare congested viewers sharing a budget

Use two separate relays built from the same checkout and with the same Go build settings. [The builder](build_camera_share.py) uses the Go overlay mechanism and runs the native relay suite with the race detector. The desktop copy observes upstream pictures before network admission. The test relay shares a target only between recently congested, active, secure streams on the same timed route. This builder enables sharing without the release relay’s opt-in environment variable.

```bash
lab=$(mktemp -d)
(cd pengvin/ifruit-companion/native && go build -o "$lab/control" .)
python3 scripts/benchmark/build_camera_share.py "$lab/shared"
python3 scripts/benchmark/camera_path.py --sharing docs/camera-share.json.gz
python3 scripts/benchmark/camera_path.py --sharing --summary docs/camera-share.json.gz
```

Repeat the [desktop and router controls](#separate-desktop-delivery-from-wi-fi-delays) during all eight windows. Use both phones in every window. Alternate control (A) and shared (B) builds in the order A B B A B A A B. Keep normal pacing enabled and restart the relay, source and preview apps per trial. Use the same movie, 44 Hz source, camera settings and nominal 22-second duration. Collect the entire camera connection log through disconnect. Confirm the executable path before each recording.

In the trace, set `mode` on both the window and phone rows to `default` or `shared`. Store both `paced` counts for the phone streams. The `sharing` array is empty for A. For B, use the two positive counts from `camera shared=` messages, in log order. These count input pictures evaluated while sharing, including pictures later skipped. They cover the full connection including warmup. They do not identify a handset. The local HTTP viewer should produce neither count. The paired CSV repeats the window total on both rows. See [results and limitations](../../docs/camera-share.md).

### Live camera budget comparison

Use [the live measurements](../../docs/camera-share-live.md) to check how the paired replay results carry over to real gameplay. Recalculate the per-clip data with

```bash
python3 scripts/benchmark/camera_share_live.py docs/camera-share-live.json.gz
```

For a new run, build the benchmark relay with `python3 scripts/benchmark/build_camera_share.py --switch "$lab/relay"`. Set `BENCH_TMPFS` to an absolute path to a private RAM directory and enable camera tracing. Keep both previews stopped while selecting the next mode. Write exactly `default` or `shared` to `$BENCH_TMPFS/viewer-budget` without a newline. The test binary reads it once per timed secure subscription. Missing or unexpected contents log `camera budget=unset` and use ordinary delivery. Reject that window. Check both budget log entries and both positive sharing counts for shared windows. The local observer stays on a separate HTTP loopback route.

One phone replays the recorded input and fixed pans. Feed the other preview the same scheduled samples with both deltas zero. Check sample indices, completion, successful driver commands and zero observer commands before accepting either clip. Match the camera route and each queue publication against the desktop observer before removing route IDs. Preserve independent MP4 and queue presentation times. Run the [clip checks](clips.py), then track horizontal movement on decoded frames from 12.5 seconds onward using [translation](gyro_picture.py) with top edge 336, retrying at 24 if detail is insufficient. Mark failed steps as missing.

The trace contains ordered windows with one source timeline and two phone logs each. The source triples hold publication time, receipt time and JPEG part size. Phone queue triples hold publication time, local admission time and requested presentation time. All times are relative microseconds. Motion triples hold the ending frame timestamp, horizontal displacement in pixels and count of successfully tracked points. An absent displacement has zero points. The analyzer counts timestamp disagreements over 100 microseconds separately. No absolute wall clock, pairing credentials, raw sensor input or game pictures are needed to reproduce the table.

### Packaged camera relays

Recompute the [embedded relay measurements](../../docs/camera-embedded.md) with

```sh
python3 scripts/benchmark/camera_embedded.py docs/camera-embedded.json.gz
```

Use the [live recording procedure](#live-camera-budget-comparison) with the two packaged plugins and their own relays. Omit the external selector. Set `IFRUIT_CAMERA_SHARE=1` in the launcher, leave normal pacing enabled and verify each loaded plugin against its package. Record Fold7 A then REDMAGIC B on PengVIn and REDMAGIC A then Fold7 B on Vodka. Keep both viewers connected during each window. Store `mode` as `opt-in` and unavailable `sharing` and `paced` counters as JSON null. The CSV leaves `shared_inputs` blank. The analyzer rejects inferred counts.

All other timing and motion fields follow the live comparison format. Reject a queue-to-MP4 error over 100 µs on either device before comparing gaps. `covered_gaps` counts intervals strictly over 250 ms with two timed endpoints inside the peer queue’s publication range. Exclude the opening preview. Count desktop publications strictly between the endpoints for the minimum and maximum intermediate counts. Count a gap once in `gaps_with_peer_picture` if the other phone recorded any of those publications. Never compare handset clock origins.

### Diagnose camera recording gaps in a packaged game

Set `IFRUIT_CAMERA_TRACE=1` in the environment that starts the game or native relay. To test opt-in sharing, also set `IFRUIT_CAMERA_SHARE=1` with normal pacing enabled. Restart the game. Use [the packaged relay procedure](#packaged-camera-relays) and save a report immediately before connecting and again after disconnecting both Android viewers. For the default desktop port, run this on the game PC.

```sh
curl --fail --silent --show-error --request POST \
  --header 'Origin: http://127.0.0.1:18767' \
  --header 'X-iFruit-Setup: 1' \
  http://127.0.0.1:18767/camera-trace
```

The desktop setup listener returns up to eight recently completed, timed HTTPS streams in disconnect order. Each report retains the latest 4,800 decisions on tagged pictures in memory. Earlier packages retained 2,048. Always check `evicted`. The reports contain game publication times in microseconds and fixed decision names, without JPEG data, peer addresses, device labels or credentials. The relay also logs summary counters to standard error when tracing is on. Unset the trace variable and restart after diagnosis. This clears the in-memory list. Treat locally saved reports and logs as diagnostic data.

- Check for exactly two new consecutive sequence numbers from the same relay. Reject evictions, restarts and extra reconnects. A selected picture may still be in flight at teardown. Stop recording on both phones before disconnecting.
- Require `adaptive`, `sharing_enabled` and positive `shared_inputs` on both reports for this test. This counter covers input evaluations across the subscription, including warmup. It does not imply every picture used a shared target. The socket counters also cover the entire connection.
- For each window in [the relative trace](../../docs/camera-decisions.json.gz), use `mode` equal to `shared`. Replace the old `sharing` and `paced` fields with a `reports` array containing each stream’s `shared_inputs`, `writes_at_least_80ms`, `max_write_us`, `socket_bytes` and `events`. Keep decisions from the earliest queue publication through the latest across both phones, on a single uninterrupted camera route. Store each event as a pair of publication time and action. Subtract the same origin as the desktop source and queues so the earliest publication is 1 µs.
- The analyzer requires a unique assignment of reports for which every saved queue publication was selected. Each gap must have two timed endpoints within 100 µs of the requested MP4 timestamps. The opening preview and out-of-tolerance endpoints are excluded from attribution. Preserve desktop publications missing from the matching report as unobserved.

```sh
python3 scripts/benchmark/camera_decisions.py docs/camera-decisions.json.gz
```

See [the in-game measurements](../../docs/camera-decisions.md) for how to interpret the counters.

### Paired camera delivery on build 65

The [six paired takes](../../docs/camera-paired-65.md) use the default adaptive policy on stock Vodka. To replay the archived comparison, use Python 3.11 or newer at the project root.

```sh
set -eu
results=$(mktemp -d)
python3 scripts/benchmark/paired_delivery.py docs/camera-paired-65.json.gz "$results/clips.csv" "$results/gaps.csv"
cmp "$results/clips.csv" docs/camera-paired-65.csv
cmp "$results/gaps.csv" docs/camera-paired-65-gaps.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_paired_delivery.py'
```

For new captures, use the [paired phone procedure](../../docs/camera-phone-stop.md#reproducing-the-measurement) with the current recording probe. Enable `IFRUIT_CAMERA_TRACE=1` as [described above](#diagnose-camera-recording-gaps-in-a-packaged-game). Use standard pacing, separate budgets, normal HTTP framing and no camera packing. Start with an empty report list. Take a snapshot after each pair, before the eight-report ring wraps. Preserve the next two sequence numbers only. Include all decisions and slow writes from each subscription, even those before and after the six-second recording. Verify the handset transfer hash, decode, thumbnail changes, recording route and manual Stop before removing a test video.

The gzip file holds a JSON list in take order. Each entry contains two lists.

- `phones` contains the manual Stop fields `trial`, `phone`, `rows`, `times`, `counters` and `desktop` for both devices. Add the rounded MP4 duration in `duration_ms` and number of changed thumbnail pairs in `changes`. Use the same desktop publications and origin for both phones. Each row contains the publication time, elapsed receipt time and presentation time (−1 for an unsampled picture).
- `reports` holds two anonymous relay reports. Keep the summary and slow writes under `subscription`. Split each decision into aligned entries in `decisions` (publication time and action) and `decision_us` (decision time and queue residence). Subtract the same origin from publication times in the phone rows, desktop list and relay decisions, leaving the earliest positive. Keep the relative subscription clocks unchanged. Times are integer microseconds unless labeled otherwise.

The verifier tests both assignments against every receipt. A missing assignment fails. Two valid assignments leave phone-specific relay fields blank. The gap table uses strictly more than 250,000 µs between consecutive MP4 frames. The opening preview has no timed left endpoint. For later intervals `overlap_us` measures the intersection of the two selections' time span with socket writes of at least 32,000 µs. `selected` counts intermediate selections absent from the phone log. `unsampled` counts intermediate receipts absent from the MP4. Blank fields indicate unavailable attribution. The numeric archive cannot recheck the MP4 contents or image motion.

### Window limits during Camera Pro recording

Replay the [build 67 study](../../docs/camera-window.md) with Python 3.11 or newer. The replay needs no network access.

```sh
set -eu
output=$(mktemp)
python3 scripts/benchmark/camera_window_report.py docs/camera-window.json.gz "$output"
cmp "$output" docs/camera-window.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_camera_window.py'
```

To collect a new take, follow the [paired camera procedure](#paired-camera-delivery-on-build-65). On the Linux sender use a private RAM directory and a fresh path per take. Set the IPv4 addresses and the relay's Android TCP port for your test. Start this process **before** connecting the preview apps.

```sh
python3 scripts/benchmark/camera_window.py "$desktop" "$port" "$fold" "$redmagic" "$dir/take.gz"
```

For one device, supply just its address and append `--single Fold7` or `--single REDMAGIC`. Wait for `take.gz.ready` in that directory. The sampler checks a draining and then a stalled loopback reader. Connect, record, stop and verify both files. While the previews are still connected, create `take.gz.done` in the same directory and wait for the sampler to finish successfully before disconnecting. The sampler times out after two minutes. It uses Linux `ss` with local address, sender port and peer filters. Only run it with the intended test clients on that port. Other simultaneous transfers to the same devices can make attribution ambiguous.

Add the decoded capture under `windows` in each take alongside `phones` and `reports` in the build 65 schema. Keep a single phone and report for solo takes. Sequence numbers must advance from one across the session. Each phone's `streams` list groups polls by socket. Each row holds the poll index, start and end in microseconds relative to capture start, queued bytes, acknowledged bytes, unsent bytes, retransmitted bytes, advertised window in bytes and cumulative busy, receive-window-limited and send-buffer-limited times in ms. The last poll follows the end marker. No socket identifiers or packet contents are needed for replay.

The report requires a unique bulk stream per device with at least 1 MB of ACK progress. It checks for an early sample below 100 kB, continuous polls through the end marker, a worst adjacent poll span at most 250 ms, and monotonic counters. For an unambiguous match the observed span must exceed the final recorded selection time on the subscription clock. Acknowledged plus queued bytes must agree with the final relay count within 20% to allow for setup and the live tail after sampling. These checks catch incomplete captures and implausible assignments. They cannot identify a stream by content. The relay assignment uses all received pictures. Ambiguous gap-free pairs retain phone and TCP metrics with the individual subscription fields blank. Ambiguity on a pair with a gap stops the analysis.

## Native Android controls and returning game pictures

This is a separate measurement from Android sharing to the game. A tap goes from the Android companion to the game and a new camera or phone route comes back. From the repository root, reproduce the [Fold7 results](../../docs/control-response.md) with Python 3.

```sh
python3 scripts/benchmark/control_response.py docs/control-traces.json /tmp/control-events.csv /tmp/control-summary.csv
cmp docs/control-events.csv /tmp/control-events.csv
cmp docs/control-summary.csv /tmp/control-summary.csv
python3 -m unittest discover -s scripts/benchmark -p test_control_response.py
```

For new runs, build only in a fresh private directory. The preview uses a separate package name and a temporary signing key. Use a test device with that package name free.

```sh
work=$(mktemp -d)
python3 scripts/benchmark/build_control_probe.py "$work/preview"
(unset KEYSTORE && bash "$work/preview/build.sh")
```

1. Use isolated saves and the packaged game relay. Install the temporary APK in the preview directory. Pair it with **Pair Android securely** on the same private Wi-Fi network. Check the route and peer address and empty forward and reverse lists. Keep the app in front and the display size fixed.
2. Place the character on foot. Confirm the Camera icon and Exit button positions on that layout. Warm up once. For each pair, wake the phone if stowed and wait for the home picture. Use a single Android input tap on Camera, wait for a new camera picture and tap Exit. Space the taps far enough apart to observe the returned phone picture. Never send a tap outside the foreground test activity.
3. For each tap, bracket the input with the active game's authenticated status checks. Confirm the starting mode, the expected new mode, and record their route IDs as `before` and `after`. Use the preview PID and log tag `IFControl` with raw logcat output. Store only numeric fields and event names. Never include pairing data, screenshots or unrelated logs.
4. Use the trace file above as a template. Each event contains a name, Android uptime milliseconds, route and detail. For down and up, detail is the event timestamp. For stage and draw it is the time the decoded bitmap entered the app's presentation queue. For status it is the camera flag and for commit it is the last drawn route. Subtract the same starting uptime from all time fields within one run. For an independent local viewer, group contiguous JPEG parts by the IFRT1 marker and supply `observer` counts of timed and untimed pictures from the response group. On a host with camera-only markers set `camera_only` to true throughout. Use the first unmarked group immediately after each tagged camera group for Exit. It may also include the following wake. The analyzer separates these untagged exits. Save failed windows separately with the reason. The analyzer requires complete alternating pairs and a matching commit. It will not infer missing responses.
5. Remove the test preview after verifying its package and signature. Restore the original test profiles and compare hashes. Physical contact and panel scanout require separate instrumentation.

### Matching the return before automatic stow

For the [routed run](../../docs/control-routes.md), both hosts advertised `frame_routes`. Require nonzero IDs on both sides of a tap. On Vodka the ordinary portrait may appear briefly before automatic stow. Use the first confirmed portrait generation as `after`. Keep the later hidden status event in `stowed` with the same time origin and set `returned_mode` to the final mode observed by the host. Preserve incomplete and extra events as failures. The analyzer checks the hidden ID and order separately.

```sh
python3 scripts/benchmark/control_response.py docs/control-route-traces.json /tmp/route-events.csv /tmp/route-summary.csv
cmp docs/control-route-events.csv /tmp/route-events.csv
cmp docs/control-route-summary.csv /tmp/route-summary.csv
```

### Desktop control reference

Use a disposable Linux game profile on foot. Confirm a stock home grid with Camera at 19% across and 47.7% down, the in-game handset stowed, and no Android clients. This script sends real wake, touch, camera exit and lock commands. Only use a local interface address for the game relay and verify the route stays on the host. Use Node 22 or newer and a fresh private directory. The disposable pairing file goes on standard input. Keep it out of the captures and logs.

Start an independent local authenticated MJPEG viewer first. For each complete JPEG in arrival order, log `arrival_us,route,published_us,timed` in a CSV. Use Linux monotonic microseconds at receipt, parse the eight hex digits after IFRT1, and parse the twelve hex digits after IFTS1 or record zero when absent. Write 1 in `timed` when the IFTS1 marker is present and 0 otherwise. A first timestamp of zero is valid. Older three-column traces cannot distinguish this from an absent marker, so warm up with one pair before comparing timings. The viewer and Node must share the same monotonic clock. Stop the viewer after the run.

```sh
umask 077
node scripts/benchmark/control_host.cjs --disposable "$LOCAL_IPV4_PORT" 1 <"$LAB_CONFIG"
node scripts/benchmark/control_host.cjs --disposable "$LOCAL_IPV4_PORT" 10 <"$LAB_CONFIG" >commands.jsonl
python3 scripts/benchmark/control_host.py commands.jsonl frames.csv times.csv
```

Check the exit status of each step. The report lists action, count and median milliseconds to status, complete JPEG and independent receipt. In the saved tables, start is relative to the first command. The three delays are relative to their own command. See [PengVIn](../../docs/control-host-pg.csv) and [Vodka](../../docs/control-host-vod.csv). The desktop ends before decode. Android ends at draw or commit.

### First tap after waking on foot

For the [Bogdy wake study](../../docs/bogdy-wake.md), append `--after-ready-ms N` after the pair count. Use an integer from 0 to 2000. Without this option the probe keeps its usual 1300 ms delay. With it, timing starts once the probe has both touch readiness and a complete JPEG for that screen. Zero still includes polling and scheduling. Redirect stderr separately. One JSON line per attempted tap records the local monotonic times in microseconds of unlock, first matching picture, first wait and ready statuses, and tap. The wait field is zero if the status was missed. The route identifies that wake.

Check the game page before automating Camera. A portrait ID can also belong to a message thread. For the [follow-up](../../docs/selection-wake.md), save a clean 512 × 1024 JPEG of the local stock home grid from the independent viewer. Inspect it and confirm Camera is under the expected point. Keep the file private. With ImageMagick 7 on PATH, use the following command.

```sh
node scripts/benchmark/control_host.cjs --disposable "$LOCAL_IPV4_PORT" 1 \
    --after-ready-ms 0 --home-jpeg "$HOME_JPEG" <"$LAB_CONFIG" >commands.jsonl 2>wake.log
```

The probe compares the latest complete picture with the reference before each open. It stops before sending touch if the central rows differ too much, the check takes over 100 ms or the image cannot be decoded. This comparison is optional and specific to the test layout. A match cannot establish which list has input. Inspect unexpected results and stow manually. Keep a skipped wake separate from a tap timeout. A `skipped` record has no tap timestamp. When a tap is sent, `at` follows the image check and `checkUs` reports the added time. The production plugin has no image comparison dependency.

Use one pair per process with delays of 0, 150, 350, 50, 250, 100, 100, 250, 50, 350, 150 and 0 ms. Follow with ten zero-delay pairs on one connection. Use 20 for the final Bogdy stress run. A timeout ends the process. Inspect the route and actual game screen, preserve partial results, and return to standby before continuing. An open row without an Exit row is an incomplete pair. Keep it separate from a failed open. The normal paired report rejects both.

To audit the saved numbers, run `python3 scripts/benchmark/wake_report.py docs/bogdy-wake.csv` or substitute `docs/vodka-wake.csv`. The report splits each build at 12 planned taps, then groups follow-ups by immediate or delayed input. Medians for a response use only completed transitions. Read the open and exit counts alongside the times.

### Repeated Camera Exit

Only use the isolated profile and viewer above. The [double-Exit check](../../docs/camera-exit.md) deliberately sends two real Exit requests. Use the same on-foot save and inspect the home reference first. Keep other users and controllers off this session. For one pair with a requested gap of 70 ms run

```sh
node scripts/benchmark/control_host.cjs --disposable "$LOCAL_IPV4_PORT" 1 \
    --after-ready-ms 300 --home-jpeg "$HOME_JPEG" --repeat-exit-ms 70 \
    <"$LAB_CONFIG" >commands.jsonl 2>wake.log
python3 scripts/benchmark/control_host.py commands.jsonl frames.csv times.csv
```

Use a gap from 0 through 150 ms. The repeat uses the original Camera ID. The client skips it if the screen changes or is no longer ready. A blank `repeat_us` means no repeat went out. Keep those attempts separate. The actual gap uses send times on the host. The `backs` column is the change in the game's Back dispatch counter from just before the first request to a status read 600 ms after the matching portrait. It excludes the later scripted lock. Check the counter independently of whether a portrait arrived. The report preserves both zero dispatches and duplicates.

Use a fresh output name per run. To reproduce the comparison, run one warmup at 0 ms, then 70, 110, 110, 70 and 0 ms in separate connections. Allow another 1.6 seconds between connections. Concatenate only complete measured pairs in time order from the same game session for the paired report. Preserve incomplete attempts and the wake checks separately.

### Vodka Camera timing inside the game

See [Camera exit confirmation](../../docs/vodka-control.md). Recompute medians from the archived event windows with Python 3.

```sh
python3 scripts/benchmark/vodka_control.py docs/vodka-control.json.gz
python3 -m unittest discover -s scripts/benchmark -p test_vodka_control.py
```

The [builder](build_vodka_control.py) makes an isolated source tree. It checks each insertion point, appends timing code only in that tree and leaves the release build alone. The probes use a bounded queue and a separate writer. Use only with disposable game files and an isolated save, as in the [desktop reference](#desktop-control-reference). The probe plugin is for the lab only.

```sh
work=$(mktemp -d)
python3 scripts/benchmark/build_vodka_control.py "$work/source"
RUSTUP_TOOLCHAIN=1.98.1 bash "$work/source/vodka/asi/build.sh"
```

1. Use the resulting `$work/source/vodka/asi/target/ifruit-companion.asi` in the test profile. Set `IFRUIT_BENCH_CSV` for the game process to a new Windows path in a private directory. Under Proton, point the path to RAM via the mapped drive. The writer creates the file exclusively. Check the loaded plugin and the first numeric events before measuring.
2. Run the desktop warmup and then collect twelve pairs in a fresh `commands.jsonl`. Keep a second viewer and run the desktop correlation check. Stop the game and verify the original files and save hashes after restoring them.
3. Run `python3 scripts/benchmark/vodka_control.py commands.jsonl control.csv times.csv` with the probe CSV and a new output name. The analyzer rejects dropped events, competing commands, extra route changes, mismatched tickets and partial transitions. Timing starts with the server handling touch down or Camera exit. Use the desktop duration separately. Its clock has another origin.

The five CSV fields are microseconds since probe initialization, event kind, value, detail and cumulative lost events. The archive contains only measured windows through the first publication. Both clocks have been shifted independently to remove their origins.

| Kind | Event | Value and detail |
| --- | --- | --- |
| 1, 2 | Touch down, Camera exit | Input route and zero |
| 3, 4 | Touch key queued, game input dispatched | Route and key, or key and pressed flag |
| 5, 6 | Game HUD sample, route changed | HUD and capture flags, or new route and camera flag |
| 7, 8, 9 | GPU copy recorded, queue signal about to issue, completed slot chosen | Route and copy ticket |
| 10, 11, 12 | Pixels converted, JPEG encoded, publication returned | Route and zero |

A later copy can finish before the encoder selects a slot. Follow the ticket on event 9 back to events 7 and 8. The readback interval includes queueing and worker polling. It cannot serve as a GPU execution timer.

To check the packaged plugin separately, use the [Android procedure](#native-android-controls-and-returning-game-pictures) with the preview on the Fold7. Compare against the previous Vodka rows in `control-route-summary.csv`. Use the [matching rules for automatic stow](#matching-the-return-before-automatic-stow).

```sh
python3 scripts/benchmark/control_response.py docs/vodka-exit-traces.json /tmp/vodka-exit-events.csv /tmp/vodka-exit-summary.csv
cmp docs/vodka-exit-summary.csv /tmp/vodka-exit-summary.csv
```

### Exit during a recording

Use the [native control probe](#native-android-controls-and-returning-game-pictures) on an isolated preview and the packaged game plugins. Keep a second desktop observer for the whole Camera route. Record JPEG marker presence separately from its value because the first timestamp can be zero. Check the handset and host Wi-Fi routes and connected socket before and after the pan. Leave ADB forwarding and the extra PC recording off.

1. Verify the phone committed the Camera route. Snapshot the game Back counter, route, prior movie paths and trace length. Resolve Record and Exit from the foreground preview's UI bounds.
2. Tap Record. After 1.25 s check that red pixels cover more than one third of the button (R > 160, G < 75, B < 100). Replay filtered deltas from 13.5 s inclusive to 19.5 s exclusive of the handset trace on the desktop's current Camera route. Multiply each axis by −1800, round to hundredths, clamp to ±16 and skip samples where both magnitudes are below 0.05. Preserve relative timing. Our inputs produced 280 Fold7 or 314 REDMAGIC commands.
3. Verify the same route and red indicator again. Tap Exit once. After 950 ms read the host's mode, route and Back counter. Keep both taps and all intervening probe events, including stow if observed. Require one new movie. Match its digest on both sides before scoring. Keep a failed or interrupted take separate.
4. Use the [example trials](../../docs/camera-exit-recording.json) as the schema. Timestamps are milliseconds relative to Record down. Each event contains name, callback time, route and detail. Detail is the input event time for down/up, camera flag for status, decode time for stage/draw and drawn route for commit. Camera and portrait counts are ordered timed then untimed. Desktop maximum covers the entire Camera route in microseconds. Each gap lists start and duration in media microseconds and whether it leads to the final picture.

Run from the project root. The first command checks the submitted measurements. Supply a private directory of originals named like `Vodka-Fold7-1.mp4` to recheck hashes, stream properties, every frame, movement and gap locations. The one-second tolerance between the tap interval and movie duration flags gross mismatches. It cannot measure encoder latency.

```sh
python3 scripts/benchmark/recording_exit.py docs/camera-exit-recording.json
python3 scripts/benchmark/recording_exit.py docs/camera-exit-recording.json --clips "$PRIVATE_CLIPS"
```

### Two Exit taps while recording

Use the [Exit during a recording](#exit-during-a-recording) procedure with the build 52 control probe. Check that the character is on foot, the game has opened the viewfinder and the app has committed the Camera route. Check the pacing line under the Gyro gear and close the dialog **before** starting the measured sequence.

At the end of the pan, issue two consecutive taps on the center of the same visible Exit control in one device shell command. Keep both down/up pairs from the probe. Label the trial with `exit_taps` equal to 2. The validator requires both pairs on the original Camera route, separated by less than 350 ms between down events, with both releases before the first return callback. It uses the first down for response time and reports the second down relative to it as `repeat_ms`. Keep the game Back counter independent of the Android tap count. Two touch events alone cannot prove two requests reached the game.

```sh
python3 scripts/benchmark/recording_exit.py docs/camera-double-record.json
python3 scripts/benchmark/recording_exit.py docs/camera-double-record.json --clips "$PRIVATE_CLIPS"
```

### Interrupted PC copies in live games

[Results and limits](../../docs/camera-resume-live.md) · [Relative timing archive](../../docs/camera-resume-live.json.gz)

From the repository root, run the timing and regression checks. The optional last command needs FFmpeg, NumPy and private phone exports named like `PengVIn-Fold7-phone.mp4` and `Vodka-REDMAGIC-pc.mp4`. It checks the handset digests, track clocks, full decode, movement and per-sample timestamps.

```sh
python3 scripts/benchmark/copy_resume.py docs/camera-resume-live.json.gz
python3 -m unittest discover -s scripts/benchmark -p test_copy_resume.py
python3 scripts/benchmark/copy_resume.py docs/camera-resume-live.json.gz --clips "$PRIVATE_CLIPS"
```

To make a new capture, follow the [long recording procedure](#long-recordings-and-frame-delivery) with the following overlay in a fresh private lab. Use a separate test signing key. Keep the packaged relay and game plugins unchanged. No relay tracing option is required.

```sh
python3 scripts/benchmark/build_copy_probe.py "$LAB/preview"
bash "$LAB/preview/build.sh"
```

1. Pair the preview over router Wi-Fi with **PC copy** and its 60-second extension enabled. Keep an independent local camera observer and record the route, publication time and JPEG byte count. Verify the connected peers and absence of ADB tunnels. Run six alternating pan cycles between taps on Record and Stop. Check the recording indicator before and after the motion. Stay in Camera until both files appear.
2. Collect numerical `IFCopy`, `IFRecord` and recording counters from that process, one take at a time. Pass raw message lines to `copy_resume.read_copy` and `record_timeline.read_samples(..., allow_heartbeat=True)`. Preserve negative skip markers. Require one `cut COMPLETE REMAINING BYTES`, one matching `resume COMPLETE REMAINING` and ordered `copy OFFSET STAMP...` batches. The preview closes only the download stream after half the next JPEG. The shipping retry reads that picture again.
3. Use the archive's per-take fields. For `source`, column one of `rows` and column one of `desktop`, subtract the same origin, one microsecond before the earliest phone or copy publication. Keep desktop observations within the inclusive copy window on the same route, with JPEG lengths in column two. Arrival and encoder times in `rows` are already relative. Keep both exported movies locally. Confirm their on-device hashes, then use `clips.decoded`, `clips.movement` and `recording_exit.long_gaps` for the two file records. Check the stream time base separately with FFprobe.
4. Run `copy_resume.verify` for each trial and retain the raw deviations even if a prediction agrees. The two timing models are fixed for this dataset. Report any new mismatch before investigating other clocks. Use the independent observer's overlap count to distinguish an unobserved publication from a missing movie sample.

### Long recordings and frame delivery

[Measured runs and limitations](../../docs/camera-timeline.md) · [Relative evidence](../../docs/camera-timeline.json.gz)

Use the [two Exit taps procedure](#two-exit-taps-while-recording) with the additional recording probe. Keep a separate preview package and a private directory. From the repository root, with `$LAB` pointing to a new private folder, run

```sh
python3 scripts/benchmark/build_record_probe.py "$LAB/preview"
bash "$LAB/preview/build.sh"
```

1. Enable `IFRUIT_CAMERA_TRACE=1` for the test relay. Connect one phone over secure Wi-Fi. Use the [camera observer](camera_trace.py) locally and keep publication times for each camera route. Capture the preview PID's `IFControl`, `iFruit` and `IFRecord` tags during the test. Retain only numerical events, recording counters and sample batches. Continuous collection avoids losing the opening touch when Android recycles its log.
2. After confirming the pacing reply, replay the six-second filtered pan once per cycle, reversing the sign of both axes on alternate cycles. Run ten cycles, then repeat with six on a fresh camera route. Use the preview's phone recording only. Pull the MP4 and verify the digest against the handset before decoding.
3. The probe collects at most 4,096 triples of source publication time, completion of the phone read relative to Record, and admitted sample time (−1 for skipped). Units are microseconds. It emits `samples ROUTE OFFSET` and up to 32 triples per line after encoder drain. Pass those raw message lines, the route number and integer fields from the corresponding `Camera clip received=` line to `record_timeline.read_samples`. Reject missing batches and overflow. A full buffer fails the count check if more pictures arrived.
4. Match the completed secure subscription by unique overlap of nonzero publication times with the observer. For each recording extend the [Exit fields](recording_exit.py) with the probe `rows`, `counters`, MP4 packet `times` from `clips.decoded`, `replay_seconds` and the observer's nonzero `desktop` stamps in order. Count excluded zero stamps in `zero_stamps`. Subtract the same origin from all publication stamps in rows, observer and relay decisions, keeping the first observed stamp positive. Leave arrival and media times alone. Store the relay report without decisions as `subscription`, add per-action counts and store `decisions` as pairs of stamp and action. Set `matched` to the size of the intersection with the desktop. Record the confirmed mode as `early` or `standard`. Set `missing_start` only if the initial Record touch pair was lost and the queue independently measured the duration. Require both Exit taps even then.
5. Compress the array of trials as gzipped JSON. Check against the private `Runner-Handset-Take.mp4` files before removing the preview exports. The evidence alone supports a timing audit. Rechecking file hashes, frame content and packet times requires the videos.

```sh
python3 scripts/benchmark/record_timeline.py docs/camera-timeline.json.gz
python3 scripts/benchmark/record_timeline.py docs/camera-timeline.json.gz --clips "$PRIVATE_CLIPS"
python3 scripts/benchmark/record_timeline.py docs/camera-timeline-followup.json.gz
```

To audit [manual Stop](../../docs/camera-phone-stop.md), use the numeric evidence from the paired phone runs.

```sh
python3 scripts/benchmark/record_timeline.py docs/camera-phone-stop.json.gz --manual-stop
```

For a new trial, retain the integer clip counters, the selected route’s publication times from the desktop observer in ascending order, the decoded MP4 packet timestamps in microseconds, and the final packet duration. Pass the probe batches through `read_samples(..., allow_heartbeat=True)`. Normalize the desktop and phone source stamps with the same offset. Leave the phone arrival and encoder clocks relative to Record. A repeated timestamp is valid only on an unselected heartbeat.

`stopSpanUs` is the last admitted presentation time when the user pressed Stop, or −1 for an automatic finish. `tailFrames` counts later admissions. The audit compares their timestamps with the packet times, the best observed source offset before Stop, and the one-second receive deadline. It reports the gain in presentation time, how late the final read completed and how many recovered publications the desktop also saw. Run `python3 scripts/benchmark/clips.py --motion <file.mp4>` separately to check the video itself. The numeric file contains no pictures.

For optional Linux memory measurements, record the monotonic time and the cumulative `full total` microseconds from `/proc/pressure/memory` and the game process group's `memory.pressure` at about 100 ms intervals. Store each series as `[time, cumulative]` pairs under `pressure.system` and `pressure.game`. Subtract the first cumulative value of each series. For sample times and the aligned `observer_us` list use the first nonzero-stamped picture's local arrival as the common origin. Include only windows fully bracketed by samples. Windows can overlap.

A phone read interval includes time spent waiting for data and buffering. A relay selection can still wait for a write. Neither measures one-way Wi-Fi latency. The opening picture has no measured source time. For later gaps the analyzer reports the intervening pictures, including those observed only on the desktop. It leaves missing relay decisions unattributed.

### Camera socket writes

Use the Android recording preview and numerical traces described in [Long recordings](#long-recordings-and-frame-delivery). The additional fields are emitted only on a traced, timing-capable secure subscription. Retrieve the loopback report after disconnect as in the earlier camera tests. The ring holds 4,800 decisions and the last 512 socket writes lasting at least 32 ms. Only the last eight completed reports remain. The verifier rejects evictions, unmatched phone pictures and incomplete recording evidence.

```sh
python3 scripts/benchmark/camera_writes.py docs/camera-writes.json.gz
python3 scripts/benchmark/camera_writes.py docs/camera-framing.json.gz --replay
python3 scripts/test-native.py --packaged --slow-reader
```

Add `--clips "$PRIVATE_CLIPS"` to either measurement command for full hash, motion, packet and decode checks. Live video names use `Vodka-Fold7-4.mp4` through take 5 and the corresponding REDMAGIC names. Replay clips use `Replay-Fold7-1.mp4` through take 4 and their REDMAGIC equivalents. The packaged Linux test also checks the Android QR certificate and request framing. Its optional delayed HTTPS reader pauses for half a second while the test source streams padded multipart records. Both framing modes must retain all 4,500 decisions and detect a socket write of 80 ms or more. This loopback test verifies the probe, not Wi-Fi speed.

* Store the decision's `at_us` and `queued_us` in `decision_us` alongside each existing publication and action pair. Both writer and reader may update the ring. Only selected pictures must follow writer order. The queue interval starts after the relay reads the complete part. Keep the subscription's `slow_writes` and `writes_evicted` fields. Each slow write includes its start relative to subscription start, duration and byte count. These are socket writes under TLS. There is no one-to-one mapping to JPEGs or TCP packets.
* For a video pause, look up the selected publications bracketing the gap. Intersect the interval between those two relay selections with each slow write on the same subscription clock. The opening frame has no measured selection. Separately measure all consecutive selections over 100 ms apart across the whole camera stream. A video interval can include multiple selection intervals.
* For a controlled replay use the same 300 consecutive timed Vodka JPEGs with `clip_source.py --host-clock --fps 44`. Connect one phone and one independent desktop observer. Record for 22 seconds. Alternate the two modes in opposite orders on the phones, holding their pacing choices constant. The observer has its own replay origin. Keep the size of every local picture, with scheduled time and arrival relative to the first scheduled time. The verifier checks the repeated 300-picture size sequence and the 44 Hz input schedule through the last phone receipt. It reports the largest interval between relay input completions as `max_input_us` and the independent viewer's longest interval as `max_local_us`. Use the secure subscription's own first publication minus one as the origin for the matching phone samples and relay decisions.
* To measure extra age at the recording queue, subtract the smallest arrival-minus-source offset within the trial. Every 10 ms from the first through the last arrival, sample the age of the most recently received picture above that floor. A held picture keeps aging during a stall. A constant delay is invisible to this method. It cannot measure one-way latency, display scanout or the delay before the first picture.

### PengVIn camera readback

The [eight-take comparison](../../docs/camera-readback.md) contains numerical timings only. Verify the two opposite trial orders, stage timings, pressure samples and phone-to-video matches with

```sh
python3 scripts/benchmark/camera_readback.py docs/camera-readback.json.gz
```

Add `--clips "$LAB"` to verify private `Fold7-1.mp4` through `Fold7-4.mp4` and `REDMAGIC-1.mp4` through `REDMAGIC-4.mp4` against the handset hashes, decoded pictures, movement counts and packet timestamps. This step needs FFmpeg and FFprobe.

For a new run use an isolated Linux PengVIn checkout with the renderer helper patches applied. The additional [probe](readback-probe.patch) is **only for the disposable runner**. The example assumes the companion checkout as the working directory and a private lab path with simple ASCII characters. Each game launch needs an empty writable `grabs` file in its own RAM directory. Leave `IFRUIT_CAMERA_READBACK` unset.

```sh
LAB=$(mktemp -d /tmp/ifruit-readback.XXXXXXXX)
ram=$(mktemp -d /dev/shm/ifruit-readback.XXXXXXXX)
printf '%s\n' "$ram" >"$LAB/ram"
touch "$ram/grabs"
sed "s|@IFRUIT_LAB@|$LAB|g" scripts/benchmark/readback-probe.patch | git -C "$RUNNER" apply -
(cd "$RUNNER" && cargo build --locked --release -p pengvin --no-default-features --features launcher)
```

Follow the long-recording preview procedure above. Keep one route active and stop each recording with Record. Switch modes by creating `$LAB/enabled` for reuse or removing that marker for fresh allocations. Before Record, allow three seconds and verify the last eight completions have the expected mode and at least one hit for reuse. Use eight alternating six-second pans. Keep the 48-second command interval separate from the longer clip.

* The probe writes one row per successful, on-time completion. Save the monotonic start in microseconds relative to pan start, side, requested reuse flag, actual hit, then microseconds for acquisition, submission, worker startup and fence wait combined, and CPU callback. Keep only starts within the pan. The probe writes after the last timestamp and before returning the pair.
* Sample about every 100 ms. The `pressure` rows contain relative monotonic microseconds, system and game cgroup memory PSI full totals in microseconds, system major faults, compaction stalls, normal-zone allocation stalls, game major and total faults, then game resident charges, game swap, device VRAM and GTT in MiB. Subtract each cumulative counter's initial value. Include samples bracketing both pan boundaries with no sampling gap over 250 ms.
* Keep all camera publications seen locally between the first and last phone source stamps. Use the first phone source stamp minus one as the origin for both source lists. Store the corresponding local arrivals in `observer_us` relative to pan start. Preserve the preview's received rows, counters and MP4 times as in the long-recording test. A repeated source stamp may occur after silence. Only an unsampled repeat is allowed. Count each distinct publication once when looking for gaps.

### Early camera pacing

Use [the recording clock procedure](#camera-pro-recording-clock-and-viewfinder-freshness) with the 300 native camera pictures, 44 Hz and `--host-clock`. Use one phone at a time and a second HTTP observer on the desktop. Leave the Android Wi-Fi lock off. Use the same binary for both settings, with `IFRUIT_CAMERA_TRACE=1`, normal pacing and no shared target. On Android build 52 or later choose **Follow PC** under **Setup → Camera pacing** and reconnect before testing the PC default. The early pacing option is `IFRUIT_CAMERA_GUARD=1`. Unset it for baseline. Restart the relay between trials.

To test the per-phone override separately, keep both phones connected with opposite choices. Verify the gear beside Gyro reports each applied mode. Repeat with the PC default reversed and then with `IFRUIT_CAMERA_PACING=0` (both should show off). Close each viewer separately and match its trace by completion order. Check `adaptive`, `guard_enabled` and `guarded_inputs`. An early subscription can still skip zero pictures when the source rate is low. For the disposable signed upgrade and recording test, pass `--early-pacing` to `android/tests/live_camera.py` with `--isolated-game`, `--desktop-port` and `--upgrade-from` against the current native relay with ordinary pacing enabled.

Run baseline, early, early, baseline on REDMAGIC and the reverse sequence on Fold7. Renumber trials from one on each phone. Use 22-second recordings. Keep a single secure subscription throughout each trial. Verify the relay setting and collect the clocks, decoder handoffs, TCP samples and media timestamps. The [replay traces](../../docs/camera-guard.json.gz) include the subscription flag from the A/B relay's log. In a packaged build, use [the completed-stream report](#diagnose-camera-recording-gaps-in-a-packaged-game) to check `guard_enabled` and `guarded_inputs`. The latter counts a subset of paced inputs. The previous policy still handles slow writes. A zero count can mean the stream stayed within budget.

```sh
python3 scripts/benchmark/camera_class.py --guard docs/camera-guard.json.gz > /tmp/camera-guard.csv
cmp docs/camera-guard.csv /tmp/camera-guard.csv
```

## Matched playback and sharing

The [charge study](../../docs/playback-charge.md) pairs each handset with its own local playback control. Use the same test grid APK on both. Select a fresh directory and phones without an existing test grid.

```bash
trial=$(mktemp -d)
GRID_POWER_TRIAL=1 GRID_CAMERA_Y4M=/path/to/local.y4m \
    bash android/tests/share-grid/build.sh "$trial/player"
```

Install the test APK on each phone. Open the grid and leave it playing. The player sets its **window** brightness to 0.22 and keeps the screen awake while visible. With both phones on battery, open the Android tile in the game and share only the grid from one phone. Verify moving footage, the hardware H.264 and Auto selections, the router Wi-Fi routes, no ADB forward or reverse mappings, and no projection from the control. Keep the other phone playing the same clip. Check the foreground app, window brightness and network throughout.

From the repository root, set `tool=$PWD/scripts/benchmark/playback_charge.py`. For each phone, set `ANDROID_SERIAL` in a separate shell. In a private folder, choose a unique prefix for each runner, sender and handset. Take both start readings close together once the grid is visible again. Use the phone's uptime in seconds. Save overlapping log snapshots in case the buffer rolls over.

```bash
prefix=PengVIn-REDMAGIC-Fold7
pid=$(adb shell pidof com.gta6.ifruit.testgrid)
adb shell cat /proc/uptime | cut -d' ' -f1 > "$prefix.start"
for i in 0 1 2 3 4 5; do
    if [ "$i" != 0 ]; then sleep 28; fi
    adb logcat --pid="$pid" -b main -d -v raw -s GridGauge:I |
        grep -E '^[0-9]+( -?[0-9]+){7}$' >> "$prefix.log"
done
```

End sharing and save **Last stream** before restarting the preview. Close the sender's companion and return to local playback. Swap roles and repeat. Reverse the order on the other runner. Use Python 3.10 or newer and the same private folder as above. Set `tool` in the shell running the extraction.

```bash
(
    set -e
    header=--header
    for runner in PengVIn Vodka; do
        for sender in REDMAGIC Fold7; do
            for phone in Fold7 REDMAGIC; do
                prefix=$runner-$sender-$phone
                python3 "$tool" extract "$runner" "$sender" "$phone" \
                    "$(cat "$prefix.start")" "$prefix.log" $header
                header=
            done
        done
    done
) > study.csv && python3 "$tool" report study.csv
```

The log contains elapsed times for resume and sample, new source frames drawn, a latched invalid-power flag, charge in µAh, energy in nWh, instantaneous current in µA and temperature in tenths of a degree Celsius. Extraction drops the absolute times and unused energy counter. It checks playback continuity, sample spacing, power state and counter direction. Read `observed` as raw movement of the counter in mAh. Only `charge_mAh` applies the two-decrease minimum. Median discharge current and its inclusive quartiles are separate diagnostics. Record delivery stalls and note any setup changes. A running player alone cannot prove the game displayed the stream. Remove only the test apps you installed.

### Camera Pro lossless Wi-Fi packing

[Build 57 results](../../docs/camera-pack.md) cover the paired Android viewfinder. Leave packing off for a control. The app advertises support, and the native relay must also have `IFRUIT_CAMERA_PACK=1`. A PC copy continues to carry normal JPEGs.

From the repository root, verify the saved [Wi-Fi replay](../../docs/camera-pack.json.gz) and [game takes](../../docs/camera-pack-live.json.gz). These archives contain timing and counters only. The optional last check requires the original recordings under `base/` and `pack/` using the [interrupted transfer naming convention](#interrupted-pc-copies-in-live-games).

```sh
python3 scripts/benchmark/camera_class.py --pack docs/camera-pack.json.gz | diff docs/camera-pack.csv -
python3 scripts/benchmark/camera_pack.py docs/camera-pack-live.json.gz | diff docs/camera-pack-live.csv -
python3 -m unittest discover -s scripts/benchmark -p 'test_camera_pack.py'
python3 scripts/benchmark/camera_pack.py docs/camera-pack-live.json.gz --clips "$PRIVATE_CLIPS"
```

Verify a private capture by saving each original timed camera JPEG with a four-byte little-endian length before it. Run `bash scripts/benchmark/check_camera_pack.sh "$ARCHIVE"` with Go, the JDK and Android SDK installed. The test uses a temporary Go overlay, then compares the Java reader's output with every original byte. It requires at least one packed picture. The archive contains game imagery. Keep it private.

For a signed emulator check, run `IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/source_copy_emulator.py --packed` with the [emulator prerequisites](../../docs/camera-pro.md#reproduction). This mixes ordinary JPEGs with the same moving sequence containing removable JPEG application data. The test checks relay counters, two exported videos and playback. It uses the emulator's loopback connection.

For a new physical replay, use the [early pacing procedure](#early-camera-pacing) with early pacing off throughout. Alternate only `IFRUIT_CAMERA_PACK`, using 1, 0, 0, 1 for REDMAGIC and 0, 1, 1, 0 for Fold7. Use the same binary throughout, `IFRUIT_CAMERA_TRACE=1` and a new secure connection for every take. Store `packed` and `saved` from the completed stream log, or zeros for a control. Choose policy `zeros` or `base`. Check the mode actually applied before accepting a trial.

For a new game comparison, follow the [interrupted transfer procedure](#interrupted-pc-copies-in-live-games) with the following changes.

```sh
python3 scripts/benchmark/build_pack_probe.py "$LAB/preview"
bash "$LAB/preview/build.sh"
```

- Install only on a test handset without a previous preview. This diagnostic build is debuggable and creates its own key inside the new lab directory. Run the packaged game plugin with `IFRUIT_CAMERA_PACK=1` in both cases. Keep the signed app and its data separate.
- Stop the preview between takes. In the preview's private files directory, use an empty file called `ordinary` to omit the offer on its next launch. Remove just that test file for packed delivery. For example, after first launch and shutdown use `adb -s "$SERIAL" shell run-as com.gta6.ifruit.preview touch files/ordinary` or replace `touch` with `unlink`. The production app has no such switch.
- Keep the original per-take fields. Add `mode` set to `base` or `pack` and `bytes` equal to the four numbers in the preview's `IFRecord payload` line. They count received pictures, reconstructed JPEG bytes, compact pictures and removed body bytes. These numbers exclude the initial still and the later PC transfer. Use the same pan commands on both takes for a handset. Verify moving pictures, secure Wi-Fi peers, no forwarding and both saved tracks before removing the preview.

## Camera socket timing

[Build 57 report](../../docs/camera-socket.md) · [Anonymized counters](../../docs/camera-socket.json.gz)

```sh
python3 scripts/benchmark/camera_socket.py docs/camera-socket.json.gz | diff docs/camera-socket.csv -
python3 scripts/benchmark/camera_socket.py docs/camera-socket.json.gz --summary
python3 scripts/benchmark/camera_socket.py docs/camera-socket.json.gz --summary --extra-us 20000
python3 -m unittest discover -s scripts/benchmark -p 'test_camera_socket.py'
```

Use the [early pacing replay](#early-camera-pacing) with **one** phone, packing and early pacing off, secure pairing, and the normal desktop control. Use a new private folder for each recording. Keep video on router Wi-Fi. The socket preview allows one connection and stops collecting after 90 seconds. Never replace the signed app or an existing preview.

```sh
umask 077
python3 scripts/benchmark/build_camera_socket.py "$LAB/preview"
bash "$LAB/preview/build.sh"
# Install this preview on a test phone, pair it, then start before the recording.
python3 scripts/benchmark/capture_camera_socket.py observe "$PHONE_IP" > "$TAKE/tcp.csv" &
observer=$!
```

1. Record desktop monotonic microseconds immediately before and after each Android uptime probe, with uptime converted to microseconds as the third column in `clock`. Take four probes before and four after the recording. Save the start and stop command boundaries in the same desktop clock. Write each control picture's desktop publication time, receipt time and byte count to `local`, one space-separated triple per line. The control and preview should both start before the first probe.
2. Stop the observer after the stop command. Let the phone continue streaming for at least two seconds. Retrieve the binary files while still connected. Check that the returned files contain complete observations. The parser tolerates a partial last row.
3. Force-stop only this preview and remove its two trace files before reconnecting. Verify saved MP4s and restore the test device after measurement.

```sh
kill "$observer"
pkg=com.gta6.ifruit.preview
for item in queue reads; do
  adb -s "$SERIAL" exec-out run-as "$pkg" cat "files/$item" > "$TAKE/$item"
done
python3 scripts/benchmark/capture_camera_socket.py join "$TAKE" Fold7 1 "$start_us" "$stop_us" > "$TAKE/run.json.gz"
python3 scripts/benchmark/camera_socket.py "$TAKE/run.json.gz"
```

The archive holds a JSON list of sessions. Times use microseconds relative to the desktop recording start or the first phone uptime probe. Queue rows contain start, end and available bytes. Read rows contain start, end, thread CPU time and returned plaintext length. Frame rows contain start, completion and scheduled publication. TCP rows contain sample start, end, send queue, unsent bytes, cumulative acknowledged bytes and cumulative retransmitted bytes. Extended rows add congestion window, segment size, advertised receive window, unacknowledged segments, delivered segments and duplicate selective acknowledgements. The export omits peer identifiers, ports, URLs, media and pairing data.

## Paired desktop and Android control timing

The [REDMAGIC study](../../docs/control-redmagic.md) adds a simultaneous local viewer to the [native Android control test](#native-android-controls-and-returning-game-pictures). Rebuild the two tables from the relative clock and event data.

```sh
python3 scripts/benchmark/control_clock.py docs/control-redmagic.json /tmp/ctrl-events.csv /tmp/ctrl-summary.csv
cmp /tmp/ctrl-events.csv docs/control-redmagic-events.csv
cmp /tmp/ctrl-summary.csv docs/control-redmagic-summary.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_control*.py'
```

Use the separately signed preview on a USB test device. Keep the paired connection on Wi-Fi. Check the peer address, the selected route on both hosts, and empty ADB forward and reverse lists. The USB helper reads only its own monotonic clock. Android uptime excludes suspend, so substituting the device's boot time from `/proc/uptime` can put a desktop event far outside its actual tap.

```sh
# Linux x86-64 host, arm64 Android 10+, Android NDK and a new private directory
umask 077
"$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang" \
  -Wall -Wextra -Werror scripts/benchmark/control_clock.c -o "$LAB/loop"
clockdir=$(adb -t "$USB_ID" shell mktemp -d /data/local/tmp/ifruit-clock.XXXXXXXX)
[[ $clockdir =~ ^/data/local/tmp/ifruit-clock\.[A-Za-z0-9]{8}$ ]] || exit 1
adb -t "$USB_ID" push "$LAB/loop" "$clockdir/loop"
# Use a separate filename per block, for example pg/pg1.clock.
timeout 5 python3 scripts/benchmark/probe_control_clock.py "$USB_ID" "$clockdir/loop" before "$BLOCK.clock"
# Collect one complete block here, keeping both displays awake.
timeout 5 python3 scripts/benchmark/probe_control_clock.py "$USB_ID" "$clockdir/loop" after "$BLOCK.clock"
# After the last block, verify and remove just this helper.
adb -t "$USB_ID" exec-out cat "$clockdir/loop" | cmp "$LAB/loop" - || exit 1
adb -t "$USB_ID" shell unlink "$clockdir/loop"
adb -t "$USB_ID" shell rmdir "$clockdir"
```

1. Start a local observer before warmup. Keep one `frames.csv` per game with columns `arrival_us,route,published_us`. Timestamp complete JPEG receipt in desktop monotonic microseconds. Read the route ID and optional publication time from the JPEG markers. Use zero publication for portraits. Require one contiguous observation group for each measured return.
2. Capture two sets of ten open/exit pairs per game. Check the actual home icon and Exit positions before use. An in-game message can replace the home grid on the same route. Stop if the target changes. Only tap the foreground preview. Use the last four logged events before the tap as an anchor. Require one exact occurrence in the new log snapshot, then keep every subsequent event. This tolerates rotation of older lines and rejects an ambiguous or missing anchor.
3. Save each completed tap on one JSON line with `action`, `before`, `after` and `events` as in the native test, using original uptime milliseconds. Preserve `returned_mode` and `stowed` for automatic stow. If the host confirmed portrait and the log has one additional status after commit, keep the seventh event in the raw capture. The join records it separately as `following_status` and verifies its time, flag and distinct route without labeling the screen hidden. Never replace a missing portrait with a hidden status. Keep interrupted blocks separate.
4. Organize private captures into `pg/` with `frames.csv`, `pg1.clock`, `pg1.jsonl`, `pg2.clock` and `pg2.jsonl`, and `vod/` with the corresponding `vod` prefix. Run the following command to validate the joins and remove absolute timestamps. The command refuses to overwrite an archive.

```sh
python3 scripts/benchmark/control_archive.py "$LAB/pg" "$LAB/vod" "$LAB/relative.json"
```

## PengVIn Camera exits

The [exit investigation](../../docs/pengvin-exit.md) adds a private mod probe to the [paired desktop and Android test](#paired-desktop-and-android-control-timing). To validate the archived numeric data on Python 3.11 or newer, run from the project root.

```sh
python3 -m unittest discover -s scripts/benchmark -p 'test_pengvin_control.py'
for label in original reuse disabled; do
    python3 scripts/benchmark/pengvin_control.py "docs/pengvin-exit-$label.json.gz" "/tmp/$label-exits.csv"
    cmp "docs/pengvin-exit-$label.csv" "/tmp/$label-exits.csv"
done
```

On Linux x86-64, use a new private directory on tmpfs for the event files. Use a disposable PengVIn profile and save copy. Keep the same settings, relay, Android preview and timing mod across runs. Never ship the timing mod.

```sh
python3 scripts/benchmark/build_pengvin_control.py "$LAB/probe"
(cd "$LAB/probe" && cargo build --locked --release --offline -j6)
# Copy target/release/libpengvin_ifruit_companion.so only to the disposable profile.
export IFRUIT_BENCH_CSV="$RAM/points.csv"
# Launch the private game with the variable above and check which plugin it loaded.
# In a separate shell, sample the title process until after the second block.
python3 scripts/benchmark/pengvin_pressure.py "$TITLE_PID" "$RAM/pressure.csv"
```

Stop sampling with Ctrl+C. After closing the game, copy points.csv and optional pressure.csv beside frames.csv and the pg1 and pg2 clock and tap files from the paired test. Use a fresh directory per run.

```sh
python3 scripts/benchmark/pengvin_control.py "$LAB/session.json.gz" "$LAB/session.csv" --capture "$LAB/pg"
```

Each point records host microseconds relative to the first USB probe, event number, route, detail and cumulative dropped events. In order, 1–10 denote exit request, validation, game tick, press, release, mode change, portrait watcher registration attempt, portrait pixels, compression start and JPEG publication. The private probe queues events without waiting for the file writer. A nonzero loss count invalidates the trace. Pressure samples contain relative sample start and end, followed by the game's cumulative memory and I/O “some” totals in microseconds. Blank cells indicate missing coverage.

### Reversed launch order and desktop control

The [build 65 comparison](../../docs/pengvin-exit.md#reverse-order-on-build-65) includes a separate desktop control after the Android blocks. Regenerate the four tables with these commands.

```sh
set -eu
results=$(mktemp -d)
for mode in off on; do
    base="docs/pengvin-exit-65-$mode"
    python3 scripts/benchmark/pengvin_control.py "$base.json.gz" "$results/$mode.csv" --include-status
    cmp "$base.csv" "$results/$mode.csv"
    python3 scripts/benchmark/pengvin_host.py "$base-host.json.gz" "$results/$mode-host.csv"
    cmp "$base-host.csv" "$results/$mode-host.csv"
done
python3 -m unittest discover -s scripts/benchmark -p 'test_pengvin_host.py'
```

Use `--include-status` on new or archived handset traces for the Android status time, signed desktop receipt minus Android status, draw minus status, and times from game mode change to publication and status. Only differences between machines need clock alignment. Omitting the flag preserves the original table format.

For a new run, check the value of `IFRUIT_CAMERA_READBACK` on the running game process. Start with 0, then use 1 on a fresh copy with all other settings unchanged. For each launch, collect the two Android blocks above. Save a snapshot of the phone data before moving on to the local control. Disconnect the Android preview and keep the game, local viewer, plugin probe and pressure sampler running. Follow the [desktop control reference](#desktop-control-reference), including a known home image and a warmup with one pair. Save the independent viewer log at `$RAM/pg/frames.csv` and the plugin and pressure logs directly under `$RAM`.

```sh
umask 077
node scripts/benchmark/control_host.cjs --disposable "$LOCAL_IPV4_PORT" 10 \
    --after-ready-ms 1050 --home-jpeg "$HOME_JPEG" <"$LAB_CONFIG" >"$RAM/a.jsonl"
# Stop the viewer and sampler and close the private game before archiving.
python3 scripts/benchmark/pengvin_host.py "$LAB/host.json.gz" "$LAB/host.csv" --capture "$RAM" --blocks a
```

The local trace uses the Linux monotonic clock. Times start at the command, with separate fields for WebSocket status, the client's JPEG and the independent observer's JPEG. A negative status difference means the frame arrived first. The analysis checks matching routes, event order, clock coverage and probe loss. Each row describes an exit. The two JPEG consumers can receive different pictures on the same route. Keep all pairing files and pictures private.

## Long Camera Pro recordings

The [Vodka duration check](../../docs/long-recording.md) follows the phone recording through the optional PC copy deadline. Rebuild the published timing table and run the timeline tests.

```sh
python3 scripts/benchmark/long_recording.py docs/long-recording.json.gz /tmp/long-recording.csv
cmp docs/long-recording.csv /tmp/long-recording.csv
python3 -m unittest discover -s scripts/benchmark -p 'test_long_recording.py'
```

For a new test use a private profile with a copy of the save. Record the game camera on foot using a verified Wi-Fi connection and leave ADB port mappings empty. Enable the PC copy and extended window. Check the negotiated countdown, red Stop control, transition to phone-only recording, elapsed time after the deadline and final save result. Keep the view moving for at least three minutes. Check that exactly one new original belongs to the test app, verify its checksum against the pulled file and confirm Last clip remains available. Run a shorter control to check that a timely Stop can still produce two playable files.

```sh
python3 scripts/benchmark/long_recording.py "$LAB/times.json.gz" "$LAB/times.csv" \
  --video Fold7 "$LAB/fold.mp4" --video REDMAGIC "$LAB/redmagic.mp4"
```

Use a fresh archive name and non-identifying labels. FFprobe checks the silent H.264 track, dimensions and timestamps. FFmpeg decodes every frame and checks the frame count before a second pass on 32 × 32 grayscale thumbnails. The archive contains each file's duration, relative picture timestamps in microseconds and one sum of absolute pixel differences per adjacent pair. It omits filenames, video, image hashes and device identifiers. Only pairs within the same interval count toward the motion check. The final interval includes any extra time spent stopping.

To include an independent desktop subscriber, add `--desktop LABEL FRAMES.csv START_US END_US ROUTE` for each matching video when creating the archive. Use the same host monotonic clock for the replay start, replay end and arrivals. The CSV needs `arrival_us`, `route`, `published_us` and `bytes` for every JPEG. The command rejects an untagged or changed route during the replay. It retains elapsed arrival times, JPEG byte counts and the length of the replay. The desktop starts at the first scheduled pan. Phone timing starts at the first recorded frame. These are separate windows. They cannot give one-way network delay or establish that two subscribers received an identical frame.

### PengVIn memory limits during Camera Pro

Use the game title PID in the disposable session above. The launcher's own service has different counters. On a Linux host with cgroup v2, PSI and swap accounting, start this before moving the camera and stop with Ctrl+C after the pan.

```sh
python3 scripts/benchmark/pengvin_pressure.py "$TITLE_PID" "$RAM/camera-pressure.csv" --camera
python3 scripts/benchmark/camera_pressure.py "$RAM/camera-pressure.csv" "$RAM/frames.csv" \
    --route "$CAMERA_ROUTE" --start-us "$PAN_START_US" --stop-us "$PAN_STOP_US"
```

Use host monotonic microseconds for the two inclusive bounds. The observer CSV must contain `arrival_us`, `published_us`, `timed` and `route`. Pick a window inside one continuous camera route. The analyzer ignores repeated publications and uses game publication intervals to count gaps strictly over 250 ms. It brackets each interval's host arrivals with complete pressure samples. Adjacent brackets can overlap, so the total comes from the outer samples. It rejects clock resets, incomplete coverage, intervals between samples over 75 ms and changes to the memory ceiling.

`title_memory_full_ms` measures time when all active tasks in the title group were stalled on memory. Global pressure can reflect other services. `peak_sampled_bytes` uses memory.current including file cache. It can miss short spikes. `limit_events` shows local counter deltas for memory.high, memory.max and out-of-memory events. Zero limit events cannot rule out host pressure or allocation waits. Compare runs using the same scene and movement. These measurements cannot identify the cause of a single pause or measure phone latency.

Use `interior_memory_full_ms` to sum counter changes strictly within the observed gaps. For each pair of frame arrivals, the first read must start at or after the earlier arrival and the last must finish by the later arrival. We count that interval in `interior_intervals` only if there are at least two such reads. The sum omits the edges and is null when no interval qualifies. `interior_over_100_ms` counts qualifying intervals where the full memory stall counter increased by more than 100 ms. The median percentage still uses the wider brackets. Do not add those brackets together or treat short intervals without two readings as stall-free.
