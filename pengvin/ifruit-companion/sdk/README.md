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

Leering’s PandaMart 7.0.1 supplies both shops. The stock mod shows a private phone picture with the renderer helper. The [local builder](build_pandamart.py) adds direct touch to a separate build of the two shops. It leaves your installed mods, saves, settings and Git checkout alone.

### Build a separate copy

Use Linux x86-64, Python 3.10+, Git, Rust 1.100.1 and a local clone of the PengVIn community catalog containing commit `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1`. Cargo needs the locked dependencies cached locally. If needed, run `cargo fetch --locked --manifest-path pandamart/Cargo.toml` from a trusted checkout of that revision before building. Run the following from this SDK directory with your local path to the catalog.

```sh
out=$(mktemp -d)
python3 build_pandamart.py /path/to/pengvin-community-mods "$out/pandamart"
```

The script reads only the pinned Git objects, checks the catalog and SDK, applies the [source patch](pandamart-7.0.1.patch) in a temporary directory and runs the shop and renderer tests. It builds offline and puts the library, default settings, generated catalog and license files in a new folder. The destination must have an existing parent outside Git worktrees. A failed build leaves no partial mod.

Use this folder as the only `pandamart` in a separate test profile. Enable it with VISE and iFruit Companion and restart the title. Let the two apps register with the phone stowed after loading a save. Then open **Apps** and choose either shop.

### On the phone

- Tap a tab, department or listing to browse. Swipe vertically to move by up to five rows or sideways to navigate.
- In PandaMart’s Vehicles tab, scroll to **The full list**. Tapping it or using the companion’s Select opens a flat list of the current phone listings. Tap an index tab to jump directly to a section. The index uses row numbers for price ordering or titles outside the supported alphabet. Tap Sort to switch order. Back returns through item details, the list and the shop.
- Actions belonging to an item stay on its detail page. Tapping a purchase, setting or waypoint highlights it. Open the controls sheet and use **Select** to confirm. Back leaves without confirming.
- If the shop changes a category, the price setting, or an offer while you select it, the phone refreshes the page. Check the updated selection and price before confirming again.
- Physical controls keep their original behavior, including opening the desktop text panel from Vehicles. That panel, furniture placement and gameplay outside the handset use the game controls.

Keep the original notices, GPL and MIT licenses with local builds. The patch includes context from Leering’s PandaMart and its VODKA base. See the [PandaMart MIT license](LICENSE-PandaMart-MIT.txt), the catalog’s `NOTICE.txt` and the [companion license](../LICENSE). The companion archive includes no PandaMart library or shop assets.
