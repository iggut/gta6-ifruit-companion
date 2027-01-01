# Native phone layers on PengVIn

Use this opt-in interface for a Linux mod that owns a private phone texture. The game keeps its existing keyboard and controller input. The companion never registers a tile, claims focus, opens another mod from disk or sends synthetic keys through this interface. Apps using [VISE render targets](../VISE.md) can use the Luau module instead.

For read-only listings, stats and GPS pins in Android Game apps, see [Companion cards](CARDS.md).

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

For precise feedback, use `PHONE.poll_with_hits(revision, blocked, |x, y| ...)` in step 2. Look up the enabled control on the current page and return `Some(TapTarget::Back)` for a Back button, `Some(TapTarget::Move)` for a paging arrow, `Some(TapTarget::Select)` for a selection, or `None` for a miss. Save the hit for step 3. Apply it only if the poll returns a tap and the page still matches. The callback runs locally once per tap. A miss consumes the gesture. Older receivers still deliver the action with their original feedback.

On Android, the touch indicator appears immediately. With a live WebSocket connection, the handset waits for the same provider to advance its page before giving the user a tactile tick. Only the handset that sent the gesture vibrates. Keep the current revision for a miss, disabled row or unchanged selection. The companion checks the next revision for up to 250 ms after input. It cannot tell whether an unrelated layout change came from a background update.

A new revision cancels the old gesture and all pending presses. A vertical swipe delivers one `Action::Scroll(rows)` on lift, up to five rows in either direction. Positive counts move down the list. Apply only navigation and redraw once. A sideways swipe sends Left or Right. The 0.6.0 client sends the route with each event. Unscoped requests cannot control these pages.

## Standby previews

A native mod can show one temporary message on the paired handset without a VISE dependency. Once the game displays your phone notification, emit the following event once. Keep the normal notification independent of the return value.

```rust
let _ = host.events().emit("ifruit:notice_v1",
    r#"{"id":"harbor","name":"Harbor Club","body":"Dock open"}"#, 0);
```

Use an ID of 1–64 ASCII letters, digits, hyphens or underscores. Keep the name within 64 UTF-8 bytes and the message within 240. Send plain text suitable for the paired user. The preview grants no controls and plays no sound.

Set `duration_ms` to a whole number from 1 to 60000 to match the game notification. The handset shows a preview for at most ten seconds. Missing or invalid durations use four seconds. Reconnecting does not restart the timer.

Include `"vibrate":false` to suppress the Android preview vibration for this message. Omitting it respects the user’s haptic settings. Older clients may ignore this field. Skip silent inbox updates, private data, repeated draws and alerts already handled by PhoneComms.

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

## Item previews

A mod drawing a separate card alongside a native phone list can call `Provider::preview(revision, rgba)` after a successful draw. Pass a nonzero revision and one tightly packed 720×432 RGBA8 image in row order. Change the revision when the image changes. Repeat it while visible to renew a 400 ms lease. Call `hide_preview()` on failed draws, dismissal and shutdown. The companion copies changed images before returning and sends a 360×216 JPEG to paired Android viewers that advertise preview support. The artwork alone never registers controls or triggers sound.

Only publish while the relevant list is on screen. The companion can check the live phone route and competing providers, but only the mod knows which row owns the artwork. A preview cannot replace the phone picture or take control of an app.

### Optional list navigation

For a native list where one Up or Down moves the highlight exactly one row, use `Provider::preview_list(revision, rgba, previous, next)`. Set each flag only if the adjacent row exists and its artwork is known. Give every new selection a new revision, even when two items have identical art. Use `preview` for uncertain focus, submenus and anything that activates an item on movement. Hide the card immediately when leaving the list.

Android displays separate buttons below the image. Each press targets the exact advertised card over the current WebSocket. The host checks the viewer, active native screen, focus, direction and a 150 ms freshness window before issuing one Up or Down on the next game tick. A successful key press spends that card’s ticket and sends one movement cue. There is no Select action, key repeat or retry. Older Android builds ignore the optional JPEG metadata.

### Garage Lens

The [local builder](build_garage_lens.py) adapts Garage Lens 0.6.0-pengvin.1 and 0.6.0-pengvin.2 for **Scooter Bros → My Vehicles**. Use the matching development builds of the Android app and PengVIn companion. The stock Garage Lens build draws its card only on the desktop.

Use Linux x86-64, Python 3.10+, Git, a C++ compiler, Rust 1.100.1 and a local PengVIn community catalog clone with the source objects for the installed version. The builder checks the entire manifest and controller script before patching the pinned source.

