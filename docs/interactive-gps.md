# Interactive game GPS

Use the animated **GPS / Navigation** pill on standby or at the top of the live iFruit phone to open the integrated map, put a waypoint on the game map, review the route, search nearby places or (when opted in) teleport to a point. This works through the desktop plugin for PengVIn and stock Vodka with VISE. Use the 1.1.0 app (build 87+) or the matching browser client with an authenticated pairing. GPS uses the player's position in the game. It needs no Android location permission, third-party map service or extra game script.

## Open the map on Android

On [build 89](standby-89.md), tap **Navigation** under the standby clock. The pill expands into an interactive map without opening the phone in the game. The **GPS** shortcut in the dock opens the same map. During normal portrait phone use, tap the small GPS pill above the live picture. The app hides it during calls, text entry, camera use and screen sharing.

Use the **×** button, Android Back or a rightward swipe from the left edge to return. A drag further inside the map pans it. The map expands from the control you touched over 390 ms and contracts over 305 ms at normal animation speed. A partial edge swipe springs back. The sheet consumes touches during the transition.

## Full map on PengVIn

With Android build 92 or later and its matching PengVIn host, tap **Navigation → Map layers → Full map** or zoom all the way out. North stays up while the player moves. Pinch to inspect streets, tap a destination and confirm the waypoint. **Recenter** returns to the player. **Follow route** resumes guidance. At regional scale, spaced dots keep the road network visible. Zoom in for individual icons and labels.

The first time on a PC, open the game's map with **M**, zoom out fully, and pan from the northern mainland through the city to the southern islands. Pause briefly over each region while it loads. Return to play and open the companion map. This works with the character standing still and the companion disconnected. The host remembers the map across restarts and app upgrades. Deleting the host's `gps-cache` resets it.

The overview uses the running game's own map. Distant terrain loads when the pause map opens. Streets load as the zoomed-out view passes over them. Buildings and finer local details fill in when streamed at closer zoom. The collector never moves the character, opens the game menu or changes exploration progress. It cannot make the game supply a route where none is available.

### If the game stays dark after leaving the map

On Linux, PengVIn may reduce how much scenery the game can load when the PC runs low on memory. The frame counter can keep moving while the view stays dark. Close an unused memory-heavy app or stop a test emulator and leave the game running while the scene reloads. Keep the GPS cache.

Build 93 keeps the cached map available and pauses new map collection when available PC memory runs low. Collection resumes after two seconds of sustained headroom.

If memory reaches the critical range, the first **Esc**, **M**, controller **B** or **Menu** press in the pause menu displays a warning and leaves the menu visible. Close unused apps, then exit normally. A second press within six seconds overrides the warning and can leave the game waiting for memory. This also applies on other pause-menu tabs. The companion never forces a fade or changes PengVIn’s memory limits.

## In-game vector map tiles and BC7 blip icons

With build 87 and the matching PengVIn or Vodka VISE plugin, the host reads 2D vector map geometry (`gps_shapes.rs`), the path-network road graph (`gps_world.rs`), and 64×64 BC7 blip sprites (`gps_icons.rs`) strictly from the running GTA VI `1.0.2.1` process memory and caches them locally under `<config_dir>/gps-cache/` (`shapes.bin`, `roads.bin`, `icons.bin`). **Zero copyrighted game artwork is bundled in this repository.**

- Authenticated header-only endpoints `GET /api/gps/tile` (256×256 supersampled PNG tiles, transparent gaps for missing geometry) and `GET /api/gps/icon` serve cached assets to paired viewers.
- On **PengVIn**, icons are read directly from the texture pack's mapped pages (`SW_4KB_S` micro-tile layout).
- On **Stock Vodka under Proton**, where D3D12 discards CPU staging pages after upload, `vodka_readback_bc7` safely reads missing 64×64 BC7 sprites back through Vodka's replaced `tex_bc_readback_sync_level0_q` (`base + 0x56E_1990`) in bounded batches of 6 per scan tick, resolving the redirected static TLS slot from `base + 0x97_95e8` and guarding a null TLS `gctx` with an RAII scratch buffer restored to `0` immediately on return.
- Invalid or all-zero BC7 tiles are rejected before PNG encoding and stripped automatically on cache open so poisoned caches self-heal instead of serving transparent icons that hide fallback dots.
- Pinch to zoom, drag to pan and tap **Recenter** to snap back to the live player chevron.

