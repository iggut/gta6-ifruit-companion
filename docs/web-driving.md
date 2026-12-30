# Browser dashboard checks · 1.0.0 preview

For setup, see [Browser standby](driving.md#browser-standby). The dashboard uses the same game readings as Android. Speed comes from the vehicle if available. **Est.** marks a fallback calculated by the host. **Direct to pin** points straight to the waypoint until usable road guidance arrives.

## Live interruptions on December 29, 2026

The previous browser client could show an expired turn again. We reproduced this in Chromium by holding a complete status message until after the 1.2-second reading expired, then delivering it through the packaged relay. The browser gave that queued message a new timestamp.

The updated page sends a ping when a driving reading expires. Both hosts answer in order. The page ignores directions until it receives the reply, accounting for any earlier idle ping still outstanding. This can also discard a recent update sent before the reply. The next vehicle reading restores guidance. If the reply is missing after two seconds, the page retires the socket and starts its usual reconnect and HTTP fallback. Traffic already waiting in the queue cannot extend that deadline. The game keeps running and the user stays paired.

### What the browser showed

We paired headless Chromium at 360 × 820 with a running game in each copied profile. On PengVIn we paused only the managed relay. Stock Vodka hosts the relay in the game process, so we held traffic in both directions on a separate local TCP connection for the test browser. Independent samples came from the PengVIn game socket and Vodka's loopback API.

| Activity during the interruption | Duration | PengVIn | Stock Vodka with VISE under Proton |
| --- | ---: | --- | --- |
| Leave the truck | 3.55 s | Blank until re-entry, then left in 61 m | Blank until re-entry, then left in 61 m |
| Drive forward from the original turn in 61 m | 8.50 s | Left in 23 m, 669 m remaining | Left in 23 m, 671 m remaining |
| Reverse | 3.55 s | 51 km/h, left in 36 m | 51 km/h, left in 33 m |
| Drive forward again | 3.55 s | 60 km/h, left in 27 m | 39 km/h, left in 48 m |
| Reverse toward a nearby pin | 3.55 s | Untested | Arrived, at waypoint, within 35 m |

In the last trial Vodka initially reported a pin 58.18 m behind the truck with no road route. Distance fell to 29.62 m during the pause. The first restored label showed **Arrived** at 50 km/h. The next host check measured 22.65 m to the pin. The truck stopped 17.63 m away. This checks the companion's proximity rule for a direct pin. It does not establish completion of a longer road route.

All nine trials cleared the earlier label between 2.57 and 2.91 seconds after the pause started. The first populated label after each gap matched the corresponding game sample, including speed and rounded distances. The two exit trials stayed blank while on foot. Neither runner required pairing again. We monitored changes to the dashboard's accessible name in the DOM. This cannot measure display latency, prove uninterrupted rendering or verify spoken announcements.

The [saved observations](web-drive-gaps.json) include each hold duration, the time to a blank label and game readings alongside browser labels before, during and after the hold. The exit rows include separate re-entry readings. Host requests and browser reads were sequential. The interval to blank depends on how much lifetime was left when the pause began. The test ran locally on the PC. It did not disconnect a Wi-Fi radio or exercise a physical phone browser.

### Packages used for the interruption checks

The Android APK remained at build 67. Two package runs produced matching hashes across all nine artifacts. We verified the running PengVIn plugin and helper, the loaded Vodka ASI and the APK served by each helper. Both games used private profiles with copied saves. All 108 original save hashes and the original runner and plugin hashes matched after shutdown.

| Package | SHA-256 |
| --- | --- |
| PengVIn Linux archive | `bd7194695bc8b2710e7d75174d208cc7687d59e27c865d370c3b26b99779fb2e` |
| Managed Linux relay | `6714a397186ee949fea8560a1a9d864e83cea3f9a07d23392c321d65da8a3d95` |
| Vodka VISE archive | `be9e339fc0915fcc0833ae4dfe5b3fc056f72fe3ef3f9e7ed58f154fe18e8fcd` |

## In-game checks on December 28, 2026

We used headless Chromium on the Linux PC with a fresh browser profile for each test. The browser redeemed each packaged game's own one-time browser link. It connected to the PC's LAN address. We sampled the game status and compared it with the browser's accessible button name and screenshots. The comparisons below are snapshots. During acceleration the status read and screenshot can capture different frames.

| Check | PengVIn 0.3.3 on Linux | Stock Vodka 0.9.0-rc.2 with VISE 0.9.8 under Proton |
| --- | --- | --- |
| Stopped without a waypoint | 0 km/h, Set a waypoint | 0 km/h, Set a waypoint |
| Parked with a game route, 360 × 820 | Left in 435.28 m, 1,295.57 m remaining. Displayed 435 m and 1.3 km. | Left in 435.38 m, 1,295.67 m remaining. Displayed 435 m and 1.3 km. |
| Switch units and resize to 860 × 770 | 0.27 mi and 0.81 mi, game phone stayed closed | 0.27 mi and 0.81 mi, game phone stayed closed |
| Driver exits | Vehicle reading and browser panel both cleared | Vehicle reading and browser panel both cleared |
| Driver re-enters | Direct to pin, 0.59 mi ahead | Direct to pin, 0.59 mi ahead |
| Accelerate | 5.98 m/s displayed as 13 mph. Left in 0.27 mi, 0.80 mi remaining. | 3.98 m/s displayed as 9 mph. Left in 0.27 mi, 0.80 mi remaining. |

![Narrow Chromium view of the left turn reported by Vodka](images/web-drive-vodka.png)

[Wide PengVIn view during acceleration](images/web-drive-pengvin.png)

The first PengVIn automation attempt waited for a continuous image stream to finish. Waiting for the page controls fixed the test. The first exit attempt landed in the pause menu. We returned to play and required game readiness before sending the exit key. Vodka's first map input left no active destination. We confirmed a highlighted route on the game map before repeating. The table shows the completed sequences.

The two isolated profiles used copies of the same truck save. We checked the running PengVIn relay against the package and confirmed that Vodka loaded the packaged ASI. Both profiles were restored and all 108 live save files matched their original hashes.

## Regression checks

- `node --test relay/test_web.cjs` exercises status updates with controlled time. It replays the nine interruption cases with simulated time and checks the full accessible labels. It also covers measured and estimated speed, route, direct bearing, arrival, invalid readings, socket loss, tab hiding, forgetting the pairing and the HTTP fallback. A failed WebSocket retry used to clear a fresh HTTP reading during development. Now only a socket that opened can clear it on disconnect.
- `python3 scripts/test-setup.py --expiry` uses the packaged Linux relay with a local game fixture. The fixture initially declines WebSockets and supplies samples from [PengVIn](drive-26-pg.csv.gz) and [Vodka](drive-26-vod.csv.gz) over HTTP. It checks 320 × 704, 412 × 915, 852 × 756 and 740 × 320 CSS pixels, the wide centre gap, keyboard operation, stored units, disabling and re-enabling the panel, vehicle exit and unintended wake requests. It then accepts WebSockets, delivers a queued turn before a ping reply and withholds another reply to check reconnection and arrival.
- A timed reading expires after the host's remaining lifetime, capped at 3.5 seconds. HTTP subtracts the request duration. WebSocket delivery subtracts observable browser event delay. That cannot measure all network queueing. Changing units never extends the deadline. Untimed older readings require a ready game.

## Package identities and limits

For the December 28 checks, the two local package runs in UTC and Pacific/Honolulu produced identical checksums for nine artifacts. The Android APK stayed at build 51. The tested SHA-256 values were

| Package | SHA-256 |
| --- | --- |
| PengVIn Linux archive | `7e1f1805565178768da4eb1b42679c6656f96349ba4124ebc6f5b5fb17e47378` |
| Managed Linux relay | `d580c55a6c52f62dce98e22424c3f7d7768e6df12616515825ed740315b34cca` |
| Vodka VISE archive | `2172296992ea2bc3573256d164e744c72739b258c751bc148af5bd9ddff50450` |

The checksums and coverage above describe the original dashboard test. See [browser video recovery](browser-video.md) for subsequent builds and Firefox and WebKit checks. We checked one completed live sequence per runner. The browser sizes simulate narrow and wide displays. Physical handsets, hinge transitions, mobile browser sleep, screen-reader announcements, Safari, Firefox, Bogdy and a Windows desktop were outside the original route test. The [Android app checks](drive-fold.md) cover a different client.
