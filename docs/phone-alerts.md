# Optional in-game phone alerts

This feature is off by default. It can show a three-second **Phone notification** tip during gameplay. The game receives a single signal. Sender names, app names, message content and actions stay off the game connection.

## Enable on one game profile

1. Use the updated Companion game plugin and VISE with Luau and Game UI. Stop the game.
2. Copy only [ifruit_phone_alerts.luau](../phone-alerts/ifruit_phone_alerts.luau) to the active profile's script directory. Use `mods/.pengvin/data/vise/user-scripts/` for PengVIn or the runner's `scripts/` folder for stock Vodka. Leave the test files out. The script requires neither a phone-kit renderer nor PhoneComms.
3. Start the game. Pair Android with the intended PC, [opt in on Android](android-phone-alerts.md) and select one app. Keep Companion on standby, the in-game phone away and gameplay focused.
4. To disable on the PC, remove the script and restart that profile. On Android, turn forwarding off or revoke notification access.

The tip is suppressed during calls, menus, camera use, loss of focus or an active phone display. A missed tip is discarded. The game accepts at most one signal every 30 seconds, shared by all paired devices. If the VISE tip service refuses a request, the script deactivates for that session.

## Verify the signal

A current authenticated WebSocket can send the exact JSON object `{"t":"phone_alert"}` when status includes `"phone_alert":true`. Extra fields fail. The host checks for a fresh pulse from the optional script and current gameplay before passing a single signal to the next game tick. Handoffs expire after 150 ms or on disconnection. The script displays fixed local text. No SMS or contact is created.

Test with an innocuous notification. Confirm that the game shows just the generic tip. Repeat immediately and check for no duplicate, then try again after 30 seconds. Repeat during a call or with the game out of focus. Check that no old tip appears when gameplay resumes. Finally disable forwarding and remove the script.

For automated checks use `cargo test --locked --manifest-path pengvin/ifruit-companion/Cargo.toml --lib phone_alert`, `bash phone-alerts/test.sh` with a Luau CLI on PATH or in `IFRUIT_LUAU`, and `bash vodka/asi/tests/run.sh` after the ASI build has prepared its SDK.
