# Switching vehicles with the driving dashboard

**December 28, 2026 · Local 1.0.0 preview with Android build 45.** Both phones cleared the dashboard when the driver left the pickup. Both restored navigation in an MTL Packer with the same destination. The driver could then change the destination without pairing again.

## What to expect

1. [Connect on standby and enable the dashboard](driving.md). Set a destination on the game map. The driving panel can stay active while the game phone is stowed.
2. Leave the vehicle. The panel clears once the host sees that the player is on foot. The game may still report a vehicle during the exit animation.
3. Enter another vehicle. Native speed can appear immediately. If only estimated speed is available, the dash can last until the next usable position sample, usually about half a second. Keep the game running while checking this. A paused game can stop sending readings.
4. If the turn disappears, check the pin and the highlighted route in the game. A direct arrow points toward the pin, even when the road goes another way.

## One pickup-to-semi change per runner

We ran the packaged plugins and Linux relay in isolated profiles with copies of the same save. We paired separate Android preview installations on the Fold7 cover and REDMAGIC in portrait. Both used the router WLAN simultaneously, with no ADB forwarding or reverse mappings. ADB used Wi-Fi on the Fold7 and USB on the REDMAGIC. Notifications stayed disabled. We kept the existing Android build because the fix changes both host plugins only.

| Observation on both phones | PengVIn | Stock Vodka |
| --- | --- | --- |
| Initial pickup | 0 km/h, set a waypoint | 0 km/h, set a waypoint |
| First confirmed destination after resuming play | Turn left in 435 m, 1.6 km remaining | Keep right in 785 m, 1.3 km remaining |
| On foot | No panel | No panel on both exits |
| Packer entry | Keep right in 781 m, 2.3 km remaining | Keep right in 788 m, 1.3 km remaining |
| Packer moving | 25 km/h, keep right in 773 m | 24 km/h, keep right in 781 m |
| Before replacing the pin | Keep right in 386 m, 1.9 km remaining | U-turn in 137 m, 1.4 km remaining |
| After replacement and resume | U-turn in 425 m, 2.0 km remaining | Turn left in 137 m, 509 m remaining |

The destinations and traffic differed between runs. PengVIn’s first map input left the pin unset. Both screens still said to set a waypoint. On Vodka, the first entry returned the player to the Caracara. We checked the in-game vehicle name and counted the subsequent Packer entry as the switch. The Vodka pause menu outlasted its reading and both panels cleared. PengVIn continued providing timed readings on the map.

## How closely the displays agreed

We recorded [44 accessibility observations and 16 cropped displays](drive-switch-screens.csv) alongside the [PengVIn trace](drive-switch-pg.csv.gz) and [Vodka trace](drive-switch-vod.csv.gz). Each trace has its own monotonic clock. Polls waited 180 ms between requests and used each request’s midpoint. Every observation matched at least one poll inside its own capture window. We transcribed the speed, maneuver and distances from the crops into the same wording as the accessibility labels. Empty labels represent absent panels.

In two of eight moving pairs the handsets showed adjacent updates. These examples illustrate why the capture windows matter.

| Runner | Fold7 cover | REDMAGIC | Matching host polls in ms |
| --- | --- | --- | --- |
| PengVIn | [46 km/h, keep right in 498 m](images/drive-switch-pg-fold7.png) | [46 km/h, keep right in 504 m](images/drive-switch-pg-redmagic.png) | 166883 and 166701 |
| Vodka | [29 km/h, U-turn in 35 m](images/drive-switch-vod-fold7.png) | [26 km/h, U-turn in 32 m](images/drive-switch-vod-redmagic.png) | 201350 and 201166 |

The [JVM replay](../android/tests/DriveTraceTest.java) checks the current Android formatter against the observations. It does not measure display latency, test the accessibility service itself or establish continuous agreement with the game.

## Speed and vehicle identity

The old estimator could join two positions from the same player in different vehicles. The [observer regression](../pengvin/ifruit-companion/src/handset_observer.rs) reproduced a false 24 m/s from a 12 m jump over 500 ms with the second vehicle’s native speed unavailable. The host now compares both words of the vehicle handle it already reads. A change, loss or return of the handle resets the estimate. Two consecutive samples without a handle still allow displacement estimates for compatibility. In that case an unobserved swap cannot be detected. Vehicle handles and world positions stay on the host.

The actual switches included time on foot. The first Packer polls at 128167 ms and 181819 ms both supplied native speed and omitted the displacement estimate. All 1,811 vehicle polls supplied speed, including repeated polls of the same sample. Only the automated test exercised a switch between polls with native speed missing.

We compared the mean native speed at the two ends of each moving interval with the horizontal displacement estimate. The [analysis](../scripts/benchmark/drive_trace.py) rejects missing or stale data and keeps mean speeds of at least 3 m/s. These are absolute differences between two game-derived quantities.

| Runner | Trace duration | Moving intervals | Median | p95 | Maximum |
| --- | ---: | ---: | ---: | ---: | ---: |
| PengVIn | 207.6 s | 89 | 0.035 m/s | 0.429 m/s | 3.893 m/s |
| Vodka | 302.9 s | 93 | 0.046 m/s | 0.326 m/s | 1.053 m/s |

We retained collisions and abrupt stops. During the largest PengVIn difference, speed dropped from 11.52 to 4.09 m/s as the truck went off the road. On Vodka, one instantaneous reading near a collision was 1.83 m/s while the preceding interval’s displacement estimate was 6.84 m/s. The table uses the interval comparison, so it should not be read as an upper bound on instantaneous differences.

Run these checks from the repository root.

```sh
bash scripts/check.sh
python3 scripts/benchmark/drive_trace.py docs/drive-switch-pg.csv.gz
python3 scripts/benchmark/drive_trace.py docs/drive-switch-vod.csv.gz
```

We also ran the signed build 45 APK in a disposable Android 16 foldable emulator using the [foreground and fold commands](driving.md#verification). Both passed. The simulated cover and inner screens retained the chosen units and route across three posture changes. The foreground test cleared stale guidance and restored standby after backgrounding with notifications denied. These checks used synthetic readings. For a negative control we changed the 498 m observation to 497 m in a disposable fixture. The JVM replay rejected it.

After both runs we removed the temporary apps, compared the existing package paths and versions, restored the isolated binaries and saves, and verified hashes for 108 original save files. A [later physical fold](drive-fold.md) used controlled guidance. [Build 65](drive-fold.md#live-navigation-on-pengvin-with-build-65) added a physical fold during PengVIn navigation. Independent speed calibration and a sustained trip through successive junctions still need testing.
