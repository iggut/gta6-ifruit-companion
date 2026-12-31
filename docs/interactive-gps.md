# Interactive game GPS

Use **GPS** on standby to put a waypoint on the game map, review the route or find a nearby destination. This works through the desktop plugin for PengVIn and stock Vodka with VISE. Use the 1.1.0 app or the matching browser client with an authenticated pairing. GPS uses the player's position in the game. It needs no Android location permission, third-party map service or extra game script.

## Plan a trip

1. Return to gameplay, put the in-game phone away and leave the game window focused. If the companion is showing live video, use **Stow**. Leave other viewers on standby too.
2. Tap **GPS**. The centre follows your character, the arrow shows your heading and north stays at the top. **+** zooms in and **−** zooms out. A route can appear on foot as well as in a vehicle.
3. Choose a point on the diagram or a listed place. Android **Nearby** searches by category and lists the closest matches first. Its arrows use the same north-up orientation as the diagram. The browser shows its search box alongside or below the diagram. Try **Food**, **Clothing**, **Bank** or **Garage**. Results depend on the icons the game supplies. Generic categories can include several businesses or activities.
4. Choose **Set pin** to confirm. This replaces any player waypoint in the game. **Cancel** leaves the game alone. A successful change shows a new pin on a fresh reading from the game. If a selection expires or the game changes the waypoint, check the game map and choose the destination again.
5. Use **Clear pin** and confirm to remove the player waypoint. **Done** closes the diagram and leaves the waypoint in place. The [standby driving panel](driving.md) continues to show directions while you drive.

## Read the route

This is a simplified route diagram. On Android the pink dot marks the player waypoint, the continuous mint line shows a confirmed road path and a dashed line points to the pin across any remaining gap. A dashed line alone means the road path is unavailable. Check the in-game map for roads, buildings, water and precise junctions. Zoom out if the waypoint is beyond the visible edge.

Pale dots represent nearby places. Android labels up to four at a time, hiding labels that would cover a route, marker or other label. Zoom in or open **Nearby** to choose from a crowded group.

When the game identifies two upcoming maneuvers, **Then** shows the distance from the first turn to the second. A later known turn cannot stand in for an unknown junction. The ordinary standby panel still works with a single maneuver or only a direction to the pin.

## Use spoken guidance on Android

1. Set your distance units on the standby dashboard. Open **GPS** and tick **Voice**. You should hear “Spoken guidance enabled.” Check media volume and the phone’s selected audio output if the confirmation is silent.
2. Set a waypoint and drive toward a turn. Leave the panel open. Guidance starts when the vehicle moves at about 3 km/h or faster. You hear a preview, then a shorter instruction near the junction. Faster driving gives more warning. When the nearest turn is already close, you get the short instruction directly.
3. Untick **Voice** or close **GPS** to stop. A lost route or expired position stops current directions. Leaving standby or an incoming in-game call closes the panel and turns guidance off.

English cues are bundled with the app. No speech engine installation, network voice or location permission is needed. If Android has a local English voice, the app uses it for turn directions and can include approximate distances and a closely following turn. If the engine cannot start, the app uses its shorter built-in instructions. Both paths request temporary navigation audio focus. They respect other calls and audio focus changes.

## Freshness and scope

The PC reads the map on demand. It sends heading, relative distances and offsets in metres to the viewer requesting the map. Player handles, absolute coordinates and map textures stay on the desktop. The diagram can show up to 80 supported nearby icons. Category names come from a small built-in list. Map icons refresh about every five seconds while GPS is open. Search covers those results only.

A tap refers to the position shown when you selected it. A separate confirmation requests one change over the same connection. The host checks the player, earlier waypoint, current controls and time again on the game tick. It drops stale actions on a disconnect, competing viewer, call or focus loss. The diagram expires after at most 1.6 seconds without an updated sample. Leave menus and return focus to the game if GPS keeps waiting.

## Verification

Run the following checks from the repository root.

```sh
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml gps
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml map_request_is_read_only
cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml navigation_is_relative
bash android/tests/run.sh
node --test relay/test_web.cjs
```

For a live check, use a disposable game profile. Test a cancelled selection, a new waypoint, a replacement and a clear. Compare the actual pin with the game, then drive through two junctions. Change the waypoint in game during confirmation and verify the original selection cannot overwrite it. Check focus loss, calls, reconnection and leaving GPS. Repeat on both runners and distinguish scripted fixtures from live gameplay results.

To diagnose Android playback, opt in to the GPS debug log on a connected test phone.

```sh
adb shell setprop log.tag.iFruitGPS DEBUG
adb logcat -s iFruitGPS:D
```

Look for `start` and `done` with `path=bundled` or `path=system`. The log includes the local cue, relative distance to the maneuver, vehicle speed and remaining route distance. A value of −1 means unavailable. It omits coordinates, waypoint names and device identifiers. The events report playback callbacks. Check the actual output separately to confirm audibility. Stop logcat and run `adb shell setprop log.tag.iFruitGPS INFO` to disable tracing.

The SDK build packages twelve checked-in Ogg Opus clips from `android/res/raw/gps_*.ogg`. The optional generator `python android/gps_sounds.py` uses local eSpeak NG and FFmpeg to synthesize the English phrases defined in `GpsPlan.Cue`.

## References

The waypoint interface and icon pool layout follow [mavis140's Phone Maps](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d), GPL-3.0-or-later. [GPS HUD by garuspl](https://github.com/garuspl/gta6-gps-hud) documents the matching road route layout. [Grand Theft Companion](https://github.com/BrianJr03/GrandTheftCompanion#blips-view) inspired the nearest-first list.
