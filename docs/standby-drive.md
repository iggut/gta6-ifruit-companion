# Driving without background alerts

[Set up the dashboard](driving.md) · [Test the signed app](../android/tests/dashboard_emulator.py)

A player who declines notifications can still see vehicle speed, turns and the remaining distance while iFruit is open. **Driving dashboard on standby** defaults to on. It does not grant notification access, enable background alerts or change the follow setting.

## Delayed directions after a network stall in build 67

A whole WebSocket message can wait behind a network stall. Even though the bytes arrive together, the directions inside can be old. In a disposable Android 16 foldable emulator, signed build 66 showed **Keep right in 459 ft** again when the test delivered a queued reading after 3.45 seconds. Its original lifetime was three seconds.

Build 67 sends one WebSocket ping when a driving reading expires without a replacement. The PengVIn and Vodka plugins echo the ping data on the same stream. Android drops directions ahead of that reply and waits for the next vehicle update. A missing reply triggers reconnection after two seconds. A vehicle exit cancels the scheduled check. Regular driving updates postpone it, and a responsive but quiet connection returns to its usual idle interval. The check needs no location access, video request or gameplay input.

### Physical Wi-Fi replay

On December 29, 2026, we paused only the packaged relay process. This held traffic on the existing connections while a local fixture continued to send snapshots every 250 ms. The Fold7 and REDMAGIC were connected at the same time. Each row is one shared pause.

| Initial reading | Pause | Both phones after the interruption | New connections at the fixture |
| --- | ---: | --- | --- |
| Vodka U-turn in 813 m | 3.5 s | Empty during backlog delivery, then keep left in 140 m | None |
| Vodka U-turn in 813 m | 8.5 s | Empty during pause, then keep left in 140 m | Two, 77 and 83 ms after resume |
| PengVIn right in 99 m | 3.5 s | Empty during backlog delivery, then keep left in 140 m | None |
| PengVIn right in 99 m | 8.5 s | Empty during pause, then keep left in 140 m | Two, 14 and 106 ms after resume |
| PengVIn right in 99 m | 3.5 s | Left in 43 m, right in 69 m, follow route for 84 m, at waypoint, then empty on exit | None |

