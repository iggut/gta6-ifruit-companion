# REDMAGIC Camera controls on two running games

**Camera opened in about 300 ms on both games. Closing it was less consistent on PengVIn.** Eight of its 40 measured taps took more than 400 ms to draw. Seven were exits. Vodka's longest draw took 338 ms.

The [PengVIn exit follow-up](pengvin-exit.md) tracks Back presses, game ticks and returning portraits on REDMAGIC with buffer reuse on and off.

Each row covers 20 taps. All times are milliseconds from Android touch down. The 95th percentile is the 19th sorted observation. The desktop column measures the first matching JPEG received by a local subscriber. Status and draw refer to the phone.

| Game and action | Median status | Median desktop | Median decoded | Draw median / p95 / max | Commit median / p95 | Draw medians by set |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PengVIn open | 249 | 296 | 310 | 317.5 / 345 / 545 | 332.5 / 358 | 317.5 and 317.5 |
| PengVIn exit | 265 | 281 | 299 | 310.5 / 698 / 815 | 313.5 / 702 | 288.5 and 412.5 |
| Vodka open | 221 | 256 | 273.5 | 283.5 / 321 / 325 | 299.5 / 334 | 284.5 and 272.5 |
| Vodka exit | 191.5 | 221 | 252 | 264.5 / 300 / 338 | 267.5 / 304 | 249.5 and 274 |

All 80 taps in the completed sets produced a matching draw and commit. For 19 of 20 Vodka exits, the host also confirmed automatic stow. On the other exit it still reported the portrait when checked. Android logged another non-camera status after the portrait committed. That later status alone cannot confirm stow.

## Which delay to investigate

- **PengVIn** had two different kinds of slow exits. On tap 26 Android received the new status at 239 ms, the desktop received its first matching JPEG around 733 ms and Android drew at 815 ms. On tap 34 even status arrived late at 665 ms, followed by desktop receipt around 673 ms and draw at 698 ms. The [follow-up traces](pengvin-exit.md#where-the-wait-after-status-happened) separate input dispatch, mode change and publication. A smaller desktop delay occurred while waiting for portrait pixels. The cause of the original delay on tap 26 remains unknown.
- **Vodka** had eight exits where the phone drew more than 50 ms after the first desktop receipt. The slowest exit reached the desktop around 216 ms and drew at 338 ms. The median difference for all exits was 28 ms, computed per tap. These runs cannot isolate the contribution of the network from the separate subscriber queues.
- Once the returned bitmap was decoded, Android drew it within 16 ms on every measured tap. The [Fold7 results](control-routes.md) and [Vodka follow-up](vodka-control.md) used different sessions and plugin versions. This is not a controlled comparison between phones.

## How we checked each return

The REDMAGIC 9 Pro ran a temporary build of the Android 57 sources. Its separate package and signing key protected the installed app. We used the packaged Linux PengVIn plugin and the stock Vodka VISE plugin under Proton Experimental. Each ran on a private display with a copy of the same story save. Frame generation was off. We checked the loaded plugins against the local release archives. Their SHA-256 prefixes were `d4f25b3d64c26a72` for PengVIn and `b3bb781042cec270` for Vodka. The character stepped out of the truck before measurement. Both the phone and the desktop used router Wi-Fi. USB carried instrumentation only. No ADB forward or reverse mapping was active.

After a warmup, each game had two complete sets of ten open and exit pairs. The Android input command tapped the actual controls on the 1116 × 2480 layout. Timing began at the touch-down event timestamp. We required a matching host mode change, a new route, an Android status update, a staged bitmap, a draw and a frame commit for that route. A separate local subscriber had to receive a timed camera JPEG or an untimed portrait JPEG on the same route. A subsequent hidden status could never stand in for the portrait.

**Draw** measures when Android issued the bitmap draw. **Commit** measures the Android frame commit callback. The test excludes USB command startup, physical contact sensing, panel scanout and pixel response. It does not establish touch-to-photon latency.

## Desktop timing and uncertainty

The local subscriber timestamped the first complete JPEG on the matching route using the desktop monotonic clock. The USB helper returned eight Android monotonic timestamps before and eight after each set, excluding a warmup exchange. We used the shortest round trip at either end to estimate the earliest and latest possible clock offsets, retained the range covering both and allowed 1 ms on either side for drift. Android event timestamps add up to 1 ms of rounding uncertainty. The largest estimated timing uncertainty was ±2.67 ms. This assumes continuously awake devices and no larger clock excursions between probes.

The desktop and handset are independent subscribers. They can receive different frames on the same route. The difference between local receipt and phone draw can include different frame selection, delivery, decoding and Android scheduling. It is not a direct measurement of network delay. The end-to-end Android timings use only the handset clock.

## Interrupted attempts

- One PengVIn set stopped after one complete pair. A subsequent tap left the game on the same portrait route. The local picture showed an in-game message thread. A portrait ID alone cannot establish that the home grid is visible. We closed and reopened the phone and checked the Camera icon before subsequent opening taps.
- On another attempt the Android log buffer dropped the earliest events after three complete pairs. The next opening produced a draw and commit, but the collector could no longer verify the entire log prefix. The revised collector requires a unique match of the four immediately preceding events and validates every subsequent event. A Vodka attempt also stopped after two pairs when the icon check caught the message thread before the next tap. We kept all three interrupted sets out of the timing distribution.
- Vodka's first startup stopped logging at VISE map sprite setup. The game process had mapped VISE and had yet to map iFruit. The [packaged diagnostic](vise-startup.md) identified this stage on the saved log. The retry reached gameplay with the same settings. This is evidence of a recurring startup problem. The last log line does not identify the cause.

[Reproduce the tables](../scripts/benchmark/README.md#paired-desktop-and-android-control-timing) · [Relative timestamps](control-redmagic.json) · [Per-tap measurements](control-redmagic-events.csv) · [Summary](control-redmagic-summary.csv)