## Opt-in long-press teleport

Teleporting is **OFF by default**. Enable **Allow GPS long-press teleport** in Android **Setup** (`SharedPreferences("ifruit")` key `"gps_teleport"`). With the toggle enabled, holding a map point or **Nearby** row for `~450 ms` opens a confirmation popup (**Set waypoint | Cancel | Teleport**). Choosing **Teleport** invokes the safe GTA VI `1.0.2.1` streaming teleport state machine (vehicle or on-foot, water surface lift, collision checks and mandatory `STREAMING::LOAD_SCENE_STOP` / `CLEAR_FOCUS` / unfreeze cleanup — never `NEW_LOAD_SCENE_STOP`). Indoor shop blips probe the highest solid surface from above, which can place you on the building's roof.

## Plan a trip

1. Leave the game in play with the desktop window focused. Stow the in-game phone and tap **Navigation** on Android.
2. Drag or pinch to explore. Use **+** and **−** for stepped zoom. Tap a point, a place marker or **Search nearby**. The search covers the current list of places from the game.
3. Check the highlighted point and distance, then choose **Set pin** to replace the current waypoint. **Cancel** leaves it alone. If the position expires, select the point again on the fresh map.
4. When the game returns a pin, the map moves the player below centre and turns with the vehicle. Use **Route overview** to fit the route north up. Tap **Follow route** to resume. After panning, use **Recenter**.
5. Close the map to keep the pin. While driving with the dashboard enabled, tap **View route** or the compact map to reopen it. To remove the waypoint, choose **Clear pin** and confirm.

## Game coordinates on Android

With build 79 and a matching desktop plugin, the browsing and overview maps show your position in game metres. While following a route, vehicle speed takes that spot when available. X increases east and Y increases north. The grid stays fixed to the game world as you move. The arrow and distance rings follow the player. Coordinates disappear when the map expires. Older hosts still support the player-centered diagram without the X/Y readout.

These coordinates identify a point in the game. They do not tell Companion which part of the world an unmarked screenshot depicts or how far you zoomed out. The optional screenshot below still needs a scale. No image is needed for the world grid.

## Automatic nearby roads on Android

With build 80 and the matching PengVIn or Vodka VISE plugin, open **GPS** while playing. Nearby roads appear as blue-grey bands around the cyan arrow. No pause menu, image download or alignment is needed for this layer. The bright route and dotted direct line still show the trip to the pin.

Companion checks the estimated ground height and whether a point lies on a road at 4 m intervals. Android requests 128 m squares around your position, up to five squares across and five high. Build 82 requests the current square first when choosing new work. During movement it favours squares ahead by projecting the last change in position four polls forward, capped at 64 m. A change below 2 m or above 64 m disables prediction for that sample. The host processes one square at a time. Each game tick checks at most 64 points and stops starting new checks after 200 microseconds. A single call can run past that budget. Road checks run only when requested, and the game never receives a file path or a custom sampling distance from the phone.

A finished square contains 1,024 yes/no values. Android draws it at the game's world coordinates and retains up to 96 squares in memory. Closing GPS keeps completed squares on the same standby connection. On Android build 89 the compact map can keep fetching nearby roads while the dashboard shows a route. Leaving standby or receiving a different game session clears them. No map is drawn until a fresh position arrives. No road images or game files are transferred. The first squares take time to fill in. Blank space can mean an area has not been checked yet. Narrow lanes, bridges, tunnels and roads outside the loaded area can have gaps. This sketch does not show buildings, water or terrain.

