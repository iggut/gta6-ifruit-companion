# Driving with a downloaded map and spoken guidance

Tested on 31 December 2026 with the [1.1.0 development branch](companion-goals.md), PengVIn on Linux and stock Vodka with VISE under Proton. A REDMAGIC 9 used an isolated Android preview over Wi-Fi. Its separate app ID and signing key kept the installed app and pairings intact.

## Results

Both runs started from independent copies of the same save. Android **Nearby → Food** placed the game waypoint 372 m away in a straight line. The initial route was 662 m, with a left in 61 m followed by another left 18 m later. A test-only VISE script asked the game's AI to drive the truck to the waypoint in live traffic. It steered independently of the companion and took a different road. That exercised rerouting and U-turn guidance. The route length changed during the trip.

| In-game observation | PengVIn | Vodka |
| --- | ---: | ---: |
| Peak vehicle speed | 47.8 km/h | 45.2 km/h |
| First left warning / immediate cue | 62 m / 17 m | 61 m / 16 m |
| Immediate U-turn cue after rerouting | 33 m | 36 m |
| First right warning / immediate cue | 146 m / 36 m | 145 m / 35 m |
| Next distinct right warning | 148 m | 147 m |
| Arrival cue, rounded | 35 m | 34 m |
| Stopped distance from pin, rounded | 13 m | 13 m |
| Completed playback events including voice confirmation | 9 | 8 |

The road data disappeared near the destination on both drives. Android switched to the direct pin and announced arrival within the 35 m threshold. The final distance comes from the game's rounded horizontal waypoint offsets. The phone's media player logged completion for every prompt in these two runs. This confirms the bundled voice playback path. No microphone recorded the speaker and the phone had no local English TTS engine.

## Fold7 and stock Vodka through arrival

On December 31 we repeated the Food route with stock Vodka, VISE and the Fold7 over Wi-Fi. The isolated build 78 preview had the same code and resources as the signed APK. We cleared the relay’s 886 × 886 map after the phone downloaded it. This drive still used the manually aligned 708 m square.

Android system speech completed **eight prompts**. The two-turn preview started at 62 m and finished in 3.81 seconds. The immediate left came at 17 m. On rerouting, “Prepare to turn around” at 42 m finished 1.09 seconds before “Turn around” started at 28 m. A right preview at 148 m played once through a traffic stop. Android gave the immediate instruction at 36 m and previewed the next right at 148 m. Road guidance ended before that turn. Arrival played at 34 m and the truck stopped about 13 m from the waypoint.

Peak sampled speed was 46.5 km/h. The independent PC recorder stopped and missed 10.2 seconds between road readings of 490 m and 376 m. The handset stayed connected. Every system speech start had a matching completion and there were no duplicate junction warnings. These are real handset playback callbacks. We did not independently listen to or record the speaker.

## Build 77 in live traffic

We repeated the Food route with signed Android build 77 (823cd3c) on a disposable Android 36 emulator. Each game used its own save copy and paired separately. We downloaded a square from the parked truck’s 2D map, set its width to 708 m and cleared the PC map before setting the waypoint. The pin was 365 m north of the truck, 11 m beyond the edge of the square. The route continued onto the grid.

For these runs a test-only Android speech service returned local English audio synthesized with eSpeak NG. We measured the app’s system speech callbacks with emulator audio output disabled. These checks cover the path from live game telemetry through Android playback completion. They do not measure loudness, intelligibility or a vendor voice’s timing.

Both runners reported the same initial route and Android finished “In 60 meters, turn left. Then turn left.” in 3.32 seconds on each. The immediate left started at 16 m on PengVIn and 18 m on Vodka. After rerouting, both completed a single “Turn around.” issued at 31 m.

* **PengVIn** peaked at 49.5 km/h. The first right preview at 149 m finished in 2.65 s. During a traffic stop Android showed 73 m to the turn and the game showed 242 ft. The preview did not repeat. Android gave the immediate cue at 35 m and previewed the next right at 148 m. Road guidance ended before that second turn. Android switched to the direct pin, announced arrival at 34 m and showed the truck stopped about 13 m from the pin. All seven system prompts finished.
* **Vodka** peaked at 44.1 km/h. The observer timed out under host memory pressure after 86 seconds of waypoint samples, with 396 m of road left. Android displayed “Waiting for the game” and issued no further prompts before shutdown. This run only verifies the first three navigation cues.

