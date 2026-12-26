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

## Standby previews

A native mod can show one temporary message on the paired handset without a VISE dependency. Once the game displays your phone notification, emit the following event once. Keep the normal notification independent of the return value.

```rust
let _ = host.events().emit("ifruit:notice_v1",
    r#"{"id":"harbor","name":"Harbor Club","body":"Dock open"}"#, 0);
```

Use an ID of 1–64 ASCII letters, digits, hyphens or underscores. Keep the name within 64 UTF-8 bytes and the message within 240. Send plain text suitable for the paired user. The four-second preview grants no controls and plays no sound. Skip silent inbox updates, private data, repeated draws and alerts already handled by PhoneComms.

## Phone sounds

Native mods can opt in to Android phone sounds through PengVIn’s event bus. This works without VISE or a phone texture provider. Emit once after your audio API accepts the effect. Keep normal playback and input independent of the event result.

```rust
fn on_incoming_message(host: &pengvin_mod::Host, played_standard_alert: bool) {
    if played_standard_alert {
        let _ = host.events().emit("ifruit:sound_v1", r#"{"cue":"message"}"#, 0);
    }
}
```

Use `message` for an incoming text, `ring` for each audible incoming ring and `end` when a connected incoming call ends. PengVIn’s `CALL_RINGS` also covers outgoing calls. Check your call’s `CallDesc::DIALS` flag. Call state alone cannot tell you whether an effect played.

For an outgoing call with its own phone effects, use `ringback` for the remote ringing tone, `pickup` for connection and `hangup` for disconnection. These effects play only with iFruit open. They never create a standby alert or grant call controls. Skip muted audio, speech, custom ringtones, previews, failed requests and redraws.