An aligned screenshot takes priority over this layer. Choose **Map → Forget map** to return to the automatic sketch.

## Download the game map on Android

The desktop can share **one still image** of your own pause map. The phone draws the roads locally while the game sends position, heading, route and marker updates. You can use the plain diagram without setting this up.

1. Park and open the game's pause map. Select **2D** with north up, recenter on the player and zoom out far enough to include the drive. If the control offers **3D View**, you are already in 2D. Keep the player stationary.
2. In desktop setup open **GPS map**. Choose **Capture game window** and select only the game. Capture stops after one frame. Alternatively choose a PNG, JPEG or WebP screenshot you just took. Use the sliders to center the player inside the white ring and exclude menus or personal details.
3. Check the preview. **Use this crop** makes the square available to securely paired Android phones. **Discard** sends nothing. Close the pause menu and return to gameplay without moving the character.
4. Stow the game phone. On Android tap **GPS → Map → Download**. Line up several purple dots with corresponding icons by adjusting the width. Check roads against the route as well. Some game icons represent a nearby entrance. Tap **Use map**. The cyan arrow is your live position. The grey dot marks where the image was captured. At close zoom you may see part of the original player icon behind it. Follow the cyan arrow.
5. Drive. **+** and **−** change the view. For a scale correction use **Map → Adjust width**. If you captured the wrong center or moved before finishing, park and capture a fresh image. Outside the square the route and live markers continue on the grid.

The desktop keeps one square JPEG in relay memory, at most 2048 pixels per side and 2 MiB. **Clear PC map** stops new downloads. Each phone keeps its own copy in memory. Use **Map → Forget map** to remove it. You can reopen GPS without downloading again in the same app and game session. A different pairing or game session invalidates the old alignment. A screenshot you selected remains in its original location. No game image is bundled with Companion.

## Read the route

On Android the blue arrow marks the player. The compass needle points north. A solid violet line shows the path the game provided. A mint dashed line marks a direct gap to the pink waypoint. When no road path is available, only the dashed bearing appears. The nearby road sketch can have gaps.

Coloured dots or game icons mark places. Up to six place names appear at a time. Names stay upright during turns and yield to route segments, markers and controls. Use **Search nearby** for a crowded group.

When the game identifies two upcoming maneuvers, **Then** shows the distance from the first turn to the second. A later known turn cannot stand in for an unknown junction. The ordinary standby panel still works with a single maneuver or only a direction to the pin.

## Use spoken guidance on Android

See [driving tests on PengVIn and Vodka](voice-driving.md) for example warning distances and playback checks.

1. Set your distance units on the standby dashboard. Open **GPS** and tap the speaker button. You should hear “Spoken guidance enabled.” Check media volume and the phone’s selected audio output if the confirmation is silent.
2. Set a waypoint and drive toward a turn. Leave the panel open. Guidance starts when the vehicle moves at about 3 km/h or faster. You hear a preview, then a shorter instruction near the junction. Faster driving gives more warning. When the nearest turn is already close, you get the short instruction directly.
3. Untap the speaker button or close **GPS** to stop. A lost route or expired position stops current directions. Leaving standby or an incoming in-game call closes the panel and turns guidance off.

English cues are bundled with the app. No speech engine installation, network voice or location permission is needed. If Android has a local English voice, the app uses it for turn directions and can include approximate distances and a closely following turn. When less than 5.5 seconds remain before the urgent cue, the preview omits the following turn. Below four seconds it also omits the distance. Below two seconds it waits for the urgent cue. These are estimates based on current speed. If the engine cannot start, the app uses its shorter built-in instructions. Both paths request temporary navigation audio focus. They respect other calls and audio focus changes.

## Freshness and scope