## Android system speech

On December 31, signed build 76 passed a [separate speech test](../android/tests/gps_voice_emulator.py) with the native relay and simulated driving data. A test-only Android speech service returned locally synthesized English audio through the system playback interface. The app completed “In 100 meters, turn right. Then turn left.” at 10 m/s. At a second junction we interrupted GPS fixes mid-sentence while continuing to send vehicle status. The app stopped the stale preview and did not repeat it when fixes resumed. At 15 m the test engine returned an error. The bundled “Turn right now” started and finished once.

These results cover the Android speech callbacks and the fallback on an emulator. The two live drives above used the bundled player throughout. A handset with its own offline voice still needs a listening check.

## Fold7 speech timing

A separate [handset test](../android/tests/gps-voice/HandsetSpeech.java) on the Fold7 used Companion’s voice selection and GPS phrases. It requested synthesis into private temporary WAV files and verified non-silent samples. It never opened a screen or played audio. The test process reported Google’s local US English voice. We left the phone’s Samsung speech preference unchanged.

At 10 m/s the urgent instruction starts at 30 m. Previously a full sentence could start at 50 m, leaving only two seconds to finish. Build 77 now chooses the preview length based on time to the urgent cue. The second turn stays on screen.

| Distance to turn | Time until urgent cue | Preview | Fold7 audio length |
| --- | ---: | --- | ---: |
| 100 m | 7 s | Distance and two turns, metric | 3.866 s |
| 100 m | 7 s | Distance and two turns, imperial | 4.363 s |
| 70 m | 4 s | Distance and first turn, metric | 2.450 s |
| 50 m | 2 s | Prepare to turn right | 1.537 s |

The signed build 77 emulator test confirmed the three preview lengths at 100, 70 and 50 m. It also verified cancellation on an expired fix and one bundled fallback after an urgent speech error.

The urgent cue lasted 1.197 s and arrival lasted 1.203 s. These durations exclude engine startup and vary by voice and speaking rate. They measure synthesis on the handset. The live drives above predate this change.

To repeat the silent check, use a dedicated Android test device with an installed local English voice. Build the separate test APK with `bash android/tests/gps-voice/build-handset.sh /absolute/path/speech.apk`. Verify that `com.gta6.ifruit.speechcheck` is absent before installing. Substitute the test device serial for `SERIAL` and use a new output file.

```sh
adb -s SERIAL install -t --no-incremental /absolute/path/speech.apk
adb -s SERIAL shell am instrument -w com.gta6.ifruit.speechcheck/com.gta6.ifruit.HandsetSpeech
adb -s SERIAL uninstall com.gta6.ifruit.speechcheck
```

A passing run reports the engine, language, six durations and instrumentation code `-1`. The test needs no microphone, camera or network permission.

## One download per drive

We opened each game's north-up 2D pause map, took a screenshot of the isolated game window and approved a square in desktop setup. Android downloaded and aligned the still while the truck was parked. **Clear PC map** removed the relay copy before either drive began. The phone continued to pan the roads beneath the live route, places and heading arrow. The paired connection remained active for telemetry. No map pixels are in the test fixtures or the shipped packages.

* PengVIn used an 821 × 821 crop set to 681 m. The pin fell outside its north edge. The live diagram continued over the grid.
* Vodka used a 1037 × 1037 crop set to 834 m. The pin fit but a strip of pause-menu navigation remained visible at the top. The updated client marked the original position with a grey dot instead of a second heading arrow and fitted the view to the image.

