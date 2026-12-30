# Direct taps for registered PengVIn phone apps

[ifruit_app.rs](ifruit_app.rs) adds a tap callback to an ordinary PengVIn phone app. The app must own the page it paints. Overlay tiles and shortcuts to title apps are ineligible. For a private texture layer see [the native layer SDK](README.md). For Luau see [the VISE guide](../VISE.md).

Direct taps use the companion’s optional PengVIn renderer helper. On a stock host the same binary still paints through `PhoneApi` and receives the standard keyboard, mouse and controller callbacks. No companion library is linked into the app.

The [v5 helper](../README.md#registered-app-controls) can also call the ordinary `PhoneApp` handlers for `PRESS_FIRST`, `PRESS_SECOND`, wheel notches and rotation. These work with or without the tap extension. Keep the same checks you use for physical input. Declare `PhoneApp::ROTATES` only when your app can repaint in both orientations. A rotation requested through the companion applies to the open app and preserves the player's home orientation.

## Navigation sounds

The updated renderer helper reports navigation to Android through the existing `PhoneApp` press callback result. This covers physical input and Android swipes and taps in directional mode. No tap extension is required. Return `true` when you handle a direction or Select. PengVIn also reports Back when an unhandled Back closes your app.

With the matching helper and companion mod, queuing a directional press is silent. The renderer checks the app, screen and registration again before dispatch. A declined direction or Select stays quiet. A Select that opens the same app’s verified text field can click once as the keyboard takes focus. See the [Pattern test](../tests/phone-pattern/README.md#check-directional-feedback) for a reproducible example.

For apps using `Registration`, advance the layout revision when the highlight changes and keep it stable for cosmetic animation. A handled direction needs a new layout before Android plays a tick. Without layout revisions the press result is the only signal. Consuming a direction at a list boundary can therefore produce a tick even when the highlight stays put.

## Register once

Copy `ifruit_app.rs` into your Rust crate and declare `mod ifruit_app;`. Use the PengVIn 1.9 SDK headers or Rust crate with the 128-byte `PhoneApp` descriptor. Phone apps require at least ABI 1.7 in `mod.toml`. Keep any higher minimum required by your other APIs.

Keep your usual `pengvin_mod::phone::App` implementation. Implement `ifruit_app::TouchApp` for the same type, then register once during mod initialization. The Phone Targets sample in the source tree at `pengvin/ifruit-companion/tests/phone-targets/src/lib.rs` shows a complete rotating app.

```rust
// app is an Arc of your app, with registration: OnceLock<ifruit_app::Registration>.
let registration = ifruit_app::add(host, &listing, Arc::clone(&app))
    .ok_or("phone app registration failed")?;
app.registration.set(registration).map_err(|_| "already registered")?;
```

Use `registration.id()` for the standard phone methods, including `mark`, `close` and `remove`. As with PengVIn’s Rust `Phone::add`, a successful registration retains one `Arc` for the title’s lifetime. Registering the same key again replaces the callbacks. Stop using an old registration on replacement, removal or shutdown. Avoid registering on every redraw.

`registration.supports_tap()` reports the renderer extension. It does not indicate whether a client is connected.

## Keep pixels and controls together

1. In `opened` and after a change, build the image and hit targets from the same state. Pass a nonzero `u64` revision and the finished pixels to `registration.paint(revision, &rgba)`. Use tightly packed RGBA8, 512×1024 upright or 1024×512 on its side, with the origin at the top left. Use that method on both stock and extended hosts.
2. Increase the revision on every open, rotation, scroll that moves hit targets, page change, price change or change to a control’s meaning or availability. Keep the same revision for animation alone. If painting returns false, leave the new layout inactive and retry only while your app owns the screen.
3. Handle `fn tap(&self, revision: u64, x: u32, y: u32)` on the title’s script thread. Compare the revision with the current successfully painted layout under the same lock used for physical input. Ignore stale taps, hidden or disabled targets, and taps outside the controls. Coordinates are already in the logical orientation of your image. Apply the same checks and confirmations as for physical input.
4. Keep callbacks brief. Give local controls priority, keep Back and navigation in `App::press`, and mark the layout inactive in `closed`. Returning false for a Back press lets PengVIn close the app. Never translate missed taps into title input.

With a live WebSocket connection, Android waits for the same app to publish a new layout on the same screen and in the same orientation before vibrating. A recent Back action can also be confirmed by returning directly to the native home screen. Only the handset that sent the touch gets this feedback. A new layout within 250 ms of a dispatched gesture can trigger a tick, so avoid advancing the revision for idle repaints.

## Give a painted Back button the right sound

By default a successful tap sounds like Select. To distinguish Back, paging and selection, copy [ifruit_phone.rs](ifruit_phone.rs) alongside `ifruit_app.rs`. In `TouchApp::tap`, use the same hit test that handles the control. Report its result before painting the next layout.

```rust
use ifruit_phone::{Provider, TapTarget};
static PHONE: Provider = Provider::new();

// Inside tap, with your current registration and locked view.
PHONE.registered_tap(registration.id(), x, y, || {
    if !view.open || revision != view.revision {
        return None;
    }
    if view.back_contains(x, y) {
        return view.go_back().then_some(TapTarget::Back);
    }
    view.select_at(x, y).then_some(TapTarget::Select)
});
// Paint only when the layout changed.
```

Use `TapTarget::Move` for paging arrows or a changed highlight. Return `None` for disabled controls, stale layouts and misses. Pass the exact logical pixels received in the callback, including in landscape. The companion checks the app and pixel, accepts the result only once and still waits for a new layout. The handler runs once even when the companion is absent or too old to interpret the result. Keep physical input in the ordinary app callbacks.

The private descriptor keeps the standard `PhoneApp` prefix and appends a version tag, tap callback and synchronous paint binding. A stock host copies its known prefix. Only the helper recognizes the exact extended descriptor. Recheck this integration when upgrading to an SDK that changes the descriptor size.

## Phone Maps 0.3.2

The optional Maps build adds direct taps to the [Phone Maps app](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d) on PengVIn. It needs the [post-paint helper](../README.md#pengvin-renderer-patch) for direct touch. The app uses the game's own waypoint. Changing it affects navigation in the game too.

Use Git, Python 3 and the Rust toolchain specified in the Maps checkout. From the Companion mod folder, build into a new directory outside both repositories. The builder reads the pinned Git objects, runs offline tests and includes the modified source with the library. It never installs anything.

```sh
git clone https://github.com/mavis140/phone-maps.git ~/phone-maps-source
mkdir -p ~/ifruit-trial
python3 sdk/build_phone_maps.py ~/phone-maps-source ~/ifruit-trial/phone-maps
```

With the game closed, use a separate profile or move the original `phone-maps` folder to a backup outside `mods`. Copy the new `phone-maps` folder into `mods`. Enable Maps and Companion and start the game. Keep only one copy of Maps enabled. To roll back, close the game, move the trial folder out and restore the original folder. Leave the map cache and settings in place.

1. Open the game's map for about ten seconds to load the area, then close it. Open **Maps** on the in-game phone.
2. Tap a location to move the crosshair, or choose **Aim** to stop following. Use **−** and **+** to zoom. Tap again to adjust your aim.
3. Choose **Set pin** to use the crosshair or the nearby icon. Choose **Clear** when the crosshair is on the existing pin. **Follow** returns to your position.
4. Use Back to leave Maps. Keyboard, mouse and controller bindings stay with the original app.

If the buttons are absent, check the loaded app and renderer versions. The standard Maps build handles keyboard and mouse input directly. Its phone callback alone does not move the map.
