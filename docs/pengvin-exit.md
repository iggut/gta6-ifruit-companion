# Why PengVIn Camera sometimes takes longer to close

**Buffer reuse consistently reduced game pauses in these runs. The effect on Camera exit time varied.** On REDMAGIC over Wi-Fi, the first comparison gave a 95th percentile of 507 ms with reuse off and 289 ms with it on. Reversing the launch order gave 307 and 301 ms. The median was within 4 ms between settings in both comparisons. Keep the helper optional.

Use the [optional renderer helper](guide.md#optional-renderer-helper) on compatible PengVIn builds. Its read-only `status` command checks the installed patch and the executable selected for the next launch. On this machine the installed mod lacked the patch and the selected executable lacked its markers. The test builds stayed separate.

## Reverse order on build 65

On December 29, 2026 we ran **off first, then on**. Each setting had one fresh launch, 20 handset exits and then 10 desktop-only exits. Times are in milliseconds unless labeled otherwise. With 20 exits the nearest-rank p95 is the second slowest. With ten exits it is the maximum, so the desktop table reports the maximum directly.

| Reuse | Android draw median / p95 / max | Android commit median / p95 / max | Status to draw max | Status to local JPEG max | Game gaps over 100 ms | Memory pressure / sampled seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Off](pengvin-exit-65-off.csv) · [trace](pengvin-exit-65-off.json.gz) | 263.5 / 307 / 342 | 268 / 309 / 345 | 41 | 11.7 | 13 in 8 sessions | 1,643.1 ms / 40.44 s |
| [On](pengvin-exit-65-on.csv) · [trace](pengvin-exit-65-on.json.gz) | 265.5 / 301 / 306 | 269.5 / 306 / 309 | 41 | 13.1 | 0 | 4.4 ms / 39.83 s |

All 80 Android taps matched the expected route, draw and commit. The longest game callback interval overlapping an exit was 168.9 ms with reuse off and 37.6 ms with it on. Many gaps happened while Camera was open, before the exit request. The I/O pressure totals were 61.0 and 56.1 ms. Changes in memory pressure, the small samples and one launch per setting limit what we can infer about the 6 ms difference at p95.

### Where the wait after status happened

In the [earlier REDMAGIC data](control-redmagic-events.csv), PengVIn taps 8 and 26 had 217.6 and 493.5 ms between Android status and the desktop's first matching portrait. Neither delay recurred. Across the three earlier instrumented launches and both new ones (100 exits), the largest such difference was 25.0 ms. The clocks are independent. Negative differences mean the desktop JPEG arrived first by the clock estimate. The largest cross-device uncertainty in the new runs was ±2.87 ms. Android status to draw uses only the phone clock.

We then checked for a wait without Android or the Wi-Fi hop. A local WebSocket client sent commands and timed status and the first complete matching JPEG. A second reader independently timed that route on the same desktop clock.

| Reuse | Command to JPEG median / max | Status to JPEG median / max | Status to second reader median / max | Mode change to publication max | Game gaps over 100 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Off](pengvin-exit-65-off-host.csv) · [trace](pengvin-exit-65-off-host.json.gz) | 216.0 / 304.1 | 13.7 / 94.4 | 13.6 / 94.3 | 94.4 | 4 |
| [On](pengvin-exit-65-on-host.csv) · [trace](pengvin-exit-65-on-host.json.gz) | 220.5 / 238.1 | 14.2 / 15.1 | 14.2 / 15.0 | 15.1 | 0 |

**Desktop exit 3 with reuse off** returned status at 209.7 ms and the JPEG at 304.1 ms. The mod requested the portrait watcher 0.15 ms after detecting the mode change. It waited 90.84 ms for pixels, another 0.89 ms for compression to start and 2.48 ms for JPEG publication. Both readers received the image within 0.56 ms of publication. An 80.13 ms interval between game callbacks overlapped the wait for pixels. This local delay occurred before publication. The trace cannot separate game scheduling from GPU completion or explain the two earlier handset outliers.

### Test conditions

