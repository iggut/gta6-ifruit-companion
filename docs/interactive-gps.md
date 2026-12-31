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

On Android, select **Voice** inside GPS for English turn announcements. This uses the phone's selected text-to-speech engine and requires an English voice. Guidance plays while the panel is open. Closing GPS or leaving standby stops the voice. Toggle distance units on the ordinary dashboard before opening GPS.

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

## References

The waypoint interface and icon pool layout follow [mavis140's Phone Maps](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d), GPL-3.0-or-later. [GPS HUD by garuspl](https://github.com/garuspl/gta6-gps-hud) documents the matching road route layout. [Grand Theft Companion](https://github.com/BrianJr03/GrandTheftCompanion#blips-view) inspired the nearest-first list.