The starting readings came from the [earlier game traces](#controlled-replay). Subsequent turns, arrival and vehicle exit were simulated. In the first two short trials the fixture stopped issuing directions 700 ms into the pause. After resuming the relay, we checked for a blank panel before issuing new guidance. The last trial changed directions during the pause and kept sending them. Both phones stayed on standby without another pairing. The host recorded eight-byte ping replies on both connections after each pause.

The [36 accessibility readings](drive-gap-screens.csv) give capture start and end times in milliseconds relative to each pause. Negative times precede the pause. Empty labels mean the standby screen had no driving panel. The windows span about two seconds. They cannot exclude a brief flash or establish when a changed turn first became visible. Connection times measure when the fixture received a new WebSocket request.

We used removable preview apps with the signed APK's bytecode and compiled resources, separate application IDs and a temporary signature. Notifications were denied. Pinned QR sessions ran over router Wi-Fi, with wireless ADB for Fold7 and USB for REDMAGIC and no port mappings. We removed both previews, verified the original app and recording lists, and stopped the relay. A router outage and a complete trip in a running game remain untested in this replay.

### Regression checks

Run `bash android/tests/transport/run.sh` to check expiry, ordinary updates, vehicle exit, unrelated replies and the timeout with a simulated clock. Run the following with a disposable foldable emulator and the bundled APK to exercise the relay and Android UI.

```sh
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/dashboard_emulator.py --foreground
```

The signed 66 to 67 upgrade preserved pairing, miles and notification denial. A queued turn before the ping reply stayed hidden. With the reply withheld entirely, Android opened a new connection and showed a different turn without requesting video or sending game input.

## Pairing with the game map open in build 66

In [build 65](drive-fold.md#what-matched-the-host), both physical phones lacked the driving panel at first pairing. We reproduced that symptom with the signed APK in a disposable Android 16 foldable emulator. The opening session showed **Waiting for the game…** and accepted fresh vehicle readings, but only messages could appear before the first video frame.

Build 66 uses the current authenticated session to show speed and guidance while the phone is hidden. It uses the same dashboard switch, units, expiry and prompt priority as standby. The app keeps waiting for the game phone and yields the display when it opens. There is no new subscription or permission.

![Android build 66 showing a left turn in 61 m and 977 m remaining above Waiting for the game](images/drive-66-waiting.png)

The screenshot uses synthetic guidance. To repeat the signed Android check, run the following from the repository root with the foldable emulator set up.

```sh
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/dashboard_emulator.py --waiting
```

The test opens the bundled APK through the local relay with notifications denied. It checks guidance with and without a video viewer, changing units, vehicle exit, the dashboard switch, and the size, label visibility and separation of the four standby buttons. A single 150 ms ready pulse between unavailable states caused no wake. Once controls returned, the fixture recorded one unlock and the panel yielded to video.

The signed build 65 to 66 upgrade kept pairing, miles and notification denial in the foldable emulator. The foreground test also covered a missing viewer, backgrounding, a disconnect and vehicle exit. The compact test restored directions after calls and offers at 200% text in 960 × 840, 1080 × 960 and 1728 × 930 windows.

### Closing the map on PengVIn

An early build 66 preview displayed directions on both phones but stalled on **Tap to reconnect** after closing the map. The host reported controls available for one poll, unavailable again, then available. Tapping reconnect on one phone opened the game phone. The trace alone cannot identify exactly when the game received the original command.

After seeing fresh vehicle status with controls unavailable, the revised app waits for ready snapshots at least 350 ms apart before requesting a native phone wake. An intervening unavailable status resets the wait. This adds a short delay after a map interruption. A normal launch with controls already available skips the delay. The app retains fresh guidance during the wait and keeps the existing protection against duplicate wake requests.

We repeated four closes on December 29, 2026. Both phones used the same PengVIn game. Each row represents **one shared game transition**.

| Starting state | First brief ready poll | Sustained ready from | First visible phone poll | Both dashboards after stowing |
| --- | ---: | ---: | ---: | --- |
| Preview update | 227,546 ms | 228,820 ms | 229,547 ms | Direct to pin, ahead right, 1.0 km |
| Both apps restarted, pin replaced | 267,923 ms | 269,198 ms | 269,743 ms | Left in 61 m, 648 m remaining |
| Fresh pairing with an active route | 308,565 ms | 309,834 ms | 310,561 ms | Left in 61 m, 554 m remaining |
| Fresh pairing without a pin, then pin added | 362,705 ms | 363,978 ms | 364,704 ms | Left in 61 m, 1.3 km remaining |

The game phone opened automatically all four times. These times are offsets in the [host trace](drive-wait-pg.csv.gz), sampled approximately every 182 ms. They cannot measure touch latency or count wake commands from each phone. We stowed the game phone through the host after each opening. On the last run, both handsets initially showed **Set a waypoint** twice with the map still open, then changed to the new turn before the game resumed.

All 20 PengVIn [accessibility readings](drive-wait-screens.csv) matched a host poll in their own capture window. Run `bash android/tests/run.sh` to replay them through the Android dashboard formatter. The same test feeds the four readiness transitions into Android’s wake logic with a simulated viewer. It uses the host poll times as receipt times, so it checks the decision independently of handset delivery delays. The earlier build 65 discrepancies remain in the [original replay](drive-fold.md#what-matched-the-host).

The physical phones used removable previews with the final Android bytecode and resources, a separate application ID and a temporary signing key. The desktop ran the earlier build 66 package during this Android-only revision. We used pinned Wi-Fi sessions with notifications denied, wireless ADB on Fold7 and USB on REDMAGIC, without port forwarding. The game ran in a copied profile. Afterward we removed the previews and verified the app inventories, recordings and 108 original save hashes. This PengVIn run did not cover a physical fold or sustained driving during startup.

### Live Vodka recovery in build 66

On December 29, 2026, both phones followed the same vehicle in stock Vodka over router Wi-Fi. **Opening the map can clear the dashboard.** Vodka stopped refreshing the vehicle reading during a pause. Within about three seconds the last direction expired. Both phones cleared it and recovered current guidance after play resumed without pairing again.

| Game and app state | Fold7 | REDMAGIC |
| --- | --- | --- |
| First pairing and pin set while paused | Waiting, no panel | Waiting, no panel |
| Back in play, game phone stowed | Left in 61 m, 701 m remaining | Same |
| Both apps returned from the background after the vehicle moved | Left in 59 m, 699 m remaining | Same |
| Pin replaced, then both apps restarted on the paused map and play resumed | Left in 59 m, 3.4 km remaining | Same |
| REDMAGIC switched to miles | Left in 38 m | Left in 124 ft |
| After advancing | Left in 22 m | Left in 74 ft |
| After reversing off the line | Right in 54 m, 3.4 km remaining | Right in 177 ft, 2.08 mi remaining |
| Second restart and resume | Right in 54 m | Right in 177 ft |
| Vehicle exit and re-entry | Cleared, then right in 54 m | Cleared, then right in 177 ft |

At the first mixed-unit stop the desktop HUD read **123 ft**. Android rounded the host's 37.659 m to **124 ft**. This comparison checks Android against the host reading. The HUD's rounding rule is unknown.

**Map recovery.** An initial automated sequence sent Escape twice and left the game paused. The expected standby screen was unavailable, so we excluded that attempt from the screen comparisons. Exiting the menu fully restored vehicle data. On two later trials we waited for the reading to expire, stopped and relaunched both apps and resumed play with one Escape. Both apps waited without displaying an old turn. The [host trace](drive-wait-vod.csv.gz) shows fresh data at 282,698 and 390,797 ms and the game phone visible at 282,880 and 390,980 ms respectively. Both devices showed the live controls. We stowed the phone from the host to check the dashboards.

**Physical fold.** The tester reported guidance stayed visible or returned after unlocking on both cycles. The [display samples](drive-wait-vod-displays.csv) independently captured one complete cycle. The cover at 1080 × 2520 gave way to the inner display at 1968 × 2184 at 168,118 ms. The cover was locked at 178,594 ms and unlocked by 181,137 ms. Samples 24–25 on the inner display and 27–28 after unlocking showed the same left turn in 61 m. Sample 26 was unavailable during lock and excluded on both phones. Sampling cannot rule out a brief blank screen.

**Replay.** Run `bash android/tests/run.sh` from the repository root. For each of the 104 [Vodka screen readings](drive-wait-screens.csv), the Android formatter matched at least one host poll inside the capture window. There were 52 readings per device, with 90 populated panels and 14 expected absences overall. Of the 104, 70 were repeated observations of the original turn during the fold check. The test also replays expiry and wake decisions for both restarts with a simulated viewer. Capture windows of roughly two seconds cannot establish display latency.

All populated screen samples showed zero speed. Running `python3 scripts/benchmark/drive_trace.py docs/drive-wait-vod.csv.gz` compares speed with displacement during 31 moving intervals. The median absolute difference was 0.199 m/s and the 95th percentile was 1.409 m/s. Both values come from game data. Independent calibration, a full trip and recovery from a Wi-Fi outage remain unverified here.

**Setup and cleanup.** The packaged build 66 VISE plugin ran in a new Proton Experimental 11.0 (20261209) prefix with copied settings, saves and a warm shader cache. This was one launch with an existing game profile. The desktop helper served the bundled signed APK. Both physical phones ran removable previews matching its bytecode and compiled resources, with a separate application ID and temporary signature. We used pinned QR sessions with notifications denied, wireless ADB on Fold7 and USB on REDMAGIC for inspection, and no port forwarding. After removing the previews we verified the original app inventories, recording lists, runner files, package checksums and 108 save hashes.

## How the connection works

PengVIn and the Vodka VISE plugin advertise `drive_dashboard` with authenticated WebSocket status, including when the player is on foot. Android can retain the connection as it puts the game phone away, then display a reading when the player enters a car. This matters on Vodka, which does not advertise PengVIn's standby message extension.

With the dashboard enabled, the foreground listener takes readings directly from the current socket. A fresh vehicle reading can outlive a temporary loss of in-game phone controls. Each reading expires according to its remaining lifetime, less the measured delivery delay. Leaving a vehicle, losing the socket or leaving standby clears the reading. A missed update cannot extend its deadline. Calls and timed prompts still take priority over the panel.

When the user has enabled background alerts, the service maintains its own subscription for notifications. An older host without foreground standby support can still supply the panel through that service. A periodic service refresh cannot override an active foreground subscription.

## Android 16 checks

The following emulator and physical results cover the earlier build 42 standby behavior.

The signed app came from a local native relay in a disposable emulator. In the `--foreground` case the test denied notification access, checked that background alerts were off and verified that no notification or handset service appeared.

- A Vodka-style host started on foot. After entering a vehicle, the test switched units, opened and closed the emulated foldable, and kept a right turn in 0.31 mi at 45 mph. The same subscription covered the transition to standby.
- A silent connection expired the reading. Breaking the socket cleared the next one. Reconnecting showed a different turn, and leaving the vehicle cleared it. No game input or additional video request accompanied these changes.
- Going Home closed the subscription. Returning to iFruit restored the route on standby. With the dashboard disabled, a PengVIn-style host could still deliver a message without displaying the route.
- With notifications enabled, the foldable test retained units and guidance through three posture changes. At 200% text size the separate layout test checked narrow, wide, short and simulated cutout windows. An incoming call replaced the panel and clearing it restored the route.

The emulator's posture and display size are controlled separately. These tests do not exercise Samsung's physical hinge or a real lock-screen transition on a folding phone.

## Physical phones over Wi-Fi

The Fold7 cover used 1080 × 2520 at 420 dpi. REDMAGIC used 1116 × 2480 at 460 dpi. Separate Android preview installations left the existing packages in place. Both reported notification permission denied. The packaged relay used pinned Android pairing over the router WLAN. ADB handled setup and inspection with empty forwarding and reverse lists.

### Controlled replay

A disposable host sent selected readings from the [PengVIn](drive-26-pg.csv.gz) and [Vodka](drive-26-vod.csv.gz) driving traces. These are individual readings, held long enough to inspect both screens. The first host profile omitted the standby message extension. The second enabled it.

| Input | Observed on both phones |
| --- | --- |
| Vodka at 108,964 ms | 48 km/h, U-turn in 813 m, 932 m remaining |
| PengVIn at 368,168 ms | 53 km/h, right in 99 m, 415 m remaining |
| Direct bearing with no road | Ahead left, 115 m |
| Empty, expired or out of vehicle | No panel |
| Stop sending for four seconds, then change the route and resume | Old panel disappeared. Keep left in 140 m appeared. |

![Fold7 cover, right turn in 99 m](images/drive-42-pg-cover.png)

![REDMAGIC, U-turn in 813 m](images/drive-42-vod-redmagic.png)

The UI check compared visible controls with Android accessibility labels and checked button bounds and label pixels. Both previews had one established connection each while on standby, with no handset service or notification.

### Live driving on both runners

Each private game used a copy of the same truck save, the packaged plugin and the Linux relay. Both phones connected at once using separate preview packages built from the same Android sources as the signed APK. The Fold7 used wireless ADB for inspection and REDMAGIC used USB. Each phone reached the desktop over Wi-Fi without ADB forwarding. We saw one established relay connection per handset on standby. Notification permission stayed denied and the background handset service was absent at each accessibility check.

1. With the game phone stowed, both dashboards showed **0 km/h · Set a waypoint**. We chose the same destination in each game map. Both handsets showed **Turn left in 435 m · 1.3 km remaining**. On Vodka the old reading expired while the map was open. The turn appeared after closing the menu.
2. We accelerated, then reversed. Both handsets followed the updated guidance. The table below links the live dashboard crops during reverse. Times are milliseconds since the start of the corresponding desktop trace.
3. When the driver got out, both panels cleared. Re-entering the truck restored the left turn in 435 m on PengVIn and **Keep right in 784 m** on Vodka. With these key bindings, E exited the truck on PengVIn. E left the driver in the vehicle on Vodka and F worked. The log retains the first attempt separately.

| Game | Fold7 cover capture | REDMAGIC capture | Matching host poll | Both screens |
| --- | --- | --- | --- | --- |
| PengVIn | [189408–189704](images/drive-42-live-pg-cover.png) | [189372–189705](images/drive-42-live-pg-redmagic.png) | 189590 · 8.258 m/s, keep right in 784.28 m | 30 km/h, keep right in 784 m, 2.0 km remaining |
| Vodka | [143127–143397](images/drive-42-live-vod-cover.png) | [143107–143469](images/drive-42-live-vod-redmagic.png) | 143220 · 7.683 m/s, left in 369.56 m | 28 km/h, left in 370 m, 1.2 km remaining |

All 26 [Android accessibility observations](drive-42-screens.csv), including empty panels, matched at least one status poll within the request window in the [PengVIn](drive-42-pg.csv.gz) or [Vodka](drive-42-vod.csv.gz) trace. Each log uses its own monotonic clock origin. The observer waited 180 ms between polls and marked the midpoint of each request. The vehicle flag describes the presence of a fresh vehicle reading. A paused game can lose that reading while the player is still seated.

Accessibility dumps can wait for the screen to settle. The two acceleration checks per runner labelled `pulling` returned after the truck stopped. We used the four shorter screenshot windows above to check motion. These observations verify agreement with the plugin at sampled times. They cannot measure display latency, calibrate vehicle speed or establish the accuracy of an entire route.

After testing we removed the preview apps, checked the installed package paths and versions, restored the private test files and compared the 108 live save files with their original hashes. The signed APK was tested in the emulator. Physical testing used the Fold7 cover and the REDMAGIC portrait display. [Later in-game tests](vehicle-switch.md) covered changing to a different vehicle. [Build 48](drive-fold.md) later covered a physical display handoff with controlled guidance.