| Installed Garage Lens | Catalog commit |
| --- | --- |
| 0.6.0-pengvin.2 | `4a961c4a73d8f35ee4087bbd051fc7af230a280d` |
| 0.6.0-pengvin.1 | `0f156c3220d27042a2ae5715fb738388c809773a` |

Cache the locked dependencies with `cargo fetch --locked --manifest-path garage-lens/Cargo.toml` in a trusted checkout of that revision if necessary. From this SDK directory, give the builder your catalog, original installed mod with artwork, and a new folder in a separate profile.

```sh
python3 build_garage_lens.py /path/to/pengvin-community-mods \
    ~/.local/share/PengVIn/mods/garage-lens /path/to/test-profile/mods/garage-lens
```

On hosts with PengVIn native watches, the modified mod also observes the title’s own phone message reads. This lets it start collecting the list before the title adds vehicles and catch focus changes between script ticks. It never removes a message or skips the game’s call. With an observed list, use **Previous** and **Next** under the image to browse adjacent vehicles. Use 0.6.0-pengvin.2 for garages with empty slots. It keeps the vehicle cards aligned with their phone rows. Neither arrow skips an empty slot, so use the game controls to cross one. Without a watch, the card stays read-only and the original Luau poll can miss the opening or show the previous row. The list highlight in the game is authoritative.

The offline build checks pinned sources, tests the modified library and copies your existing PNGs and INI file. Enable VISE and just one copy of Garage Lens in the test profile. Open My Vehicles and tap **Preview** at the bottom of the phone. The original mod determines which vehicles have artwork. While browsing, its desktop canvas supplies the same card to Android. Keep the [Garage Lens MIT notice](LICENSE-Garage-Lens-MIT.txt) and accompanying licenses with local builds. This SDK distributes no Garage Lens library or artwork.

## PandaMart and Pandakea

Leering’s PandaMart 8.0.0 and 7.0.1 each supply both shops. The stock mod shows a private phone picture with the renderer helper. The [local builder](build_pandamart.py) adds direct touch to a separate build of the two shops. It leaves your installed mods, saves, settings and Git checkout alone.

### Build a separate copy

Use Linux x86-64, Python 3.10+, Git, Rust 1.100.1 and a local clone of the PengVIn community catalog containing the matching commit. Choose the version listed in your PandaMart `mod.toml`.

| PandaMart | Catalog commit | Shop integration |
| --- | --- | --- |
| 8.0.0 | `6781d7315aa2f83913c953dc3605f3a7469ff34b` | [8.0.0 patch](pandamart-8.0.0.patch) |
| 7.0.1 | `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1` | [7.0.1 patch](pandamart-7.0.1.patch) |

Cargo needs the locked dependencies cached locally. If needed, run `cargo fetch --locked --manifest-path pandamart/Cargo.toml` from a trusted checkout of that revision before building. Run the following from this SDK directory with your local path to the catalog.

```sh
out=$(mktemp -d)
python3 build_pandamart.py --version 8.0.0 /path/to/pengvin-community-mods "$out/pandamart"
```

For 7.0.1, use `--version 7.0.1` or omit the flag. The script reads only the pinned Git objects, checks the catalog and SDK, applies the [shared patch](pandamart-common.patch) and matching version patch in a temporary directory and runs the shop, renderer and VISE launch tests. It builds offline and puts the library, default settings, generated catalog and license files in a new folder. The destination must have an existing parent outside Git worktrees. A failed build leaves no partial mod.

If a shop flashes back to Home on an older touch build, rebuild it with this script. A launch now waits up to 250 ms for the game script to open the shop. A call, a rebuilt grid or another screen taking over cancels the pending launch.

Use this folder as the only `pandamart` in a separate test profile. Enable it with VISE and iFruit Companion and restart the title. Let the two apps register with the phone stowed after loading a save. Then open **Apps** and choose either shop.

### On the phone

- Tap a tab, department or listing to browse. Swipe vertically to move by up to five rows or sideways to navigate.
- In PandaMart’s Vehicles tab, scroll to **The full list**. Tapping it or using the companion’s Select opens a flat list of the current phone listings. Tap an index tab to jump directly to a section. The index uses row numbers for price ordering or titles outside the supported alphabet. Tap Sort to switch order. When the game finishes loading vehicle names, the open listing updates its title and position. Back follows the same listing if the order changes while you read its details. If the listing disappears, Back returns to categories.
- Actions belonging to an item stay on its detail page. Tapping a purchase, setting or waypoint highlights it. Open the controls sheet and use **Select** to confirm. Back leaves without confirming.
- In 8.0.0, tapping **Buy** on a building plot highlights it. Read the price, then use **Select** to submit. The shop requires at least half a second of continuous price display on the in-game phone. A changed or withdrawn offer cancels the old selection. Tap **Back** to leave without buying.
- If the shop changes a category, the price setting, or an offer while you select it, the phone refreshes the page. Check the updated selection and price before confirming again.
- Physical controls keep their original behavior, including opening the desktop text panel from Vehicles. That panel, furniture placement and gameplay outside the handset use the game controls.