Send only the cue in a JSON object of up to 64 UTF-8 bytes. Keep names, message text and audio files private. The companion rejects events with unknown cues or extra fields. Use either this event or the [VISE path](../VISE.md#phone-sounds) for a given alert. Skip alerts already handled by the title’s own ringtone or PhoneComms. Never replay missed events on reconnect.

The [isolated test fixture](../tests/phone-calls/README.md) exercises the message event and an independent native phone call. A sound event alone never creates a call preview or grants input.

If your mod can also report cancellation, use [`ifruit:ring_v1`](../VISE.md#stopping-an-incoming-ring) for the incoming ring. Emit `{"app":"Dispatch","id":42,"playing":true}` through `host.events()` after successful playback and send the same app label and ID with `playing` set to `false` on answer or release. This also works without VISE. Avoid sending a second `ring` cue for the same sound.

WebSocket clients receive the usual `phone_sound` with a generated ID. On `{"t":"phone_ring_stop","id":123}`, stop only an incoming ring still playing with that sound ID on that connection. A new ring or an end tone replaces the old one. The event carries no mod handle and needs no reply.

## PandaMart and Pandakea

Leering’s PandaMart 7.0.1 supplies both shops. The stock mod shows a private phone picture with the renderer helper. The [local builder](build_pandamart.py) adds direct touch to a separate build of the two shops. It leaves your installed mods, saves, settings and Git checkout alone.

### Build a separate copy

Use Linux x86-64, Python 3.10+, Git, Rust 1.100.1 and a local clone of the PengVIn community catalog containing commit `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1`. Cargo needs the locked dependencies cached locally. If needed, run `cargo fetch --locked --manifest-path pandamart/Cargo.toml` from a trusted checkout of that revision before building. Run the following from this SDK directory with your local path to the catalog.

```sh
out=$(mktemp -d)
python3 build_pandamart.py /path/to/pengvin-community-mods "$out/pandamart"
```

The script reads only the pinned Git objects, checks the catalog and SDK, applies the [source patch](pandamart-7.0.1.patch) in a temporary directory and runs the shop, renderer and VISE launch tests. It builds offline and puts the library, default settings, generated catalog and license files in a new folder. The destination must have an existing parent outside Git worktrees. A failed build leaves no partial mod.

If a shop flashes back to Home on an older touch build, rebuild it with this script. A launch now waits up to 250 ms for the game script to open the shop. A call, a rebuilt grid or another screen taking over cancels the pending launch.

Use this folder as the only `pandamart` in a separate test profile. Enable it with VISE and iFruit Companion and restart the title. Let the two apps register with the phone stowed after loading a save. Then open **Apps** and choose either shop.

### On the phone

- Tap a tab, department or listing to browse. Swipe vertically to move by up to five rows or sideways to navigate.
- In PandaMart’s Vehicles tab, scroll to **The full list**. Tapping it or using the companion’s Select opens a flat list of the current phone listings. Tap an index tab to jump directly to a section. The index uses row numbers for price ordering or titles outside the supported alphabet. Tap Sort to switch order. Back returns through item details, the list and the shop.
- Actions belonging to an item stay on its detail page. Tapping a purchase, setting or waypoint highlights it. Open the controls sheet and use **Select** to confirm. Back leaves without confirming.
- If the shop changes a category, the price setting, or an offer while you select it, the phone refreshes the page. Check the updated selection and price before confirming again.
- Physical controls keep their original behavior, including opening the desktop text panel from Vehicles. That panel, furniture placement and gameplay outside the handset use the game controls.

Keep the original notices, GPL and MIT licenses with local builds. The patch includes context from Leering’s PandaMart and its VODKA base. See the [PandaMart MIT license](LICENSE-PandaMart-MIT.txt), the catalog’s `NOTICE.txt` and the [companion license](../LICENSE). The companion archive includes no PandaMart library or shop assets.

## Sunshine

Use this optional build for direct touch in Real Garages VI 0.17.2-pengvin.1. With the standard build, a tap anywhere chooses the highlighted option. The companion reads the input mode from Sunshine’s own frames.

VISE 0.9.10 has 16 native tick slots for all plugins. This build shares one slot across vehicle search, the jammer, loadouts and the phone. It runs those updates in their original order and leaves three more slots available for other mods. If the table is already full, setup stops before installing any of those features.

### Build a separate garage mod

Use the [same Linux toolchain and pinned community catalog](#build-a-separate-copy) as the shops, plus a C++ compiler and the original [real-garages-vi-0.17.2.zip](https://github.com/korpsicle/real-garages-vi/releases/tag/v0.17.2) from korpsicle. Cache the dependencies from that catalog revision with `cargo fetch --locked --manifest-path real-garages-vi/Cargo.toml` if needed. From this SDK directory run the following.

```sh
out=$(mktemp -d)
python3 build_sunshine.py /path/to/pengvin-community-mods \
  /path/to/real-garages-vi-0.17.2.zip "$out/real-garages-vi"
```

The [builder](build_sunshine.py) checks the ZIP against the catalog digest and takes only the missing script modules and phone-kit notice from it. It applies the [touch patch](real-garages-vi-0.17.2.patch) to a temporary copy of the pinned PengVIn port, runs the Rust and C++ tests offline and checks that the scripts and artwork are unchanged. Keep both builder scripts together. The archive includes the [Real Garages VI MIT notice](LICENSE-Real-Garages-VI-MIT.txt). The garage mod and its assets stay separate.

Use the new folder as the only copy of Real Garages VI in a separate profile with VISE and the companion enabled. Restart the title. The builder leaves your current mods, settings and saves alone.

### Touch controls

- Open **Apps** and tap **Sunshine**. Tap a visible button or card. If a card is cut off, the first tap scrolls it into view. Swipe or use the controls sheet to move the highlight.
- Tap **Cancel** or use **Back** to leave a question. Tapping a positive confirmation only highlights it. Check the details and use **Select** in the controls sheet to approve. GPS and delivery also require Select. If the details change, review the action again.
- Sunshine keeps polling the game. An identical status leaves the picture active. Each press needs a fresh picture before the next one, even after a missed tap. Physical controls retain their own input path and take priority.

## ViceNet

The [local builder](build_vicenet.py) adds touch to the Messages tile in ViceNet Contributors’ 2.2.3-pengvin.1. Use the [same Linux toolchain and catalog revision](#build-a-separate-copy) as the shops, plus a C++17 compiler and Go 1.24 or later. Keep `build_pandamart.py` alongside the builder. Cache the locked dependencies for `vicenet/Cargo.toml` first. Run these commands from this SDK directory.

```sh
out=$(mktemp -d)
python3 build_vicenet.py /path/to/pengvin-community-mods "$out/vicenet"
```

The builder applies the [phone changes](vicenet-2.2.3.patch) in a temporary directory, runs the C++, Go and Cargo checks offline and writes a new, disabled mod. It leaves installed files, settings and saves alone. On PengVIn this build uses ViceNet’s existing fallback for an absent Windows VIper bus. The Linux port lacks the shared locks needed to read that bus safely.

Use the new folder as the only copy of ViceNet in a separate profile with VISE and iFruit Companion. Enable ViceNet there and restart the title. Running ViceNet still uses its own launcher, network permissions and settings. See the generated folder’s README for its model and account options. The builder copies the [ViceNet MIT notice](LICENSE-ViceNet-MIT.txt) from the SDK into the new mod folder. Keep it with the patched sources.

- Tap **Apps** and **ViceNet**. Tap an existing conversation to open it. ViceNet can mark the conversation as read.
- Swipe vertically to change the highlighted conversation or scroll a thread. Use **Back** to return to the list, then again to close it.
- Use ViceNet’s usual controls to compose, send, create groups and add or remove contacts. A tap on the draft or a blank area never presses Enter. Touch yields to local input and only acts on the current phone page.