The PC samples the live GPS fix on demand. Build 92 on PengVIn also caches terrain and road geometry in a background worker while the game is running. Paired world-map requests include the overview bounds, setup status and a tile revision independent of icon changes. It sends heading, relative distances and offsets in metres to the viewer requesting the map. Only a GPS map request with `"world":true` receives the player’s absolute game position as `world: [x, y]`. Build 89 requests these fixes every half second while the GPS sheet is open or the foreground standby dashboard can show an active route preview. The preview has no waypoint controls or voice playback. Closing the map with no route, hiding the dashboard, losing the driving status or leaving the app stops preview requests. Player handles stay on the desktop. The position comes from the same game sample as the map revision. Route points, places and waypoint commands still use relative offsets. A temporary game-session ID and movement relative to the first GPS fix keep a downloaded image aligned. The regular GPS feed contains no images. When the plugin advertises `road_step` of 4, Android can add `roads: [column, row]` to a world fix request. Integer indices run east and north from zero, using floor division for negative positions. A completed response adds a third item containing 256 hexadecimal digits. Each digit encodes four consecutive road answers, low bit first. Each 32-point row runs west to east, starting at the southwest corner. Samples are centered in their 4 m cells. The diagram can show up to 80 supported nearby icons. Category names come from a small built-in list. Map icons refresh about every five seconds while GPS is open. Search covers those results only.

A tap refers to the position shown when you selected it. A separate confirmation requests one change over the same connection. The host checks the player, earlier waypoint, current controls and time again on the game tick. It drops stale actions on a disconnect, competing viewer, call or focus loss. The diagram expires after at most 1.6 seconds without an updated sample. Leave menus and return focus to the game if GPS keeps waiting.

## Verification

### Automatic roads in build 80

In isolated copies of the same parked save we used the title's road and height queries to check a 512 m square through VISE on both runners. All 16,384 answers matched, including 1,297 points classified as road. The packaged plugins then sampled the 25 world-aligned squares around the truck. Each runner returned the same 1,543 road points out of 25,600. The sample grids differ in size and starting point. Agreement between runners does not measure how closely a road matches the in-game artwork.

A separate test client polled every 240 ms while waiting for a square. It received all 25 in 12.1 seconds on PengVIn and 13.6 seconds on stock Vodka. The Fold7 preview polls at 500 ms intervals. On Vodka the phone showed nearby roads about three seconds after opening GPS, with most of the starting area visible about 22 seconds after opening. These timings depend on frame rate and connection quality.

We then drove the [Food route](voice-driving.md) on both runners using game AI, independent save copies and the Fold7 preview on Wi-Fi. We zoomed in once to a 600 m view. Neither run used a screenshot, a pause map or manual alignment. Road blocks filled in while moving. The Fold7 showed the reroute and arrival in both runs. The sketch had gaps near the starting driveway. Voice was off for these road checks.

| Build 80 drive | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Initial road distance | 662 m | 662 m |
| Peak sampled speed | 45.1 km/h | 44.3 km/h |
| Stopped distance from waypoint | 13 m | 13 m |
| Median interval between PC observations | 0.463 s | 0.465 s |
| Longest interval | 1.613 s | 0.590 s |

The separate recorder had one gap longer than the 1.6 s map lifetime on PengVIn. It restarted on Vodka with 0.348 s between the two sets of observations. These intervals measure the PC observer. They do not measure handset latency or the effect on game frame rate.

The [Android 36 test](../android/tests/gps_map_emulator.py) placed a synthetic road southwest of a negative-X fix. It checked the pixels on screen, confirmed the completed block was requested once, then exercised the optional image download.

### Build 82 on the Fold7 with voice and automatic roads

On 31 December 2026 we tested commit `415b867` using a separate Fold7 preview installation. Each runner used a private copy of the same save. With the 600 m view and Voice enabled, we selected **Nearby → Food** and confirmed **Set pin** on the phone. A test-only VISE script assigned the game AI the driving task five seconds after waypoint selection. The phone used world coordinates and road samples throughout. No screenshot was imported.