Keep the original notices, GPL and MIT licenses with local builds. The patch includes context from Leering’s PandaMart and its VODKA base. See the [PandaMart MIT license](LICENSE-PandaMart-MIT.txt), the catalog’s `NOTICE.txt` and the [companion license](../LICENSE). The companion archive includes no PandaMart library or shop assets.

## Sunshine

Use this optional build for direct touch in Real Garages VI 0.23.1-pengvin.1, 0.20.0-pengvin.1 or 0.17.2-pengvin.1. With the standard build, a tap anywhere chooses the highlighted option. The companion reads the input mode from Sunshine’s own frames.

This build uses one shared VISE tick slot. It runs vehicle search, the jammer, loadouts and the phone in their original order. Versions 0.20.0 and 0.23.1 also keep the optional plate and performance updates in that sequence. If the table is full, setup stops before installing any of those features.

### Build a separate garage mod

Use the [Linux toolchain](#build-a-separate-copy), a C++20 compiler and the original ZIP from korpsicle. The builder chooses the source revision by the ZIP’s size and SHA-256 digest. Your local community catalog needs the matching Git objects.

| Upstream ZIP | Catalog commit |
| --- | --- |
| [real-garages-vi-0.23.1.zip](https://github.com/korpsicle/real-garages-vi/releases/tag/v0.23.1) | `25d047b56fc2f570e0f973dbab9b5905a30c6a59` |
| [real-garages-vi-0.20.0.zip](https://github.com/korpsicle/real-garages-vi/releases/tag/v0.20.0) | `8c8e419bbe311e4fa19d88914a4ad8b2f41d4aaf` |
| [real-garages-vi-0.17.2.zip](https://github.com/korpsicle/real-garages-vi/releases/tag/v0.17.2) | `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1` |

Cache the dependencies from that catalog revision with `cargo fetch --locked --manifest-path real-garages-vi/Cargo.toml` if needed. From this SDK directory run the following.

```sh
out=$(mktemp -d)
python3 build_sunshine.py /path/to/pengvin-community-mods \
  /path/to/real-garages-vi-0.23.1.zip "$out/real-garages-vi"
```

The [builder](build_sunshine.py) checks the ZIP against the catalog digest and takes only the missing script modules and phone-kit notice from it. It applies the [shared touch code](real-garages-vi-0.17.2.patch) and the applicable changes for [0.20.0](real-garages-vi-0.20.0.patch) and [0.23.1](real-garages-vi-0.23.1.patch) to a temporary copy of the pinned PengVIn port, runs the Rust and C++ tests offline and checks that the scripts and artwork are unchanged. Keep all three patches and the builder scripts together. The archive includes the [Real Garages VI MIT notice](LICENSE-Real-Garages-VI-MIT.txt). The garage mod and its assets stay separate.

Use the new folder as the only copy of Real Garages VI in a separate profile with VISE and the companion enabled. Restart the title. The builder leaves your current mods, settings and saves alone.

### Touch controls

- Open **Apps** and tap **Sunshine**. Tap a visible button or card. If a card is cut off, the first tap scrolls it into view. Swipe or use the controls sheet to move the highlight.
- Tap **Cancel** or use **Back** to leave a question. Tapping a positive confirmation only highlights it. Check the details and use **Select** in the controls sheet to approve. GPS and delivery also require Select. If the details change, review the action again.
- On 0.23.1, tap **Settings** and choose a Marv message preference or workshop setting. Use **Select** to apply it. Workshop settings affect all saves. For boats, tap the scuba option to update the quote, then review the total before confirming.
- On the 0.20.0 and 0.23.1 touch builds, Sunshine [confirms navigation sounds](../VISE.md#confirming-a-navigation-sound) as soon as its worker handles the action. Tapping empty space stays silent.
- Sunshine keeps polling the game. An identical status leaves the picture active. Each press needs a fresh picture before the next one, even after a missed tap. Physical controls retain their own input path and take priority.

## ViceNet

The [local builder](build_vicenet.py) adds touch to the Messages tile in ViceNet Contributors’ 2.3.2-pengvin.1, 2.2.40-pengvin.1 and 2.2.3-pengvin.1. Use the [same Linux toolchain](#build-a-separate-copy) as the shops, plus a C++17 compiler and Go 1.24 or later. Keep `build_pandamart.py` alongside the builder. Cache the locked dependencies for `vicenet/Cargo.toml` first. Run these commands from this SDK directory.

```sh
out=$(mktemp -d)
python3 build_vicenet.py /path/to/pengvin-community-mods "$out/vicenet"
```

The default remains 2.2.3 at catalog commit `4ced2f32e4d3044ca9ed493adc45b6b7fe4311a1`. Have the selected commit and its ViceNet, SDK and VISE bridge files available locally. A missing file or failed check stops the build.

**Experimental 2.3.2** requires catalog commit `674a586f9862bf3a91a8e19b49a81423c0321396`. To build it in a separate directory, run

```sh
out=$(mktemp -d)
python3 build_vicenet.py /path/to/pengvin-community-mods "$out/vicenet" --version 2.3.2
```

**Experimental 2.2.40** requires `--version 2.2.40` and catalog commit `0f156c3220d27042a2ae5715fb738388c809773a` for the ViceNet source. Use a disposable profile with separate saves for both experimental versions. For VISE, use a build that includes [the native layout fix](https://git.gtahub.st/pengvin-community/pengvin-community-mods/commit/10fb25001a8734f9beaeb5b4128abada77ec3d38). Both the affected and corrected sources report 1.1.0. Earlier builds could corrupt memory even without ViceNet. For source installs, check the VISE revision in the mod browser metadata. The tested VISE source tree is `682846ee7ddec82bb9dc5ec938099e425d96fec7`.

The companion can also mirror the standard 2.2.40 and 2.3.2 SMS scripts without this builder. It checks the generated header and script body, then stages a temporary copy for the current session. The generated mailbox and session numbers stay local. Custom scripts and this SDK’s touch build are left alone. This adapter adds no controls.

The Linux test build omits the optional player `bwpn` field after a plugin fault during gameplay. ViceNet loses the hint about a long gun carried on the player’s back. This leaves equipped weapons and NPC equipment controls alone.

The builder applies the [shared changes](vicenet-2.2.3.patch) and the [contact and notification changes for 2.2.40 and 2.3.2](vicenet-2.2.40.patch) when needed in a temporary directory, runs the C++, Go and Cargo checks offline and writes a new, disabled mod. It leaves installed files, settings and saves alone. On PengVIn this build uses ViceNet’s existing fallback for an absent Windows VIper bus. The Linux port lacks the shared locks needed to read that bus safely.

Use the new folder as the only copy of ViceNet in a separate profile with VISE and iFruit Companion. Enable ViceNet there and restart the title. Running ViceNet still uses its own launcher, network permissions and settings. See the generated folder’s README for its model and account options. The builder copies the [ViceNet MIT notice](LICENSE-ViceNet-MIT.txt) from the SDK into the new mod folder. Keep it with the patched sources.

- Tap **ViceNet** directly or open it in **Apps**. Tap an existing conversation to open it. ViceNet can mark the conversation as read.
- In 2.2.40 and 2.3.2, **Mission** labels stay visible. When the game accepts a text through its phone notification API, the paired phone gets the same short preview and one message cue. A successful fallback card supplies a silent preview. Loading old messages, failed notifications and calls send no text alerts.
- Swipe vertically to move up to five contacts or message segments on release. The list stops at either end. Drag back to the starting point to cancel. Each successful swipe clicks once, even when ViceNet takes another frame to confirm the move. Use **Back** to return to the list, then again to close it.
- Use ViceNet’s usual controls to compose, send, create groups and add or remove contacts. A tap on the draft or a blank area never presses Enter. Touch yields to local input and only acts on the current phone page.

With a companion that supports [raw input confirmations](../VISE.md#confirming-a-navigation-sound), the ViceNet worker returns a numeric ticket after it opens a conversation, changes the selection, scrolls or goes back. Only the current action can trigger a sound. A stale tap, a list refresh or a swipe at the end of a thread stays silent. Older companions still use page changes for feedback.

From the source checkout, replay all three phone screens and the 2.2.40 and 2.3.2 notifications with synthetic data. Run from this SDK directory with the Luau CLI and the pinned catalog available.

```sh
IFRUIT_VICENET_CATALOG=/path/to/pengvin-community-mods IFRUIT_LUAU=/path/to/luau \
    python3 ../tests/test_vicenet_scripts.py
IFRUIT_VICENET_CATALOG=/path/to/pengvin-community-mods IFRUIT_LUAU=/path/to/luau \
    cargo test --manifest-path ../Cargo.toml --offline --locked vise::vicenet -- --nocapture
```