These widths depend on game zoom and crop size. For better coverage zoom out inside the game before capturing. A single still covers only the visible area. See [capture and alignment](interactive-gps.md#download-the-game-map-on-android).

## Counting image requests

A separate [Android 36 emulator test](../android/tests/gps_map_emulator.py) used a synthetic card and signed builds 75 and 76. A counter in a temporary relay build recorded **one GPS image request** over the whole test. After clearing the PC copy, an 80 m eastward movement shifted the card 136.5 pixels west at the 600 m view width. Pausing position updates hid the image and resuming them restored it. Closing and reopening GPS preserved alignment. Choosing **Forget map** removed the image and it stayed gone on the next open.

We extended the test to adjust the same card to a width of 5,974 m and zoom in to the 150 m view. With build 75 the marker for the original capture covered every sampled pixel of a red test patch northwest of the player. Build 76 limits the opaque marker to a 12 dp radius and dims the rest of the captured icon area. All sampled pixels in the patch stayed visibly red. The relay counted **one image request** through movement, signal loss and recovery, reopening GPS, realignment, zoom and removal.

The two live drives verified continued operation with the PC image removed. Only the emulator run counted requests. GPS still needs live telemetry from the game.

## Fixes checked during the drives

An earlier PengVIn run repeated the same right turn after a 1.776 s GPS gap. The app now remembers the junction across a brief outage while cancelling stale audio. The repeat runs on both hosts announced one immediate instruction at that right. A second issue affected fast reroutes. A short preview could be interrupted by the urgent cue. The phone now skips the preview when it has less than two seconds to finish. Vodka went straight to the urgent U-turn. PengVIn slowed enough for both cues to finish. [Regression samples](../android/tests/GpsTest.java) cover both cases.

The earlier REDMAGIC 9 driving checks used desktop map support through commit 01413d3 and Android guidance through 2a269b8. The Vodka map check also included the fit and capture-point changes in f971836. They did not exercise Apple hardware, native Windows, prolonged connection loss or automatic map extraction.

## Build 83 live second-turn cancellation

We repeated the opening of the [build 82 Food drive](interactive-gps.md#build-82-on-the-fold7-with-voice-and-automatic-roads) on both runners with the same Fold7 and build 83 (`0079aed`). The truck moved under game AI control. Time starts when the separate PC observer first saw the waypoint. Speech times come from Android callbacks rounded to a tenth of a second.

| Event | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Two-left preview started | 5.6 s | 5.6 s |
| PC first observed second left at 18 m change to right at 384 m | 6.9 s | 7.9 s |
| Android stopped the stale utterance | 7.0 s | 7.9 s |
| Immediate left started | 22.7 s at 17 m | 23.3 s at 16 m |
| Immediate left completed | 23.9 s | 24.6 s |

The preview started once and was cancelled once on each runner. The first left remained valid. Its immediate cue played once on each runner. Both focused checks ended after the first immediate cue. The earlier build 82 runs covered arrival. These timestamps establish event order within each log. Different device clocks and the PC sampling interval limit comparisons across logs. We did not record the speaker, so we cannot say exactly how much of the interrupted sentence was audible.

## Build 84 arrival boundary

Voice announces arrival below 35 m when both the direct distance and any available road distance are inside that boundary. Once announced, small corrections no longer interrupt the phrase. Either distance reaching 40 m resumes normal guidance. Clearing the pin resets arrival immediately.

The signed APK on a disposable Android emulator received a simulated drive from 34 m to 36 m and back to 34 m during bundled playback. The log showed one arrival start and one completion with no extra turn. The JVM regression also checks an alternate road route of 95 m to a pin 34 m away, leaving without a turn and clearing the pin. The previous planner failed the 36 m check. This test did not measure speaker output or repeat the in-game drives.

## Build 84 through arrival

We drove the same 662 m Food route on PengVIn and stock Vodka with VISE. Each session used a separate copy of the same save, the Fold7 preview built from `cbe28c8` and a fresh pairing. We selected Nearby → Food → Set pin on Android. A test script started the game AI driver five seconds after the pin appeared. The phone showed world coordinates X −6399, Y 2930 at the start, nearby roads during motion and two upcoming turns.

| Observation | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Two-left speech started after pin | 5.6 s | 5.2 s |
| PC first observed second turn change to right | 7.0 s | 6.9 s |
| Android stopped the outdated preview | 7.1 s | 6.9 s |
| Immediate left | 15 m | 17 m |
| Rerouted U-turn | 34 m | 34 m |
| First right preview / immediate | 149 m / 38 m | 145 m / 34 m |
| Next right preview | 147 m | 148 m |
| Peak speed | 45.7 km/h | 49.2 km/h |
| Arrival start / completion after pin | 124.3 s / 125.6 s | 130.4 s / 131.7 s |
| Final distance to pin | 12.6 m | 12.6 m |
| Largest gap between pinned PC samples | 1.540 s | 0.790 s |

Each Android log had seven system speech starts, one stale cancellation and six completions, including one arrival. The right previews covered distinct junctions with about 199 m and 39 m of road beyond them. Both routes lost the last turn before the immediate instruction, leaving direct distance for arrival. Neither drive crossed back above 35 m after arrival began. The emulator check above covers that reversal.

The PC observer and Android speech callbacks used separate clocks. The times show event order within each log and do not measure network latency. One PengVIn observation gap at 109.2 s exceeded the map lifetime, so continuous delivery is unverified. We did not measure acoustic output.

## Final turn at a snapped road endpoint

On the Food drives above, the last road point was about 12 m from the selected pin. The plugin accepted an endpoint within 15% of direct distance, bounded to 8–75 m. The tolerance shrank below the observed gap at about 80 m. That explains the switch to direct distance on both runners.

With [the plugin change](https://github.com/iggut/gta6-ifruit-companion/commit/cb93d39), a previously accepted endpoint can stay matched within 15 m of the pin. The exact endpoint, player and pin must match a successful sample less than 1.5 seconds old. Each observation still reads the current route and instructions. A fresh pin gets the original tolerance. A failed route read drops the match.

We repeated the 662 m Food drive with the same Fold7 preview APK (build 84), separate save copies and game AI. Distances below come from Android speech start callbacks, rounded to metres. Times are relative to the PC observer's first pinned sample.

| Observation | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| First right instruction | 32 m | 31 m |
| Final right preview | 147 m | 150 m |
| Final right instruction | 34 m | 33 m |
| Final right start / completion | 132.0 / 133.3 s | 133.1 / 134.4 s |
| Arrival start / completion | 136.2 / 137.4 s | 137.0 / 138.3 s |
| Peak speed | 47.2 km/h | 46.2 km/h |
| Largest gap between pinned PC samples | 1.691 s | 0.735 s |

On both runs, the Fold7 completed one immediate instruction for each of the two distinct right turns and one arrival. Each run cancelled the outdated two-left preview once. PengVIn completed eight system phrases and Vodka seven. PengVIn had time for an extra U-turn preview. The PC sample gap on PengVIn prevents a claim of continuous coverage. Android callbacks do not establish speaker audibility.

## Build 85 direct pin replacement and REDMAGIC 9 repeat

Previously, replacing an active waypoint directly without tapping **Clear pin** first kept the previous pin's arrival and turn-suppression state. `GpsPlan.PinTracker` now tracks `origin`, `offset` and `pin`, tolerates rounding jitter up to 15 m, and resets voice guidance when the pin is cleared, replaced or moved to a new game session. Minimal payloads without `origin`/`offset` still reset on a cleared pin. When a reset occurs during playback, `GpsVoice` clears pending guidance and stops any active prompt as `stale` without interrupting the spoken-guidance confirmation (`Cue.ON`).

### Automated verification

* **JVM suites** (`bash android/tests/run.sh`): passed, including `PinTracker` unit checks for jitter tolerance, 50 m replacement, session change, clear-once semantics and missing `origin`/`offset`.
* **Native relay GPS tests** (`cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml gps`): 8 passed.
* **Web client tests** (`node --test relay/test_web.cjs`): 90 passed.
* **Android 36 emulator** (`IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/gps_voice_emulator.py`): passed two-turn speech, stale cancellation, quiet recovery, single urgent fallback, arrival jitter survival and direct pin replacement resetting arrival without clearing the pin.
* **Android 36 map emulator** (`IFRUIT_EMULATOR_PORT=5578 IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/gps_map_emulator.py`): passed automatic roads, persistence, game-change refresh, 80 m east → 137.0 px west panning, stale/recovery, 5,974 m / 150 m zoom red patch check, Forget map, driving-east priority and **1 GPS image request**.
* **Fold7 silent `HandsetSpeech`**: passed on build 85 (`com.google.android.tts`, `en-US`, metric 3.866 s, imperial 4.363 s, 70 m preview 2.450 s, 50 m preview 1.537 s, urgent 1.197 s, arrival 1.203 s, instrumentation code `-1`).

### Live REDMAGIC 9 drives over Wi-Fi

The Fold7 screen was locked during the build 85 live window, so we ran the live drives on the unlocked USB-connected REDMAGIC 9 (`NX769J`) over router Wi-Fi using an isolated build 85 preview (`com.gta6.ifruit.preview`, bundled Ogg Opus voice, `STREAM_MUSIC` unmuted on speaker at volume 3/15). Both runners started from independent copies of the same save. On each drive, Nearby → Landmark (`[-37, 129]`, 134 m direct / 465.6 m road) was directly replaced with Nearby → Food (`[74, 365]`, 372 m direct / 661.6 m road) without tapping **Clear pin**.

| Observation | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Spoken guidance enabled (rel. to first pin) | −3.78 s / −1.90 s | −4.81 s / −2.92 s |
| First left preview / immediate | 62 m / 17 m | 61 m / 16 m |
| Rerouted U-turn (short preview skipped) | 34 m | 35 m |
| First right preview / immediate | 147 m / 29 m | 146 m / 32 m |
| Final right preview / immediate (snapped 12 m endpoint) | 148 m / 31 m | 148 m / 31 m |
| Arrival start / completion (rel. to first pin) | 186.61 s / 187.74 s at 31 m | 137.61 s / 138.73 s at 32 m |
| Peak vehicle speed | 45.7 km/h | 45.3 km/h |
| Final straight-line distance to pin | 12.8 m | 12.8 m |
| Bundled cues started / completed / duplicates | 9 / 9 / 0 | 9 / 9 / 0 |
| `USAGE_ASSISTANCE_NAVIGATION_GUIDANCE` audio focus pairs | 9 / 9 | 9 / 9 |
| Largest gap between pinned PC samples | 1.715 s (5.8 m travel) | 2.645 s (27.4 m straight, 25.0 m road) |

On REDMAGIC 9's `dumpsys audio` output, `MediaPlayer` recorded `usage=USAGE_UNKNOWN` in `new player` while `requestAudioFocus`/`abandonAudioFocus` recorded `USAGE_ASSISTANCE_NAVIGATION_GUIDANCE`/`CONTENT_TYPE_SPEECH` for all 9 cues on each drive.

An additional **PengVIn southbound dropped-pin drive** (Nearby Cancel kept `pin=None`, then a map tap set `[-90, -413]`, 422.7 m direct / 651.3 m road) exercised live rerouting: `Prepare to turn left.` was cancelled as `stale` and replaced by `Prepare to turn right.` **29 ms** later (8.34 s → 8.37 s after first pin). Peak speed reached 50.9 km/h, arrival played at 34 m passing the off-road pin, and subsequent loop turns (`route_m` 351 → 338 → 327 → 306 m) were distinct junctions. Its largest gap was 1.530 s (`[-6374.968, 2917.962]` → `[-6371.117, 2919.932]`, 4.3 m travel, road 598.4 → 595.8 m), showing that PengVIn's ~1.5–1.7 s title-thread stall is not specific to the Food approach (`[-6470.115, 3261.035]`, 5.8 m travel, road 207.2 → 204.3 m). On stock Vodka, the 2.645 s gap at 64.1 s (`road_m` 630.1 → 605.2 m) and 2.135 s gap at 138.6 s (`road_m` 23.4 → 11.4 m) occurred with host swap nearly full (`SwapFree: 248 kB`).

### Limitations

* No microphone recorded the room speaker; playback completion and audio-focus pairs confirm the Android audio path, not acoustic loudness or intelligibility.
* The Fold7 was lockscreen-locked during the build 85 live drives, so live system-TTS drive coverage remains build 84 plus build 85's Android 36 emulator test and Fold7 silent `HandsetSpeech` check.
* Sample gaps on both runners prevent claims of continuous telemetry delivery throughout every drive.

## Build 86 stale-drive reset and post-arrival pin replacement

When `GpsOverlay.MapView.update(...)` detected a direct waypoint replacement via `GpsPlan.PinTracker`, `receive(...)` immediately called `showDirections(reading)` with the previous pin's `Handset.Drive` before the next `status` packet arrived. If the vehicle was parked inside the 35 m arrival radius, that stale reading could falsely announce `"You have arrived."` for the new pin. Build 86 clears `reading = null` alongside setting `pinResetPending = true` whenever the pin changes.

### Automated verification

* **JVM tests** (`bash android/tests/run.sh`) and signed APK build 86 (`versionCode=86`, SHA-256 `5e3a38a5...`, cert `69a1472f...`): passed.
* **Android 36 voice emulator** (`IFRUIT_EMULATOR_PORT=5576 IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/gps_voice_emulator.py`): paused `status` updates while replacing the pin from `[140, 140]` to `[400, 140]` at `34 m` arrival; confirmed **zero false arrival** while status stayed paused and after resuming far away (`junction=(100, 300)`), then confirmed a second `"You have arrived."` once reaching the new pin (`junction=(8, 26)`).
* **Android 36 map emulator** (`IFRUIT_EMULATOR_PORT=5578 IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/gps_map_emulator.py`): passed with **1 GPS image request**.

### Live REDMAGIC 9 drives over Wi-Fi

Fold7 was actively running another user app, so we used only the unlocked USB-connected REDMAGIC 9 (`NX769J`, build 86 preview APK `com.gta6.ifruit.preview`, `STREAM_MUSIC` unmuted speaker `3/15`, bundled Ogg Opus voice). Both runners used independent save copies, replaced Nearby → Landmark (`[-37, 129]`, 134 m) directly with Nearby → Food (`[74, 365]`, 372 m / 662 m road), drove to arrival (`13.0 m`), and then **directly replaced the Food pin while parked inside 35 m** with a southbound map tap (`[0, -736]`, `743 m` road) without tapping **Clear pin**.

| Observation | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Spoken guidance enabled (rel. to first pin) | −13.23 s / −11.34 s | −3.42 s / −1.56 s |
| First left preview / immediate | 62 m / 18 m | 61 m / 16 m |
| Rerouted U-turn (short preview skipped) | 36 m | 35 m |
| First right preview / immediate | 147 m / 35 m | 149 m / 29 m |
| Final right preview / immediate (snapped 12 m endpoint) | 148 m / 35 m | 149 m / 39 m |
| Arrival start / completion (rel. to first pin) | 212.40 s / 213.56 s at 32 m | 143.98 s / 145.11 s at 32 m |
| Peak vehicle speed | 45.3 km/h | 49.5 km/h |
| Final straight-line distance to Food pin | 13.0 m | 13.0 m |
| Bundled cues through arrival / duplicates | 9 / 0 | 9 / 0 |
| `USAGE_ASSISTANCE_NAVIGATION_GUIDANCE` audio-focus requests | 9 (captured pre-turn) | 10 (incl. new route) |
| Post-arrival replacement to `[0, -736]` (`743 m` road) | 0 false arrivals; armed `Turn left now.` at 11 m | 0 false arrivals; armed `Turn left now.` at 12 m |
| Largest gap between pinned Food PC samples | 1.542 s (`5.2 m` travel) | 0.810 s (`10.6 m` travel) |

### Limitations

* No microphone recorded the room speaker; playback completion and `USAGE_ASSISTANCE_NAVIGATION_GUIDANCE` audio-focus events verify the Android audio path, not room loudness or intelligibility.
* Fold7 was intentionally untouched during the build 86 pass while the user was actively using it, so live system-TTS drive coverage remains build 84 plus the Android 36 emulator tests.
* PengVIn again showed a `1.542 s` sample gap near `[-6470.4, 3261.8]`; stock Vodka stayed under `0.810 s` throughout.