| Observation | PengVIn | Stock Vodka with VISE |
| --- | ---: | ---: |
| Initial road distance | 662 m | 662 m |
| Peak vehicle speed | 48.2 km/h | 44.5 km/h |
| First immediate left | 15 m | 16 m |
| Rerouted U-turn | 36 m | 35 m |
| First right warning / immediate instruction | 147 m / 34 m | 148 m / 34 m |
| Following right warning | 147 m | 147 m |
| Arrival cue | 34 m | 34 m |
| Stopped distance from pin | 13 m | 13 m |
| Observed system TTS starts / completions | 6 / 6 | 8 / 8 |
| Largest interval between pinned PC samples | 1.774 s | 0.621 s |

The phone displayed the same starting coordinates on both runners (X −6399, Y 2930). Road pixels were visible on the Fold7 at the start, during movement and after the vehicle stopped. Both drives rerouted. The right-turn warnings referred to successive junctions with about 198 m and 38 m left beyond them. Both drives lost the last turn before the immediate instruction threshold and switched to direct distance. Each logged one arrival. The two runs establish that road loading and voice can operate together. They do not measure a speed improvement over build 81.

We compared Android speech callbacks to a separate PC observer. PengVIn logging began during the drive, before the immediate left. Vodka logging included the initial preview and a bundled voice confirmation excluded from the system TTS count. No microphone measured physical output. The PC sampling gap on PengVIn exceeded the map lifetime, so the observer cannot establish continuous handset updates.

**Stale second instruction on build 82.** On Vodka the system started a two-left preview 5.7 seconds after the waypoint appeared. The game changed the second left 18 m away to a right 384 m away at 7.4 seconds. Android reported completion at 9.5 seconds. The first left was still correct, which allowed the outdated second clause to continue.

Build 83 checks the second direction and whether it still falls within the 100 m preview range while a two-turn system utterance is active. It stops the whole utterance when that second instruction becomes invalid. The [Android 36 speech test](../android/tests/gps_voice_emulator.py) changed just the second turn during playback and verified cancellation without repeating the first preview. The same run exercised lost GPS fixes and bundled fallback on speech-engine failure.

### Road request order in build 82

The Android 36 fixture moved 32 m east and verified that the phone requested the eastern square before the closer northern square. JVM tests cover reversals, turns, jitter, large jumps and clearing the motion sample.

An offline simulation replayed the build 80 drives using moving observations above 1 m/s and 64 possible grid origins spaced 16 m apart because the recorder stored relative positions. We assumed one completed square per three observations and checked whether the square needed eight observations later was ready. With a continuous cache, both orderings tied on both drives. In a cold-start stress test clearing the cache every 12 observations, hits increased from 14,331 to 14,567 of 16,192 on PengVIn and from 13,282 to 13,548 of 15,040 on Vodka. These are modelled cache hits. Actual handset latency remains unmeasured.

### Coordinates in build 79

For build 79 we launched the packaged PengVIn plugin and stock Vodka VISE plugin separately with independent copies of the same parked save. Over the paired Android relay we alternated six requests with `world` enabled and six without it on each runner. All twelve ordinary responses omitted the position. At rest the two runners agreed within 0.001 game metres, reported an 18° heading and returned identical lists of 80 places. This compares the two plugins at one location. It does not establish the bounds of a map image.

The signed APK test used a synthetic fix to check the X/Y readout before and after an 80 m eastward move. Expiring the fix hid the readout. The separate voice test used responses without `world`.

Run the following checks from the repository root.

```sh
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml gps
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml map_request_is_read_only
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml navigation_is_relative
bash android/tests/run.sh
node --test relay/test_web.cjs
```

For a system speech check, install eSpeak NG on the test PC and run `IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/gps_voice_emulator.py` with the same emulator prerequisites. The test installs a temporary English speech service on its disposable Android 36 emulator. It exercises two-turn playback, loss and recovery of GPS during speech, and the bundled fallback after a speech error. No speech service or generated test audio is included in Companion.

