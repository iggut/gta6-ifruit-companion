# Direct taps for registered PengVIn phone apps

[ifruit_app.rs](ifruit_app.rs) adds a tap callback to an ordinary PengVIn phone app. The app must own the page it paints. Overlay tiles and shortcuts to title apps are ineligible. For a private texture layer see [the native layer SDK](README.md). For Luau see [the VISE guide](../VISE.md).

Direct taps use the companion’s optional PengVIn renderer helper. On a stock host the same binary still paints through `PhoneApi` and receives the standard keyboard, mouse and controller callbacks. No companion library is linked into the app.

The [v5 helper](../README.md#registered-app-controls) can also call the ordinary `PhoneApp` handlers for `PRESS_FIRST`, `PRESS_SECOND`, wheel notches and rotation. These work with or without the tap extension. Keep the same checks you use for physical input. Declare `PhoneApp::ROTATES` only when your app can repaint in both orientations. A rotation requested through the companion applies to the open app and preserves the player's home orientation.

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

The private descriptor keeps the standard `PhoneApp` prefix and appends a version tag, tap callback and synchronous paint binding. A stock host copies its known prefix. Only the helper recognizes the exact extended descriptor. Recheck this integration when upgrading to an SDK that changes the descriptor size.
