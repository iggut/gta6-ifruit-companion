# Interactive game GPS

Use **GPS** on standby to put a waypoint on the game map, review the route or find a nearby destination. This works through the desktop plugin for PengVIn and stock Vodka with VISE. Use the 1.1.0 app or the matching browser client with an authenticated pairing. GPS uses the player's position in the game. It needs no Android location permission, third-party map service or extra game script.

## Plan a trip

1. Return to gameplay, put the in-game phone away and leave the game window focused. If the companion is showing live video, use **Stow**. Leave other viewers on standby too.
2. Tap **GPS**. The centre follows your character, the arrow shows your heading and north stays at the top. **+** zooms in and **−** zooms out. A route can appear on foot as well as in a vehicle.
3. Choose a point on the diagram or a listed place. Android **Nearby** searches by category and lists the closest matches first. Its arrows use the same north-up orientation as the diagram. The browser shows its search box alongside or below the diagram. Try **Food**, **Clothing**, **Bank** or **Garage**. Results depend on the icons the game supplies. Generic categories can include several businesses or activities.
4. Choose **Set pin** to confirm. This replaces any player waypoint in the game. **Cancel** leaves the game alone. A successful change shows a new pin on a fresh reading from the game. If a selection expires or the game changes the waypoint, check the game map and choose the destination again.
5. Use **Clear pin** and confirm to remove the player waypoint. **Done** closes the diagram and leaves the waypoint in place. The [standby driving panel](driving.md) continues to show directions while you drive.

## Game coordinates on Android

With build 79 and a matching desktop plugin, opening GPS shows your position in game metres. X increases east and Y increases north. The grid stays fixed to the game world as you move. The arrow and distance rings follow the player. Coordinates disappear when the map expires. Older hosts still support the player-centered diagram without the X/Y readout.

These coordinates identify a point in the game. They do not tell Companion which part of the world an unmarked screenshot depicts or how far you zoomed out. The optional screenshot below still needs a scale. No image is needed for the world grid.

## Download the game map on Android

The desktop can share **one still image** of your own pause map. The phone draws the roads locally while the game sends position, heading, route and marker updates. You can use the plain diagram without setting this up.

1. Park and open the game's pause map. Select **2D** with north up, recenter on the player and zoom out far enough to include the drive. If the control offers **3D View**, you are already in 2D. Keep the player stationary.
2. In desktop setup open **GPS map**. Choose **Capture game window** and select only the game. Capture stops after one frame. Alternatively choose a PNG, JPEG or WebP screenshot you just took. Use the sliders to center the player inside the white ring and exclude menus or personal details.
3. Check the preview. **Use this crop** makes the square available to securely paired Android phones. **Discard** sends nothing. Close the pause menu and return to gameplay without moving the character.
4. Stow the game phone. On Android tap **GPS → Map → Download**. Line up several purple dots with corresponding icons by adjusting the width. Check roads against the route as well. Some game icons represent a nearby entrance. Tap **Use map**. The cyan arrow is your live position. The grey dot marks where the image was captured. At close zoom you may see part of the original player icon behind it. Follow the cyan arrow.
5. Drive. **+** and **−** change the view. For a scale correction use **Map → Adjust width**. If you captured the wrong center or moved before finishing, park and capture a fresh image. Outside the square the route and live markers continue on the grid.

The desktop keeps one square JPEG in relay memory, at most 2048 pixels per side and 2 MiB. **Clear PC map** stops new downloads. Each phone keeps its own copy in memory. Use **Map → Forget map** to remove it. You can reopen GPS without downloading again in the same app and game session. A different pairing or game session invalidates the old alignment. A screenshot you selected remains in its original location. No game image is bundled with Companion.

## Read the route

The default view is a simplified route diagram. On Android the pink dot marks the player waypoint, the continuous mint line shows a confirmed road path and a dashed line points to the pin across any remaining gap. A dashed line alone means the road path is unavailable. Check the in-game map for roads, buildings, water and precise junctions. Zoom out if the waypoint is beyond the visible edge.

Pale dots represent nearby places. Android labels up to four at a time, hiding labels that would cover a route, marker or other label. Zoom in or open **Nearby** to choose from a crowded group.

When the game identifies two upcoming maneuvers, **Then** shows the distance from the first turn to the second. A later known turn cannot stand in for an unknown junction. The ordinary standby panel still works with a single maneuver or only a direction to the pin.

## Use spoken guidance on Android

See [driving tests on PengVIn and Vodka](voice-driving.md) for example warning distances and playback checks.

1. Set your distance units on the standby dashboard. Open **GPS** and tick **Voice**. You should hear “Spoken guidance enabled.” Check media volume and the phone’s selected audio output if the confirmation is silent.
2. Set a waypoint and drive toward a turn. Leave the panel open. Guidance starts when the vehicle moves at about 3 km/h or faster. You hear a preview, then a shorter instruction near the junction. Faster driving gives more warning. When the nearest turn is already close, you get the short instruction directly.
3. Untick **Voice** or close **GPS** to stop. A lost route or expired position stops current directions. Leaving standby or an incoming in-game call closes the panel and turns guidance off.

English cues are bundled with the app. No speech engine installation, network voice or location permission is needed. If Android has a local English voice, the app uses it for turn directions and can include approximate distances and a closely following turn. When less than 5.5 seconds remain before the urgent cue, the preview omits the following turn. Below four seconds it also omits the distance. Below two seconds it waits for the urgent cue. These are estimates based on current speed. If the engine cannot start, the app uses its shorter built-in instructions. Both paths request temporary navigation audio focus. They respect other calls and audio focus changes.

## Freshness and scope

The PC reads the map on demand. It sends heading, relative distances and offsets in metres to the viewer requesting the map. Only a GPS map request with `"world":true` receives the player’s absolute game position as `world: [x, y]`. Android asks while its GPS panel is open. Player handles stay on the desktop. The position comes from the same game sample as the map revision. Route points, places and waypoint commands still use relative offsets. A temporary game-session ID and movement relative to the first GPS fix keep a downloaded image aligned. The regular GPS feed contains no images. The diagram can show up to 80 supported nearby icons. Category names come from a small built-in list. Map icons refresh about every five seconds while GPS is open. Search covers those results only.

A tap refers to the position shown when you selected it. A separate confirmation requests one change over the same connection. The host checks the player, earlier waypoint, current controls and time again on the game tick. It drops stale actions on a disconnect, competing viewer, call or focus loss. The diagram expires after at most 1.6 seconds without an updated sample. Leave menus and return focus to the game if GPS keeps waiting.

## Verification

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

The waypoint interface and icon pool layout follow [mavis140's Phone Maps](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d), GPL-3.0-or-later. [GPS HUD by garuspl](https://github.com/garuspl/gta6-gps-hud) documents the matching road route layout. [Grand Theft Companion](https://github.com/BrianJr03/GrandTheftCompanion#blips-view) inspired the nearest-first list.