To check the one-time download with a signed build, run `IFRUIT_TEST_BUNDLED_APK=1 python3 android/tests/gps_map_emulator.py` with the [Android emulator prerequisites](../android/README.md#tests). A temporary Go build counts map requests. A fresh Android 36 emulator downloads a synthetic test card, then the test clears the PC copy and measures the card’s movement. It also checks a stale position, recovery, reopening GPS and forgetting the map. [Results from both drives and this test](voice-driving.md) cover different parts of the feature.

For a live check, use a disposable game profile. Test a cancelled selection, a new waypoint, a replacement and a clear. Compare the actual pin with the game, then drive through two junctions. Change the waypoint in game during confirmation and verify the original selection cannot overwrite it. Check focus loss, calls, reconnection and leaving GPS. Repeat on both runners and distinguish scripted fixtures from live gameplay results.

To diagnose Android playback, opt in to the GPS debug log on a connected test phone.

```sh
adb shell setprop log.tag.iFruitGPS DEBUG
adb logcat -s iFruitGPS:D
```

Look for `start` and `done` with `path=bundled` or `path=system`. The log includes the local cue, relative distance to the maneuver, vehicle speed and remaining route distance. A value of −1 means unavailable. It omits coordinates, waypoint names and device identifiers. The events report playback callbacks. Check the actual output separately to confirm audibility. Stop logcat and run `adb shell setprop log.tag.iFruitGPS INFO` to disable tracing.

The SDK build packages twelve checked-in Ogg Opus clips from `android/res/raw/gps_*.ogg`. The optional generator `python android/gps_sounds.py` uses local eSpeak NG and FFmpeg to synthesize the English phrases defined in `GpsPlan.Cue`.

## What opening the pause map changes

The installer runs before the game has a live map. The examples below separate opening that view, positioning a map and drawing a route.

| Example | What it demonstrates | Limit for Companion |
| --- | --- | --- |
| [Phone Maps 0.3.2](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d#first-use) | Its author reports that opening the map loads land and water across the world. It [renders map tiles at several scales](https://github.com/mavis140/phone-maps/blob/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d/src/mosaic.rs). | [Building and road detail depends on where the player has been](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d#known-limits). Our [PengVIn touch adapter](phone-mods.md#phone-maps-on-pengvin) controls that app inside the game. It supplies no Android background. |
| [HoldStartForMap](https://github.com/excinus/HoldStartForMap#how-it-works) | A menu action opens the map in the running game. | The action does not return map pixels, scale or bounds. Its [runner list](https://github.com/excinus/HoldStartForMap#runners) excludes native Linux VISE. |
| [GPS HUD](https://github.com/garuspl/gta6-gps-hud) | The active route can drive independent guidance graphics. | A route describes the current trip, with no complete road network. |
| [FiveM Map NUI](https://github.com/fivedock-dev/fivem-map-nui) | A fixed transformation places game coordinates on a known tile set and converts taps back to game positions. | The reference coordinates are for GTA V. Its scale and offsets cannot calibrate a VI map. |

For a north-up map with known bounds, the horizontal fraction is `(x - west) / (east - west)` and the vertical fraction is `(north - y) / (north - south)`. That places the player independently of where the trip starts. Build 79 supplies X and Y. The screenshot workflow has no embedded bounds, and the installer does not generate a world background.

## References

The waypoint interface, vector map geometry, road graph, tile rendering and BC7 icon pool layout follow [mavis140's Phone Maps](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d), GPL-3.0-or-later. `SW_4KB_S` micro-tile block ordering follows AMD addrlib (Copyright (C) 2007–2026 Advanced Micro Devices, Inc., MIT). [GPS HUD by garuspl](https://github.com/garuspl/gta6-gps-hud) documents the matching road route layout. [Grand Theft Companion](https://github.com/BrianJr03/GrandTheftCompanion#blips-view) inspired the nearest-first list.
