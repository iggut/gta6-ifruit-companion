# Driving across a physical Fold7 display change

## Live navigation on PengVIn with build 65

**December 29, 2026.** During one physical fold cycle the owner saw guidance on both screens. On the cover and the inner screen, the Fold7 and the REDMAGIC both read **Turn left in 61 m · 977 m remaining**. The driver moved during the transition. Closing the Fold7 triggered the Android lock screen. After a normal unlock the route was still active in the same app process.

| Stage | Fold7 display sampled before the read | Observations from both phones |
| --- | --- | --- |
| Before opening, samples 1–4 | 1080 × 2520 | Left in 61 m, 977 m remaining |
| Open, 5–6 | 1968 × 2184 | Left in 61 m, 977 m remaining |
| Moving, 7 | Started at 1968 × 2184 | Left in 23 m, 940 m remaining. The read took seven seconds and could span the close. |
| Closed, 8–12 | 1080 × 2520 | No usable paired readings during the lock and unlock interval |
| After unlocking, 13–14 | 1080 × 2520 | Left in 34 m, 951 m remaining |

The trace cannot rule out a brief blank frame or establish continuous display while locked. The Fold7 used wireless ADB and the REDMAGIC used USB for inspection. Companion traffic used router Wi-Fi with no ADB port mappings. Both temporary build 65 apps kept the screen awake during testing, used separate application IDs from the regular installs and had notifications denied. This checks the packaged PengVIn plugin with a preview client. The [build 66 Vodka check](standby-drive.md#live-vodka-recovery-in-build-66) also captured one physical fold and unlock with live guidance. Repeated instrumented cycles using the release-signed app remain to be verified on both runners.

### Longer route and recovery

Changing the waypoint gave **2.4 km**, then **5.2 km** of road guidance. The latter was 3.85 km in a straight line. We stopped and relaunched each preview separately. Each launch opened the game phone. Stowing it restored **left in 34 m · 5.2 km remaining** on both devices without pairing again. Driving off course with the same pin changed both displays to **right in 277 m · 4.7 km remaining**. We did not complete the trip or interrupt the network.

Removing a new pin returned both panels to **Set a waypoint** with the map open and again in play. Leaving the vehicle hid both panels and re-entering restored them.

### What matched the host

The [screen observations](drive-fold-screens.csv) contain 48 accessibility reads and six cropped speed readings transcribed into the same format. The [JVM replay](../android/tests/DriveTraceTest.java) uses the production dashboard formatter on the [2,632 host polls](drive-fold-pg.csv.gz). It requires a matching value within each capture interval. **46 of 48 accessibility reads and five of six crops matched.** Two-second or longer accessibility reads can span multiple updates. A match gives no frame age or guarantee that every intermediate maneuver appeared.

* Both initial reads during pairing had no panel. The map was open, the host reported a vehicle at rest and game phone controls were unavailable. A fresh launch can show a waiting screen while it tries to open the game phone. [PhoneSession](../android/src/com/gta6/ifruit/PhoneSession.java) requires available controls for its automatic return to standby. We did not log the client's exact state during these two reads. [Build 66](standby-drive.md#pairing-with-the-game-map-open-in-build-66) reproduced the missing panel in an emulator and restored guidance during a new live pairing. Once in standby, both phones displayed updates even with controls unavailable.
* During acceleration both screens showed 27 km/h. The next crops showed 35 on the Fold7 and 32 on REDMAGIC. The last poll before the REDMAGIC capture showed 32 at 468,127 ms. Its first in-window poll showed 35 at 468,310 ms. Both later showed 8. The captures were asynchronous. The replay retains this discrepancy and does not extend the matching window.

Across 107 moving intervals the absolute difference between mean vehicle speed and planar displacement per second was **0.196 m/s median, 2.637 m/s p95 and 9.012 m/s maximum**. The largest difference occurred as vehicle speed dropped from 25.18 to 3.33 m/s. Both inputs came from the game, so independent speed calibration is still open.

Run from the repository root.

```sh
bash android/tests/run.sh
python3 scripts/benchmark/drive_trace.py docs/drive-fold-pg.csv.gz
```

The game used a copied profile. After removing the previews we checked the existing app inventories, recording lists, 108 original save hashes, runner and plugin hashes and distribution checksums.

## What the handset showed

**December 28, 2026 · Local 1.0.0 preview.** With build 48 on the Fold7, the dashboard showed **47 km/h, keep left in 140 m, 1.2 km remaining** before opening, on the inner display and again after closing. The game host was simulated. These checks exercised Android and the native relay over router Wi-Fi. For driving in the games see the [vehicle switch tests](vehicle-switch.md).

![Fold7 cover showing the speed, keep-left arrow, turn distance and remaining road distance](images/drive-48-cover.png)

![Fold7 inner display showing the same readings with the speed and guidance spaced apart](images/drive-48-inner.png)

The owner opened and closed the Fold7. We sampled Android's posture, foreground activity, process and display size. At each settled position we compared the accessible description and the dashboard crop, and checked the four visible standby buttons for overlap, touch size and rendered text. The images above exclude the rest of the handset screen.

| Observation | Rendered pixels | Effective density | Standby actions | Shortest button height |
| --- | --- | ---: | --- | ---: |
| Fold7 cover, before | 1080 × 2520 | 420 dpi | Two rows | 126 px |
| Fold7 inner, landscape | 2184 × 1968 | 334 dpi | Two pairs with centre space | 100 px |
| Fold7 cover, after | 1080 × 2520 | 420 dpi | Two rows | 126 px |
| REDMAGIC, portrait control | 1116 × 2480 | 460 dpi | Two rows | 138 px |

The two cover crops were byte-identical. The app process survived. The activity temporarily lost foreground status during closing, then resumed. The Fold7 opened new status connections. The test host saw no additional video request during that cycle. The REDMAGIC remained connected. Both phones then showed a new direct bearing ahead left at 115 m, cleared an expired reading and restored the original turn. The readings after closing rule out a frozen last picture. The samples cannot rule out a brief flash or measure the exact interruption.

## Why a wake attempt matters

During a first cycle on build 47 the owner saw guidance on both displays. We also observed several touch events in the preview, video requests and sleep/resume transitions. A later cover check showed **Tap to reconnect** and missed the next turn. Simulating a successful video open and stow restored it. That run alone could not isolate a hinge problem.

We then tapped the standby wake hint while the host kept the game phone hidden, reported no video viewer and continued sending valid vehicle readings. On a disposable foldable Android 16 emulator, build 47 failed to show the new keep-right instruction in the 15-second wait. Build 48 returned to standby and displayed **Keep right in 459 ft** without sending a game command. The same input on the Fold7 cover and REDMAGIC previews produced a new **113 km/h, keep right in 435 m, 38.4 km remaining** reading. Both later accepted a change back to the first turn. A separate physical fold on build 48 followed that recovery.

With the dashboard enabled, the app now returns the connection to standby after at least 3.5 seconds of overlapping, fresh vehicle reports while waiting for an unavailable viewer. It waits for a qualifying status update, so this is a minimum interval. An open phone, a sent wake command, a prompt, a missing visibility flag or an expired reading prevents this fallback. It does not stow the phone to recover. Build 49 also checks that the client actually uses header authentication. A legacy URL client cannot subscribe, even when a server advertises support. The [session tests](../android/tests/SessionTest.java) cover these conditions.

During fixture development we found that HTTP polling omitted the vehicle while the WebSocket still advertised it. The app interpreted each poll as a vehicle exit. Both versions in the controlled comparison used the [corrected fixture](../android/tests/emulator.py) with consistent readings on both paths.

## Short windows at 200% text

Build 46 lost the in-app call actions at 960 × 840 and 1080 × 960 in a resized Android 16 emulator. A 1728 × 930 window exposed only 78 pixels of a call button at 480 dpi. At the smallest size, Android could report the full standby button bounds even when their labels were clipped.

The compact layout uses the available height after insets. It can move the shortcuts into one row, temporarily give the window to a prompt and restore the shortcuts afterward. A density change can retain old pixel heights, so the app reapplies the 52 dp prompt button height.

| Build 46 · clipped call | Build 49 · buttons restored |
| --- | --- |
| ![Only the caller's name and standby shortcuts are visible](images/drive-46-call.png) | ![The incoming call has both Decline and Answer buttons](images/drive-49-call.png) |

The [compact test](../android/tests/dashboard_emulator.py) uses a disposable Android 16 foldable with notifications denied. It checks painted labels and at least 48 dp of clickable area, taps **Decline** on the incoming call and **Later** on a timed message, verifies exactly one intended response per tap and waits for the route to return. It then checks the wide display again. The [foreground test](driving.md#verification) covers the unavailable viewer, expiration, connection loss, route replacement, exiting a vehicle and resuming the app.

## Rerouting during a display change in build 64

The optional driving notification updates at most once per second during continuous guidance. In a signed build 63 test, the relay sent **Turn right in 494 m** followed by **Keep left in 140 m** within that second. We then stopped sending readings. After 1.25 seconds Android still showed **Turn right in 494 m**. The service had updated its saved reading and skipped the notification update, relying on another reading to trigger publication.

Local Android build 64 keeps the next notification update scheduled. It uses the latest valid reading and the current choice of units when that update runs. Changing units does not renew the route's lifetime. Vehicle exit, expiry and connection loss clear pending guidance.

In a disposable Android 16 foldable emulator we read the active driving notification itself. A sequence of right, left and keep-left instructions ended with **Keep left in 140 m** without another report. A vehicle exit and a separate 250 ms reading each cleared the notification without a later reappearance. With a stationary fixture, tapping the dashboard changed the notification from 494 m to 0.31 mi and back without a fresh game message.

The same test changed the turn as it requested each posture. The visible dashboard's accessibility description and the active navigation notification agreed after the display settled.

| Simulated screen | Dashboard and notification | Remaining route |
| --- | --- | --- |
| Inner, 1968 × 2184 | Keep left in 459 ft | 1.07 mi |
| Cover, 1080 × 2520 | Turn right in 295 ft | 1.07 mi |
| Inner, 1968 × 2184 | Turn left in 0.31 mi | 1.07 mi |

Both layouts ran at 420 dpi. The test checked process continuity, the rendered dashboard and controls, the space at the centre of the open screen, and the absence of new touch, button or unlock commands. It cannot detect every transient frame during the change. The emulator used a synthetic route through the native relay. Physical Fold7 evidence above is from an earlier build.

A separate signed upgrade from build 63 to 64 on the emulator retained pairing, miles and the user’s decision to deny notifications. With notifications denied, the foreground dashboard kept guidance through a simulated fold and cleared stale directions after a disconnect.

To repeat this [foldable test](../android/tests/dashboard_emulator.py) with the bundled APK, run the following from the repository root on a configured emulator host.

```sh
IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/dashboard_emulator.py --fold
```

## Signed package checks

Build 48 passed all three short-window cases and the foreground recovery check. A separate signed upgrade from build 46 to build 48 retained the pairing and the choice of miles. Build 49 adds the legacy-client guard. Its foreground test passed the unavailable viewer, expiry, connection loss, vehicle exit, backgrounding and dashboard-disabled message checks. Its 16 session cases include an already sent wake, a game-opened session and a legacy client against a host that advertises header support.

The signed build 46 to 49 upgrade also kept pairing, notification denial and miles. All three compact sizes passed after the upgrade. We observed timeouts in earlier emulator attempts, including a host emulator process exit with a crash dump. We repeated the foreground and compact runs in fresh emulators and ran the final upgrade and compact check alone. Only the completed runs count as passes. The cause of the emulator failures is unresolved.

## Limits of the controlled checks

For the earlier controlled comparison, both physical phones used temporary application IDs. Their Android bytecode and compiled resources matched the signed APK for the corresponding build. The relay used QR pairing and pinned TLS. The Fold7 used wireless ADB and the REDMAGIC used USB for inspection and setup. There were no ADB port mappings on the phones. Notifications stayed disabled. We removed the previews, compared the existing package paths and versions and stopped the test listeners.

The physical comparison covers one settled return on build 48 with controlled guidance and a landscape inner display. It does not establish reliability over repeated hinge cycles, a portrait inner display, live junctions or every device's lock and cover-screen policy. The emulators use local test connections and synthetic readings.
