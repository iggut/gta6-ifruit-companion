# Native phone layers on PengVIn

Use this opt-in interface for a Linux mod that owns a private phone texture. The game keeps its existing keyboard and controller input. The companion never registers a tile, claims focus, opens another mod from disk or sends synthetic keys through this interface. Apps using [VISE render targets](../VISE.md) can use the Luau module instead.

## Add a provider

Apps that already submit one full 512×1024 RGBA rectangle through PengVIn’s texture layers can be mirrored with the updated renderer helper. Add a provider for touch input. If your app uses both paths, give the provider the same pixels as the texture layer. A disagreement blocks input until the images match.

Copy [ifruit_phone.rs](ifruit_phone.rs) into your Rust crate. The module uses the standard library and the Linux dynamic loader. The first full frame looks for one already loaded companion library in the standard `ifruit-companion` directory, including PengVIn’s temporary library names. An absent or incompatible receiver leaves your normal app running. Restart the title after installing either mod.

```rust
mod ifruit_phone;
use ifruit_phone::{Action, Provider};
static PHONE: Provider = Provider::new();
```

1. Call `PHONE.show(revision, rgba)` every frame while your full phone page owns the screen. Use 512×1024 tightly packed RGBA8, top left first. Pass the finished image and its strictly increasing nonzero revision together. Advance it for every image, price, hit target, page or owner change. Never send an icon, a loading buffer or a partial layer.
2. From the active page’s normal input poll, call `PHONE.poll(revision, blocked)`. Set `blocked` whenever a physical control is pressed or releasing, the current paint is stale, or focus or ownership is uncertain. A blocked poll drops pending gestures. Ignore a returned action if anything has changed since the poll.
3. Handle `Action::Tap(x, y)` against the visible, enabled controls from that exact paint. Both axes are normalized from 0 to 1. Use your app’s usual handlers for directions, tab changes, Back and Select. Recheck inventory and prices before applying an action. Require explicit confirmation for purchases and actions that change the world.
4. Call `PHONE.close()` on every exit or interruption. Never pass unhandled input to the title. The receiver stops accepting stale frames after 400 ms. Competing providers or a competing phone surface suspend control.

A new revision cancels the old gesture and all pending presses. A vertical swipe delivers one `Action::Scroll(rows)` on lift, up to five rows in either direction. Positive counts move down the list. Apply only navigation and redraw once. A sideways swipe sends Left or Right. The 0.6.0 client sends the route with each event. Unscoped requests cannot control these pages.

## PandaMart and Pandakea

The [source patch](pandamart-7.0.1.patch) targets Leering’s PandaMart 7.0.1 in the PengVIn community catalog at `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1`. Both apps use that mod. The companion does not change an installed PandaMart or ship its assets. Use a clean checkout of that catalog revision and point `sdk` to this directory. From the catalog root run

```sh
git apply --check --directory=pandamart "$sdk/pandamart-7.0.1.patch" &&
git apply --directory=pandamart "$sdk/pandamart-7.0.1.patch" &&
cd pandamart &&
cp "$sdk/ifruit_phone.rs" port/crates/phonemod-hle/src/ &&
cargo test --locked -p phonemod-hle -p phonemod-gpu --lib &&
cargo build --profile quick --locked
```

Use the rebuilt `libpandamart.so` with the matching catalog, configuration, manifest, notices and licenses in a separate test profile. Enable VISE, PandaMart and the companion. Let both apps register with the handset closed after loading a save. Open Apps and choose either shop. Tap a row to browse. For a purchase, setting or waypoint, tapping only highlights the action. Use Select to confirm or Back to leave. The controller-only “The full list” panel is available through the game controls. The shop’s own editor and other gameplay outside the phone still use physical controls.

The patch includes context from PandaMart, copyright 2026 Leering, under the [PandaMart MIT license](LICENSE-PandaMart-MIT.txt). Keep the upstream notices and licenses with any build. Companion code follows the [project license](../LICENSE).
