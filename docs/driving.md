# Driving dashboard

**Leave iFruit open on standby to see your speed and directions.** The dashboard uses the position of your player in the game. It works without Android notification or location access on current PengVIn and Vodka VISE builds.

[Android build 89](standby-89.md) shows a compact, heading-up map below the turn when a waypoint is active and there is room. Tap the map or **View route** for [interactive navigation](interactive-gps.md). Compact screens keep the turn and the button.

1. Pair the Android app or [use a browser](#browser-standby). **Driving dashboard on standby** is on by default. To hide it, clear that option in **Setup** and save.
2. Enter a vehicle in the game. Close the in-game phone and leave the companion on standby. The driving panel appears above the standby buttons. On Android a call prompt takes priority over driving.
3. On Android, tap **Navigation**, choose a destination and confirm **Set pin**. You can also use the in-game map. When the game provides turn guidance, the large number on the right counts down to the next maneuver. Read the action above that number and the remaining road distance below it. **Follow route** gives only the remaining road distance. Refer to the in-game map for junction detail.
4. Tap the speed or turn to switch between kilometres and miles. The app remembers this preference on each phone. The optional navigation notification uses the same units and omits speed.
5. Change or remove the pin on the game map. The dashboard updates after play resumes. Leaving the vehicle or disconnecting clears the panel.

**Pairing with the map open.** Starting with [Android build 66](standby-drive.md#pairing-with-the-game-map-open-in-build-66), **Waiting for the game…** can show fresh guidance while phone controls are unavailable. The panel clears when the reading expires. If it is missing, close the map and return to play. If the in-game phone opens, put it away and leave iFruit on **Tap to wake**. If closing a foldable locks Android, unlock it normally. On [Vodka](standby-drive.md#live-vodka-recovery-in-build-66), a pause can clear directions after about three seconds. Make sure you have left the pause menu completely before checking the route. See also the [PengVIn Fold7 check](drive-fold.md#live-navigation-on-pengvin-with-build-65).

**If directions disappear during a Wi-Fi stall**, leave iFruit open on standby. [Android build 67](standby-drive.md#delayed-directions-after-a-network-stall-in-build-67) checks the connection when a driving reading expires. Give the game a chance to send the next turn. If the panel stays blank, check that you are still in a vehicle, play has resumed and both devices are on the same network.

### Browser standby

Choose **Pair a browser** in [desktop setup](guide.md#scan-the-qr), then **Use the web companion** on your phone. Keep the tab visible and stow the in-game phone. The dashboard appears automatically when the game reports a vehicle. If you see **Waiting for phone controls**, the game can still send fresh directions while the in-game phone is unavailable.

- Tap the dashboard or focus it and press Enter to change units without waking the in-game phone. **Tap to wake** below it opens the phone.
- Open **Setup** and clear **Driving dashboard on standby** to hide the panel. The change takes effect immediately. Use **Save and connect** to return to standby. Your browser remembers this choice and the units for this relay address.
- On wider screens speed and directions sit on opposite sides of the centre. The arrow has a text equivalent. The dashboard button gives the speed, directions and unit action in its accessible name.

The page uses the existing game status connection. If a turn expires during a stall, leave the page open. Directions return with a fresh vehicle reading after the connection check. Hiding the tab stops browser video and clears the reading. Returning reconnects automatically and requests the current reading. The browser does not provide Android's background navigation notifications. For test results and limitations see [browser dashboard checks](web-driving.md).

![Browser standby showing 13 mph and a left turn in 0.27 miles in PengVIn](images/web-drive-pengvin.png)

### When iFruit is in the background

The foreground dashboard stops listening when you leave the app. For directions in notifications, turn on **Lock screen calls, texts and driving directions** in **Setup**, save and allow notifications. This also enables background calls and texts. Turning off the dashboard alone leaves that choice unchanged. If you decline notification access, reopen iFruit to see directions on standby.

In [Android build 64](drive-fold.md#rerouting-during-a-display-change-in-build-64), the service schedules the latest valid turn for the next notification update. During a reroute it normally waits up to one second between updates. Changing units refreshes the notification even if the game stops sending readings. The notification clears when guidance expires.

For older desktop builds, update the plugin and its bundled relay together. A host without the dashboard capability may only start sending directions if you are already in a vehicle when you close the game phone. Legacy URL credentials do not support the standby subscription.

## Reading the dashboard on either screen

On the cover screen, look beside the speed for the next action. A bent arrow means turn, a diagonal branch means keep left or right, and a hooked arrow means U-turn. A triangle points toward the pin when only a direct bearing is available. The text repeats the action. A screen reader announces the speed, guidance and unit switch as one control.

![Fold7 cover preview showing 29 mph, keep left in 459 ft, 0.76 mi remaining](images/drive-cover.png)

With at least 540 dp of available panel width, speed and guidance sit on opposite sides of a clear centre strip. The standby buttons also split into two pairs on a wide screen. In short windows, the panel shrinks vertically. If two rows would crowd the dashboard, **Share to game** shortens to **Share** and sits beside Messages, Gallery and Setup. The screen reader label stays **Share to game**. With large text on a narrow screen, the remaining distance can occupy two lines. The example below shows the inner layout in the emulator. Both examples use test readings.

![Wide emulator preview showing 45 mph, turn right in 0.31 mi, 1.07 mi remaining](images/drive-inner.png)

### When a call or timed message arrives

The call or message takes the place of the driving panel. In a small window the standby shortcuts and the wake hint may also disappear to leave room for the response buttons. For a long message, scroll its body to read the rest. After the prompt ends, the shortcuts return and the dashboard shows the latest valid reading. If the route has expired, the panel waits for fresh data.

## How to read the numbers

**Direct to pin** means the arrow points straight at the map pin relative to the player's heading. The number is the straight-line distance. A pin across a river may point away from a bridge. If the game draws a long dotted stretch at the end of a route, try moving the pin onto the connecting road. When the game has no matching road path, an older host supplies only a bearing, or the route changes during a read, use the game map to find the road. **At waypoint** requires less than 35 metres of direct distance and no remaining road leg of 35 metres or more. The dashboard doesn't steer the vehicle.

**km/h** or **mph** comes from the game's vehicle speed reading. **Est.** uses horizontal displacement between player positions divided by elapsed time on the host, sampled about every 450 ms. It can differ in slow motion or sharp turns. A change of player or vehicle, loss or recovery of the vehicle handle, missing positions, gaps outside 250–1200 ms and estimates above 120 m/s suppress this fallback. Two consecutive readings without a vehicle handle still allow an estimate. A dash means no valid reading. Zero means stationary or very slow.

## What travels to the phone

The standby dashboard keeps player and vehicle handles, world coordinates and route points local. Opening [GPS](interactive-gps.md) separately requests a simplified line and nearby places relative to the player. Android build 79 also requests the player’s absolute game position while GPS is open. It sends distances in metres, speeds in metres per second, heading-relative bearing and an optional maneuver from a fixed set of left, right, keep left, keep right or U-turn. When a second maneuver is available, **Then** shows the distance between the turns. Road distance follows the path from the closest point to its road endpoint. A final off-road stretch to a pin may be absent. Straight-line distance and heading remain available to earlier apps. The current host sends the remaining lifetime of each reading, capped at three seconds. If the game temporarily disables the in-game phone, fresh timed readings can still update the dashboard. Older readings without a lifetime require the phone to be available and expire after 3.5 seconds. The foreground dashboard updates on status changes and schedules a timeout for each reading. When using the older notification service path, it checks twice a second.

The [road observer](../pengvin/ifruit-companion/src/gps.rs) uses the GPS layout described by [garuspl's GPS HUD](https://github.com/garuspl/gta6-gps-hud) for retail 1.0.2.1. It checks both ends of each candidate path against the pin. It accepts a snap distance up to 15% of direct distance, bounded between 8 and 75 m. It requires the player within 32 m of the path and checks for changes while reading. A visible line on the map can still fail these checks. Unknown junctions suppress the next action. There is no independent route planner, street naming or ETA.

## Verification

The [physical Fold7 check](drive-fold.md) covers cover-to-inner transitions, a failed video wake and the compact layout. If a wake attempt cannot get a viewer while fresh driving data continues to arrive, leave the app open. The dashboard can resume after about four seconds. To try again, use **Tap to wake**.

[Switching vehicles](vehicle-switch.md) covers a pickup and a semi, interrupted guidance and the speed estimate on both runners. [Build 42 checks](standby-drive.md) cover driving with notifications denied, connection loss, exiting and re-entering a vehicle, and the two handset layouts.

Run `bash scripts/check.sh` from the project root. To exercise the packaged Android build, sync the signed APK and run the following in a disposable Android 16 emulator. Use a Python interpreter with Pillow installed. The examples use the system interpreter on the test host.

```sh
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/dashboard_emulator.py
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/dashboard_emulator.py --foreground
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/dashboard_emulator.py --fold
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/dashboard_emulator.py --large-text
IFRUIT_TEST_BUNDLED_APK=1 /usr/bin/python3 android/tests/dashboard_emulator.py --compact
```

To check a dashboard upgrade, set `IFRUIT_UPGRADE_FROM` to the absolute path of a previous signed APK that supports the foreground dashboard, such as build 46. Run the `--compact` or `--foreground` command. The test pairs the older app, selects miles, installs the newer APK over it and opens it without supplying credentials again.

The emulator uses a local relay with synthetic status. It exercises changes to the usable window, accessibility labels, waypoint replacement, arrival, leaving and re-entering a vehicle, a legacy host, and stale data. Its display sizes simulate narrow and wide windows. It cannot verify a physical hinge, game coordinates or the accuracy of a speed measurement.

### Large text and folding in build 31

At 200% text size, build 30 wrapped **Setup** onto several lines on a narrow display, dropped the word “remaining” from a long route and clipped the bottom controls in a short landscape window. Build 31 reserves room for each action. With a narrow panel, the route detail can wrap to a second line. The dashboard and the button row use separate gaps down the centre of a wide display. This layout uses available width and does not require a particular device model.

The signed APK came from the bundled relay. The [dashboard test](../android/tests/dashboard_emulator.py) checks touch targets of at least 48 × 48 dp, label pixels, separation between controls, notification state and route text. At 200% text size, the test displayed a right branch 435 m away with 38.4 km remaining. Every standby button was at least 54 dp tall in the following windows.

| Window | Display pixels | Density | Standby layout |
| --- | ---: | ---: | --- |
| [Cover](images/drive-31-large-cover.png) | 1080 × 2520 | 480 dpi | Share above three links |
| Narrow | 960 × 1450 | 480 dpi | Two lines for the route detail |
| [Inner](images/drive-31-large-inner.png) | 1968 × 2184 | 420 dpi | Two controls on each side |
| [Short landscape](images/drive-31-large-short.png) | 2160 × 840 | 480 dpi | All four controls in one row |
| Cover again | 1080 × 2520 | 420 dpi | Two rows, with the unit switch still working |

On the final cover window, Android reserved 84 pixels at the top and 204 at the bottom for simulated cutouts. The lowest button ended at pixel 2316, just above the bottom cutout. Both the notification service and the foreground app received the same incoming call. **Decline** and **Answer** replaced the driving panel, and the panel returned with the same turn after the call ended. The test also checked that the phone sent no call response on its own.

In the separate foldable emulator run, closed → open → closed → open kept the same process, a speed of 45 mph, a turn in 0.31 mi and 1.07 mi remaining. The test changed the emulator posture and resized the display separately, then checked for unintended game input. It also covered a route change, a keep-right instruction and a U-turn.

**Physical phones over Wi-Fi.** Separate build 31 preview apps connected to the test relay over the router. The Fold7 cover used 1080 × 2520 at 420 dpi and 90% text. REDMAGIC used 1116 × 2480 at 460 dpi and 100% text. Both displayed the same synthetic route and passed the touch target and label checks. The four actions were 126 pixels tall on Fold7 and 138 pixels on REDMAGIC, or 48 dp on each. Tapping **Setup** opened the settings on both.

Only Fold7 switched to miles. One turn showed 459 ft on Fold7 and 140 m on REDMAGIC. Expiry cleared the panel and navigation notification on both. After restarting both previews, Fold7 showed 45 mph and a turn in 0.31 mi. REDMAGIC showed 72 km/h and the same turn in 494 m. ADB supplied test input and inspection with no phone port mappings. The temporary apps were removed and the original package lists were unchanged.

The phone checks used synthetic telemetry. The Fold7 stayed closed. Physical hinge transitions, screen-reader speech and live navigation with this build remain unverified.

### Foldable layout checks · December 28, 2026

**Signed 1.0.0 preview, build 22.** The original standard and foldable commands passed on Android 16. The second uses a Pixel 9 Pro Fold virtual device. Each fold command changed Android’s reported posture but left the virtual framebuffer at its original size. The test therefore checks the posture and separately resizes the window to match the Fold7 cover (1080 × 2520) and inner display (1968 × 2184) at 420 dpi.

Across closed → open → closed → open, the app kept the same process and showed 45 mph, a right turn in 0.31 mi and 1.07 mi remaining after each change settled. The test checks for visible instruments, a clear centre strip on the wide display, accessible guidance, on-screen standby buttons and no touch, input or unlock requests during these transitions. It also checks a new route, a keep-right instruction and a U-turn at 480 dpi. These checks cannot detect a brief flash during resize or verify the physical handoff between displays.

**Handset previews.** The Fold7 stayed closed. Both phones used separate temporary preview packages built from the same Android sources as build 22. A desktop relay served synthetic vehicle updates over router Wi-Fi without ADB port mappings. We switched only the Fold7 to miles.

| Relay update | Fold7 cover | REDMAGIC 9 Pro |
| --- | --- | --- |
| Keep left in 140 m | 459 ft | 140 m |
| Expired reading | Panel and notification cleared | Panel and notification cleared |
| Direct bearing ahead left | 377 ft | 115 m |
| Restart both previews, then send a right turn | 45 mph, 0.31 mi to turn, 1.07 mi remaining | 72 km/h, 494 m to turn, 1.7 km remaining |

We removed the temporary packages and confirmed both original installations remained. These checks cover display and recovery with controlled inputs. The game runs below used earlier builds.

## Direct bearing baseline · December 28, 2026

The signed Android 0.10.0 build (version code 17) came from the embedded relay APK. On an Android 16 AVD, the original 72 km/h and 1.6 km ahead-right reading stayed on screen through a 1080 × 2520 to 1968 × 2184 resize. The test replaced it with 18 km/h and a pin 256 m left, left the vehicle, rejected a reading with zero remaining lifetime, and entered again with a pin 120 m behind. At 2184 × 1080 it reported arrival and handled a legacy vehicle packet with no speed or pin. Stopping updates cleared the dashboard and navigation notification. These were synthetic packets. The first fixture attempt timed out on startup. The passing test explicitly waits for the initial connection and then closes the game phone.

Separately, we launched the packaged PengVIn Linux plugin and relay in a private game profile with a copied save. An authenticated WebSocket observer on loopback checked the status feed. We changed destinations on the game map and compared each label to the corresponding distance field divided by 1,609.344 and rounded to two decimal places.

| Game map | Host distance | Converted distance | Relative bearing |
| ---: | ---: | ---: | ---: |
| 0.32 mi | 518.81 m | 0.32 mi | 116.40° |
| 0.34 mi | 539.97 m | 0.34 mi | 26.35° |
| 0.35 mi | 569.13 m | 0.35 mi | 77.66° |
| 0.42 mi | 674.33 m | 0.42 mi | 109.95° |

The truck initially reported zero. While accelerating we saw an estimate of 7.77 m/s in a game-ready packet. Exiting removed the vehicle object. On re-entry the pin remained and speed settled to zero. During a later encounter the player left the vehicle and the game reloaded. We set the final two pins after the reload. During map selection the host could report a vehicle while the game phone was unavailable. Android requires a game-ready packet to display the panel. A fresh observer after returning to play received the final 674.33 m reading with the game ready. The game exited with code zero.

The distance comparison checks the map labels. We did not calibrate speed against an independent instrument or validate the bearing through a full set of turns. These first checks used the direct-bearing implementation before road support. For the streaming study on both runners see [presentation and recovery](flight-video.md).

## Road guidance · December 28, 2026

**PengVIn and two physical phones.** We ran the truck scene in a separate profile with copied saves. A preview package on each phone used the same Java source as the signed build. The relay accepted both phones over the router WLAN with encrypted connections and no ADB forwards or reverses. Fold7 used its cover display and wireless ADB. REDMAGIC used USB ADB. One phone switched units without changing the other.

| Observation | Fold7 | REDMAGIC |
| --- | --- | --- |
| First matched road route | Right in 494 m, 1.7 km remaining | Right in 0.31 mi, 1.07 mi remaining |
| Changed map pin | Right in 493 m, 2.1 km remaining | Right in 0.31 mi, 1.31 mi remaining |
| Truck stopped after moving | Right in 462 m, 2.1 km remaining | Right in 0.29 mi, 1.29 mi remaining |
| Vehicle exit | Guidance cleared | Guidance cleared |
| Vehicle re-entry | Left in 343 m, 1.8 km remaining | Left in 0.21 mi, 1.14 mi remaining |
| Relay stopped | Guidance cleared | Guidance cleared |

The first route measured 1,718 m along the road to a pin 560 m away in a straight line. Other pins, including one on water and a 575 m pin with a visible game route, produced only direct guidance. The original trace did not record the endpoint gap. A follow-up test below reproduced this behavior. After the truck moved off the road, the host briefly switched between two routes. Sequential phone captures during that change showed different turns. The two settled readings matched after unit conversion. These observations check display and game-feed agreement, without independently validating turn correctness or speed calibration. The later change that suppresses guidance past unknown junctions was covered by the host test.

**Vodka and two physical phones.** We repeated the test in another private profile using Proton, VISE 0.9.8 and the plugin from the 0.10.0 Vodka package. We compared the installed plugin to the extracted binary and confirmed both phones connected directly over the router WLAN. ADB forwarding and reverse lists were empty. Both phones ran the same temporary previews as in the PengVIn test.

| Observation | Host next maneuver and remaining distance | Fold7 cover | REDMAGIC |
| --- | --- | --- | --- |
| First pin, after switching Fold7 to miles | Keep right in 283.29 m, 1,482.80 m remaining | 0.18 mi, 0.92 mi remaining | 283 m, 1.5 km remaining |
| Replacement pin | Keep right in 784.87 m, 1,291.98 m remaining | 0.49 mi, 0.80 mi remaining | 785 m, 1.3 km remaining |
| Accelerating at 11.22 m/s | Keep right in 775.97 m, 1,283.08 m remaining | 25 mph, 0.48 mi | 40 km/h, 776 m |
| Vehicle exit with pin still set | Vehicle data absent | Guidance cleared | Guidance cleared |

The host countdown continued to 767 m before increasing as the truck went off course. These are short driving samples. Full trips through successive junctions, physical Fold7 display changes and speed calibration remain open. We removed both preview installations after testing and checked that the original packages remained installed.

**Signed app and regression coverage.** A disposable Android 16 emulator ran the signed version code 18 APK served by the relay. With synthetic updates, it showed road guidance across a window resize, retained the unit choice, displayed remaining distance when no turn was available, and handled a replacement route, direct fallback, exit, re-entry, a legacy packet and expiry. The physical previews used a separate package name and debug manifest. The PengVIn game test preceded the final unknown-junction guard. The packaged Vodka test included that guard, but did not encounter an unknown junction.

### Why a visible route can show Direct

We repeated the PengVIn truck scene with a temporary host that logged distances and route checks locally. A loopback observer read the resulting guidance. The parked truck, player heading and save were fixed. The game drew a dotted segment from the road to the northward pin. The plugin excludes this segment from its road distance.

| Pin distance | Endpoint gap | Closest sampled vertex to player | Route vertices | Result after returning to play |
| ---: | ---: | ---: | ---: | --- |
| 562.5 m eastward | 26.7 m | 14.3 m | 160 | Right in 494 m |
| 584.2 m northward | 107.6 m | 6.7 m | 57 | Direct |
| 574.6 m northward | 99.3 m | 6.7 m | 57 | Direct |
| 523.8 m northward | 62.0 m | 6.7 m | 57 | Right in 7 m |

The original pin measured 575.01 m at a relative bearing of 77.66°. The closest reproduction measured 574.61 m at 77.66°. In the repeat, the endpoint gap exceeded the 75 m cap even though the path passed close to the truck. We kept the cap because the host cannot reliably distinguish a distant endpoint from an older destination. The regression test uses synthetic geometry with the measured endpoint gaps. It also checks the tighter radius on short routes.

With the last pin active, the host reported a right turn in 7.0, 6.2 and 3.1 m, then a left turn in 441.3 m. The truck went off the trail. The approach checks how the host advances the instruction, without validating completion of the turn. The game exited with code zero. This diagnostic run did not use either phone.

## Live driving checks · build 26

**December 28, 2026.** PengVIn continued reporting vehicle speed while it marked the in-game phone unavailable. In the build 25 preview, both handsets lost their dashboard and navigation notification during acceleration. The Android status parser used the availability of phone controls to decide whether to accept vehicle readings. Build 26 accepts a timed vehicle reading while its lifetime is positive, even with controls unavailable. Untimed legacy readings still require phone readiness. The change grants no input access.

### What the phones showed

We used isolated gameplay profiles, the build 25 packaged host plugins and Linux relay, and separate Android preview installations. Both phones connected through the router over Wi-Fi. The Fold7 used wireless ADB for observation, the REDMAGIC used USB, and there were no ADB port mappings. We switched the Fold7 cover to miles and kept the REDMAGIC in kilometres. The checks below use cropped screenshots from the foreground preview and host telemetry. An initial setup prompt after replacing the preview obscured the dashboard. We paired again and excluded the obscured readings.

| Sample | Fold7 cover | REDMAGIC |
| --- | --- | --- |
| PengVIn, 19.312 m/s, right in 109.172 m, 425.642 m left | [43 mph, 358 ft, 0.26 mi left](images/drive-26-pg-fold.png) | [70 km/h, 109 m, 426 m left](images/drive-26-pg-rm.png) |
| Vodka, 17.940 m/s, U-turn in 422.900 m, 542.119 m left | [40 mph, 0.26 mi, 0.34 mi left](images/drive-26-vod-fold.png) | [65 km/h, 423 m, 542 m left](images/drive-26-vod-rm.png) |

The PengVIn screenshot requests ran at 377,623–378,074 ms and 377,561–378,086 ms relative to the observer start. [Independent status polls](drive-26-readiness.csv) recorded phone controls unavailable in five consecutive samples from 377,199 to 378,208 ms. The Vodka captures ran at 132,076–132,587 ms and 132,067–132,569 ms with controls available. These are matching examples. Elsewhere the screens sometimes showed adjacent updates during acceleration. Neither capture timing nor the observer establishes display latency or continuous frame-by-frame agreement.

| Check | PengVIn | Vodka |
| --- | --- | --- |
| Pause just the test relay, check after four seconds, resume and check after three seconds | Both dashboards and notifications cleared, then recovered with a right turn in 90 m | Both cleared, then recovered with direct guidance to a pin 272 m away |
| Replace waypoint in the game | Both changed to a right turn in 185 m, 385 m remaining | Both changed to a right turn in 425 m, 1.6 km remaining |
| Leave vehicle | Both panels and notifications cleared | Fold7 still showed the previous instruction during the exit animation. Both cleared after the host stopped reporting a vehicle |

The Vodka pause menu also outlasted the vehicle reading. Guidance returned after resuming. Exit and recovery checks used the Android accessibility tree and active notification list. The notification check followed the UI read, so they can straddle an update. Both temporary installations were removed. The original packages remained installed.

### Speed cross-check

The game supplies instantaneous vehicle speed. The estimated speed uses horizontal displacement over an interval. To align them, compare the mean of the two endpoint speeds with the displacement estimate at the end of each interval. The [analysis script](../scripts/benchmark/drive_trace.py) keeps mean speeds of at least 3 m/s. Run it against the [PengVIn trace](drive-26-pg.csv.gz) and [Vodka trace](drive-26-vod.csv.gz).

| Runner | Moving intervals | Median absolute difference | 95th percentile | Maximum |
| --- | ---: | ---: | ---: | ---: |
| PengVIn | 22 | 0.134 m/s | 1.322 m/s | 8.967 m/s |
| Vodka | 61 | 0.121 m/s | 0.646 m/s | 0.839 m/s |

PengVIn’s worst interval ended at 378,699 ms during a collision. The reported speed dropped from 22.70 to 0.88 m/s in about 457 ms. The average of those endpoints was 11.79 m/s while displacement gave 2.82 m/s. We retained that interval. A sudden stop, slope or turn can make these quantities differ. These short runs check consistency between two game-derived readings. The [later switch checks](vehicle-switch.md) cover changing vehicles. Independent calibration, a sustained trip through successive junctions and folding a physical Fold7 during guidance remain open.

### Signed Android checks

The original standard and foldable emulator commands passed with the signed build 26 APK served by the relay on Android 16. They reproduced the PengVIn speed and right turn with phone controls disabled, rejected an untimed legacy reading in that state and accepted legacy data when readiness returned. Both tests also checked expiry. The foldable run exercised simulated posture changes. The physical phones ran the separate preview package. These runs did not exercise the new host archives in game after repackaging.