Both launches used identical private PengVIn 0.3.3 executables (SHA-256 prefix `08f5b2c81cbddce5`), separately copied saves, 1920 × 1080, frame generation off and the packaged relay. We checked `IFRUIT_CAMERA_READBACK=0` then `1` on the running processes. With reuse enabled, the renderer logged 20 allocations and 982 reuses during the measured handset sessions. The local model was paused. Pressure sampling and the gap definition follow the [original method](#how-to-reproduce-it).

The REDMAGIC 9 Pro (1116 × 2480) ran a separately signed build 65 preview (`639cdecd88e5cd76`) with timing probes and a screen wake flag. Both endpoints used router Wi-Fi, with USB for taps and clock alignment and no ADB port mappings. Each launch used a private timing plugin (`cdb767f9550ceabc`), one warmup before the handset blocks and another before the desktop block. The home icon check caught a different menu once per launch before sending input. We stowed and reopened the game phone and rechecked the icon. Neither trace lost probe events. The app draw metric excludes the physical touchscreen and display response. This test covers Camera controls on one phone and runner.

[Reproduce both comparisons](../scripts/benchmark/README.md#pengvin-camera-exits)

## Three launches on December 29, 2026

| Renderer | Android draw median / p95 / max | Draw over 400 ms | Desktop receipt median / p95 | Camera sessions with gaps | Gaps over 100 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 271.5 / 681 / 832 | 3 | 248.0 / 627.1 | 17 | 41 |
| Reuse | 260 / 289 / 325 | 0 | 233.7 / 255.1 | 0 | 0 |
| Disabled | 263.5 / 507 / 538 | 2 | 234.4 / 488.0 | 13 | 29 |

All times are milliseconds. Each row covers 20 exits. The p95 is the 19th sorted value. Desktop receipt means the first complete local JPEG matching the portrait route.

The original run only had pressure sampling for its second set. The following table compares second sets only, ten Camera activations each.

| Renderer | Sampled time (s) | Memory pressure (ms) | I/O pressure (ms) | Gaps over 100 ms | Android draw median (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 20.74 | 3734.8 | 34.1 | 22 | 292 |
| Reuse | 20.45 | 11.6 | 15.8 | 0 | 262.5 |
| Disabled | 21.51 | 3088.7 | 21.6 | 24 | 282.5 |

The game showed more memory pressure in both runs without reuse. The [earlier allocation study](camera-readback.md) measured allocation waits directly. Together these results support keeping reuse available. These three launches ran in the order shown. Memory pressure varied during the runs. The later comparison above reversed the two settings on a new build. The result does not predict an individual exit or establish a general Wi-Fi improvement.

## What the slow exits showed

The [REDMAGIC study](control-redmagic.md) found slow exits on PengVIn. This follow-up added timestamps inside the mod. In the first run, three of 20 exits took more than 400 ms to draw.

| Tap | Touch to request | Validation to Back | Back held | Longest overlapping tick gap | Mode change to published portrait | Android draw |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12 | 21.5 | 50.7 | 507.8 | 431.4 | 15.6 | 681 |
| 14 | 21.7 | 306.0 | 134.6 | 308.9 | 5.6 | 533 |
| 18 | 19.1 | 575.3 | 133.2 | 617.2 | 15.4 | 832 |

All times are milliseconds. On tap 18 the request reached the mod in about 19 ms. The game took another 575 ms to press Back. On tap 12 Back stayed down for 508 ms despite a requested 130 ms hold. In both cases the first portrait was published within 17 ms of the mod detecting the switch out of Camera.

With reuse disabled on the rebuilt executable, taps 30 and 36 took 507 and 538 ms to draw. On tap 30 the mod detected the change 293 ms after releasing Back. On tap 36 it held Back for 427 ms. The two cases differ even though both reached the mod within 18 ms of the Android event by the clock estimate. The largest offset and timestamp uncertainty across this study was ±2.70 ms.

A tick gap spans consecutive entries into the companion's game callback. It can start before the request, extend past publication or overlap a hold. Do not add it to the other columns. The trace cannot say which function or thread blocked the next tick. It also cannot resolve the separate post-status delay seen in the earlier study.

## How to reproduce it

Each of the original three PengVIn 0.3.3 launches used a separate copy of the same story save, a private 1920 × 1080 display, frame generation off and the same packaged relay. The local model was paused during each game. We left the vehicle and ran an unmeasured Camera warmup. Each launch then had two sets of ten open/exit pairs with the same instrumented companion plugin (SHA-256 prefix `b51086c701925df0`). The plugin sent timestamps to a bounded queue and a separate thread wrote to RAM. All 120 measured taps matched a desktop return, an Android draw and a commit. No probe events were reported lost. Twice the home grid check caught a different menu before input. We stowed and reopened the game phone and verified the icon before continuing.

1. **Original** used a copy of the selected launcher executable (`2573eecd884db326`). Its renderer already had earlier companion changes. It lacked the camera reuse patch.
2. **Reuse** used a private rebuild of the same launcher source with the [camera patch](../pengvin/ifruit-companion/pengvin-camera-readback.patch) applied (`b0231452e61a48be`). The renderer logged 20 allocations and 1,028 reuses across the 20 measured activations after warmup.
3. **Disabled** used that same rebuilt executable with `IFRUIT_CAMERA_READBACK=0`. We compared the two executable files byte for byte and checked the setting on the title process.

The REDMAGIC 9 Pro ran a separately signed Android build 57 preview. Game and handset connected through router Wi-Fi with no ADB forwards or reverse mappings. USB carried the test commands and clock probes. [Clock alignment and route checks](control-redmagic.md#desktop-timing-and-uncertainty) follow the earlier study. Android draw runs from the injected touch timestamp to the app drawing the matching portrait. It excludes physical touch detection, panel scanout and pixel response. The desktop subscriber and Android can receive different JPEGs on the same route.

We counted complete gaps over 100 ms between consecutive game callbacks during each Camera activation, from the mod's Camera mode change to its portrait mode change. A separate sampler read cumulative Linux memory and I/O pressure for the game's cgroup approximately every 20 ms. Each window runs from the last sample before Camera opened to the first sample after portrait returned. We reject endpoints more than 75 ms away. A pressure total measures time when at least one task waited for the resource. It does not assign the wait to a specific thread or allocation.

## Package check

Two builds of the PengVIn Linux archive were byte-identical. In a disposable launcher profile the packaged helper detected the installed patch with both executables and found the binary markers only in the rebuilt one. The installer upgraded and rolled back to the previous local archive with matching files. The release plugin and APK were unchanged. Gameplay used the private timing plugin and Android preview.

[Reproduce the analysis](../scripts/benchmark/README.md#pengvin-camera-exits) · [Original table](pengvin-exit-original.csv) and [trace](pengvin-exit-original.json.gz) · [Reuse table](pengvin-exit-reuse.csv) and [trace](pengvin-exit-reuse.json.gz) · [Disabled table](pengvin-exit-disabled.csv) and [trace](pengvin-exit-disabled.json.gz)
