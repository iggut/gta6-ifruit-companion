# iFruit Companion

Streams the title’s native `512×1024` in-game iFruit phone screen to the paired Android companion app with low latency, keeps the game in **3rd-person camera** while the companion is active (the character still holds and looks at the phone in hand), and forwards touch/swipe controls back into the game.

## Requirements

- PengVIn with Mod ABI `1.4` or newer (uses the Screens ABI to capture the native phone texture without network access inside the title). Direct attachments use the shared detour API in ABI 1.6 and title 1.0.2.1. Composed phone apps require the phone API (ABI 1.7+) and a compatible post-paint renderer. Without these observers, the native phone still works.
- A trusted private IPv4 network or Tailscale. The mod starts the bundled native relay through PengVIn’s network-enabled programs API. Source builds need Go 1.23+.
- The Android companion APK (`iFruitCompanion.apk` v0.6.0).
- Optional: write access to `/dev/uinput` on Linux for phone camera gyro aiming, shutter (`take`), and zoom (`zoom_in` / `zoom_out`). Without `/dev/uinput` access, those endpoints return `503 Service Unavailable` (`uinput_unavailable`); all other phone features keep working.

## Standby notices

When the Android app shows **Tap to wake**, paired users can see temporary previews from VISE PhoneComms. It listens for public `vise.phone.notify` events and incoming `vise.phone.call_started` events. Silent SMS events alone do not create a preview. The latest notice replaces the previous one. A notice expires after four seconds. Incoming call alerts clear on a matching end event or after ten seconds. Tapping a preview dismisses it only on Android.

The Contractor mirrors job texts once the game accepts the card or tip. Real Garages VI mirrors Marv’s new messages when the game accepts the bubble or its fallback. Only the SMS bubble triggers a message sound. Restoring a conversation leaves previous messages silent and preserves their read status. General help tips stay in the game.

Android also shows messages beside the live phone picture or in the controls handle. Opening or stowing iFruit keeps the original expiry time. Other [VISE](VISE.md#standby-previews) and [native mods](sdk/README.md#standby-previews) can send their own previews. These previews add no sound or controls.

The authenticated status response advertises `standby_notices` and includes the current `notice` or null. A preview contains a local numeric ID, kind, name, body and remaining lifetime in milliseconds. Clients should display the text as plain text and clear it on disconnect. The subscription does not count as a video viewer.

For an incoming call identified by [PhoneComms](VISE.md#incoming-calls), the paired standby socket can also receive `phone_call` with `id`, `revision`, `phase`, `name` and `remaining_ms`. Only show call controls for this object. Discard it on disconnect, withdrawal or expiry. Send `{"t":"phone_call","call_id":12,"revision":7,"action":"answer"}` over that WebSocket with the current ID and revision captured at tap time. A ringing call accepts `answer` or `decline`. A connected call has a new ID and accepts only `hangup`. Wait for a fresh status to confirm the result.

A short lease, game focus and the current script owner gate the buttons. Losing the active phone app, changing phase or missing the timing window invalidates queued actions. Native calls and unidentified callers remain preview-only. Phone navigation and stow retries stop during recognised calls. Conversation audio stays in the game.

When a supported PhoneComms call takes over the native phone while one viewer is streaming, the host can send `call_handoff: true`. Android confirms this with a fresh status read before stopping video. It keeps the authenticated socket and sends no stow or call command. Only a subsequent `phone_call` on standby can enable buttons.

For 500 ms after an explicit close, the host can report `ended_call_id` with the public ID of the final call phase. Android can resume video on the next native route if the same connection yielded a live picture for that call and iFruit stayed open. This sends no wake command. A missing prompt, lost focus or expired heartbeat alone never restarts video. Tap the wallpaper to resume manually.

For [timed requests](VISE.md#standby-requests), `phone_offer` contains `id`, `revision`, `app`, `name`, `body`, `seconds` and `remaining_ms`. The seconds come from the mod. The shorter lifetime in milliseconds limits how long to display a card without an update. Send `{"t":"phone_offer","offer_id":14,"revision":3,"action":"later"}` on the same authenticated socket, using the current offer ID and revision. Valid actions are `accept`, `later` and `decline`. Clear the buttons on expiry, withdrawal, a call or disconnect. Never retry a tap on another card.

## Third-party phone apps

| How the app draws | What reaches the companion | Controls |
| --- | --- | --- |
| Native handset | The normal 512×1024 phone UI | Normal touch and phone controls |
| Upright PengVIn folder grid | The visible icons and settings gear with the updated helper | Tap enabled icons or the gear. Use directional controls in editors and settings |
| [Registered app with a tap handler](sdk/REGISTERED.md) | The app’s own page with the updated helper | Direct taps in the app’s orientation, swipes, Select and Back |
| Other PengVIn phone API apps | Final pixels after painting with the optional renderer helper | Directions, Select and Back go directly to the app after a matching full-screen paint |
| Full-screen paint with no registered app | Composed image with the helper | View only |
| VISE Apps, ViceGarage, Boat Hoes, The Contractor or a [participating VISE app](VISE.md) | The attached render target scaled to the companion canvas | Tap visible items, swipe, Select and Back while the active page confirms ownership |
| Other separate render targets attached to the handheld phone | A matching render target scaled to the companion canvas | View only |
| PengVIn texture layer with one full 512×1024 region | The submitted page from the matching screen with the updated renderer helper | View only unless the app also supplies matching controls |
| [Opt-in Linux phone layer](sdk/README.md) | The active app’s own 512×1024 frame | Scoped taps, swipes, Back and Select through its own menu |
| Other native overlay reported by the supported VISE folder without a separate display | Capture pauses while it covers the grid | Use in-game controls |

Use in-game controls for view-only apps. Closing a custom page restores native touch. The companion drops queued input as the owner changes. It does not register a phone tile or install a global keyboard provider. The status API reports `view_only`, `touch`, `menu_touch` and `managed_app` separately.

### Typing in registered apps

When **Type** appears, tap anywhere on the phone picture or tap **Type** to open the Android keyboard. This tap stays on Android. **Insert** adds up to 64 characters on one line. Check the result in the app before using **Confirm**. **Back** asks the app to leave the field. Closing the controls discards the unsent draft. Dismiss the keyboard to see Setup and the stream settings again.

PengTube 1.1.0 starts with a search already in the box. To replace it, select the box, tap it again when **Type** appears and choose **Clear search** before entering your draft. The keyboard stays open after **Clear search** and **Insert**. Check the search box above the keyboard before tapping **Confirm**. **Back** restores the previous search until you confirm.

This requires the v6 post-paint helper. A registered app must own the visible page, hold exclusive keyboard focus, request typed input and handle phone buttons. Pages that supply a separate touch layout keep their own controls. The app receives text through its own `drain_typed` call. The helper never types into the desktop, changes the clipboard or sends simulated game keys. Local typing takes priority.

While `text_input` is true, `view_only` stays true for ordinary gestures. Use the authenticated WebSocket only after presenting the matching frame. For example, send `{"t":"phone_text","route_id":71,"action":"insert","text":"café"}` with the current route ID. Send `accept` or `back` without a `text` property. Never replay edits on reconnect or after a change of focus.

Only offer `clear` when the same status also reports `text_clear`. The helper sends PengTube's documented Ctrl+Backspace directly to its own keyboard callback. It skips the command on local keyboard activity, shortcut capture or focus loss. Other apps and versions keep ordinary insertion because the meaning of that shortcut varies.

With phone sounds enabled, **Confirm** and **Back** click when the field returns promptly to the same app. Typing, clearing and inserting a draft add no companion sounds.

When a registered phone app turns sideways or the phone displays a wide attached render target, status reports `landscape: true`. The wire image remains 512×1024, with the page packed clockwise. On a landscape display, rotate the image 90 degrees counterclockwise and map a touch at normalized display coordinates `(u, v)` to `(1 - v, u)` within the stream. Send directional buttons in the app's own orientation. Use the flag only with the corresponding frame route. A rotation in the game changes that route.

On the upright PengVIn home screen, swipe up to reveal the next row or down to go back. You can also use the arrows below the grid. Tap an icon to open it.

For PengVIn apps with `managed_app` set and VISE menus with `tap_select` set, swipe to move the highlight and tap anywhere to select it. Back returns one level. The companion hides unsupported buttons.

Apps, TRAP and multi-tab ViceGarage lists use [page swipes](VISE.md#swiping-between-pages). Swipe left to advance one page or right to go back. The page changes on release. Returning to the starting point cancels the swipe. Single-tab ViceGarage lists and detail sliders keep horizontal adjustments.

If reloading a VISE script removes the shared UI Kit texture, the supported Apps folder tries to restore its labels and background. A tap that encounters the missing texture is discarded. Back stays available while the folder retries. Once the labels return, tap again.

In ViceGarage, The Contractor, TRAP, Boat Hoes and Trailer Hoes, a vertical swipe moves up to five rows on release and stops at the ends of the list. Slide back to your starting point to cancel. Wait for the new highlight before using Select. [Menus with row swipes](VISE.md#scrolling-a-list) require the current `route_id` for input.

When status reports `scoped_input`, copy its numeric `route_id` into every button, sequence and touch request over HTTP or WebSocket. Keep the original ID for the entire gesture, including release or cancellation. Discard pending gestures when the ID changes. A stale request returns `stale_route`. A late cancellation succeeds without affecting the new screen. Managed apps require the ID even on older hosts. Other menus still accept clients that omit the ID, with less protection against delayed requests.

Always finish a WebSocket contact with a lift or cancellation. If the active menu briefly stops accepting touches, the host can ignore the rest of that contact even after the page resumes. This prevents a swipe from selecting the row under the fingertip on release.

When status also reports `frame_routes`, each JPEG starts with SOI followed by an APP15 segment (`FF D8 FF EF 00 10`, ASCII `IFRT1:`, then eight uppercase hexadecimal digits for the nonzero 32-bit route ID). Relays should preserve the JPEG bytes. Wait until the displayed picture and status have the same ID before enabling controls. If either changes first, drop unfinished gestures and wait for the other. A missing tag or lost video connection disables controls until a matching picture arrives. Older hosts omit the capability or report `false`.

When `back_only` is true, the only available command is a single Back (`B`) with the current `route_id`. ViceGarage and Boat Hoes use this during startup. The Contractor can offer Back after drawing the first part of the new menu. Row taps and navigation wait until the whole menu is drawn. The completed page has its own ID, so a late Back cannot reach it.

In The Contractor’s Controls menu, `key_capture` together with `back_only` means Back cancels the pending assignment. Android shows **Back to cancel**. The game handles all physical binding input. The companion never sends key codes to the binding editor.

On title 1.0.2.1, remote wake checks the active phone binding and game permissions. It works on foot and in the driver's seat. Pause menus, loading, conflicting scripted input and unreadable controls block wake. If a game update changes the control layout, open the handset in-game until the new layout is supported.

The built-in VISE adapters recognize the exact scripts from VISE 0.9.7-pengvin.12 and 0.9.10, ViceGarage 0.4.5-pengvin.2, ViceGarage Boats 0.1.4-pengvin.2, ViceGarage Pics 0.3.2-pengvin.1, The Contractor 2.0.0-beta.9.1-pengvin.4 and Help Me 1.1.0-pengvin.1. The garage add-ons share one menu. Boat Hoes also has its own delivery tile. Help Me keeps native touch and receives a Back notification to release its 911 screen.

The same version checks apply to these additional menus.

| Mod | Phone controls |
| --- | --- |
| Palmshift 2.0.0-beta.1 | Tap vehicle cards, category arrows, filters, the search keyboard and menu buttons. Swipe between pages. |
| VI-Stance 0.8.7 | Tap controls and swipe to adjust. Tap a preset to apply it or hold for at least 0.8 seconds to save. |
| Trailer Hoes 0.5.1 | Tap rows, scroll lists and use Back. |
| VICEHUSTLING 1.7.1-pengvin.1 | Tap TRAP tabs and rows or swipe between sections. Let each page finish drawing before selecting. Reply to timed TRAP requests directly from standby. |
| FruitBridge 0.2.2 | Navigate the launcher. External providers handle their own input. |
| Real Garages VI 0.17.2-pengvin.1 | In stock Sunshine, swipe to change the highlight and tap to select it. The [separate touch build](sdk/README.md#sunshine) lets you tap visible rows and buttons directly. |
| ViceNet 2.2.3-pengvin.1 | The [optional touch build](sdk/README.md#vicenet) lets you tap an existing conversation, scroll and go back. Editing and sending stay with ViceNet’s physical controls. |

With VICEHUSTLING present, Palmshift Search skips its `[` shortcut because VICEHUSTLING interprets a read of that key as a request to block game controls. Type normally, tap a letter, or use controller X. Palmshift alone keeps its original shortcut.

At startup the companion registers temporary copies of matching enabled scripts through VISE. Installed mod files stay intact. VISE runs the copies in its normal staging directory, so edits to the adapted originals during play require a restart. Changed scripts without their own input support fall back to view only. To skip the built-in adapters for live script development, create an empty `disable-vise-adapters` file next to `companion.json` and restart. Remove the file and restart to enable them again.

The direct attachment observer checks the phone entity, slot zero and the stock target reported by the HUD. It watches the attached dimensions while a viewer is present. Screens identifies images by size, so a unique size and a draw while observed are needed. The companion withholds ambiguous, oversized (above 4096 per side) or native-sized overrides. It can reuse the last captured image when reconnecting to the same allocation. Unrelated UI drawn only to the desktop and custom renderers outside these paths can be invisible. On an unpatched host, native and direct attachment capture remain available. A registered app awaiting a composed picture blocks input to the grid underneath.

PandaMart and Pandakea use a separate texture layer. With the updated renderer helper the original apps can show their pages on Android. Use the game controls to navigate them. The [local builder](sdk/README.md#pandamart-and-pandakea) adds touch controls to a separate build of PandaMart 7.0.1. In this build a phone tap on **The full list** opens an index of the shop’s listings. The physical controller still opens the original desktop panel. The folder adapter blocks the grid while VISE reports a native overlay. A mod drawing outside all observed paths without reporting ownership cannot be detected reliably.

The texture reader checks for a single complete layer submitted to the observed phone screen. It skips icons, banners and partial updates. If another layer competes with a full page, or a provider supplies a different picture, controls stay disabled. For an unreadable page Android shows “Use the in-game phone” and waits for the next readable picture. Closing the page in the game restores the native controls.

### Registered app controls

With the v5 post-paint helper, registered apps that own the displayed phone screen can also receive the following commands through their existing PengVIn callbacks. The Android controls sheet checks the `app_controls` bitmask in status. A missing or zero value means that no extra controls are available. An app can leave individual actions unused even when its SDK installs a callback.

| Bit value | Single-button commands | App receives |
| --- | --- | --- |
| 1 | `APP_FIRST`, `APP_SECOND` | X or Y through `on_press` |
| 2 | `APP_WHEEL_UP`, `APP_WHEEL_DOWN` | One positive or negative notch through `on_wheel` |
| 4 | `APP_PORTRAIT`, `APP_LANDSCAPE` | A new orientation through `on_rotated` for an app that declares `ROTATES` |

Send a single `input` request over WebSocket or HTTP with the displayed frame’s `route_id` and the command in `btn`. Commands in a sequence are rejected. Orientation requests specify the desired orientation, so a second request cannot toggle it back. Wait for the new frame before sending further input. App actions bypass the game's key queue and do not change the home screen's rotation preference. The helper checks ownership and local input again on the script thread before dispatch.

## Loading and reconnects

While the title loads, the bundled relay sends a keepalive every second until the first phone frame arrives. This keeps Android from timing out and reconnecting mid-wake. Once streaming starts, the app can still detect a stalled stream. Install Android updates over the existing app to keep your pairing.

Keep pairing credentials private. With write access to `/dev/uinput`, anyone with those credentials can control the virtual mouse while the title has focus and the phone camera is active.

## Pair with Android v0.6.0

1. Enable the mod and start the game. Keep the package’s `network = true` declaration.
2. Scan the QR in the PC browser, or open [desktop setup](http://127.0.0.1:18767/) while playing to get a new one. Verify the displayed network.
3. Download the signed APK if needed and confirm installation on Android. Return to the scanned page, select **Open & pair**, then confirm the address in the app. Alternatively, choose **Use the web companion**.
4. Focus the game. The relay restarts with it. Codes expire after five minutes or one use.

A fresh QR replaces the previous one. Never share screenshots containing a live code. For a specific adapter set `IFRUIT_ADDRESS` to its private IPv4 address. To suppress browser launch set `IFRUIT_NO_BROWSER=1`. To use your own service exclusively set `IFRUIT_AUTO_RELAY=0`.

## What's new in v0.3.1

- Interrupted drags release their input when a client disconnects. A failed wake no longer closes a later phone session.
- The relay and companion handle stalled connections and WebSocket reconnects more reliably.
- Android keeps the native display proportions and ignores touches in the decorative margins.

## What's new in v0.3.0

- **Zero-dependency RFC 6455 WebSocket (`/api/ws`):** fire-and-forget `touch`, `look`, `camera`, `input`, `seq`, `config`, `unlock`, `lock`, `resync` and `ping`→`pong` messages plus instant server-pushed `status` snapshots — no HTTP round-trip per finger move or gyro sample. Browser handshakes must match `Origin`/`Host` (native clients without an `Origin` header pass), RSV bits are rejected, control frames are capped at 125 bytes and frame decoding reuses one buffer.
- **Live FPS and JPEG quality config (`/api/config`, or `config` over WebSocket):** `fps` `10–60` and `quality` `35–90` update capture pacing and quantization tables without restarting the game, on both PengVIn and the Vodka standalone runtime. Status now reports `ws`, `config`, `header_auth`, `stream_fps` and `jpeg_quality`.
- **Header authentication:** requests accept `Authorization: Bearer <token>:<pin>` or `X-iFruit-Token` + `X-iFruit-Pin` alongside the legacy `?t=<token>&pin=<pin>` query parameters. The Android app and relay now use headers by default.
- **Lower input latency (shared `phone_touch.rs`):** positional touch, swipes, scrolling and action draining now run directly inside the title's UI update hook (`before_update`) for PengVIn — matching Vodka — instead of waiting on a script-thread round-trip; taps, Snapmatic likes, sideways swipes and arrow fallbacks drain on the same tick, and quick flicks keep their initial velocity.
- **Faster phone camera and encoding:** `frame_interval_ms()` paces capture from the live FPS setting (8 ms window at 60 FPS) for both the phone screen and the camera viewfinder (previously a fixed 20 FPS camera cap); viewfinder composition uses fixed-point bilinear scaling with only the dark panel filled; TurboJPEG uses `4:2:0` + `FASTDCT`.
- **Maintainability:** `ws.rs` is shared between the PengVIn mod and the Vodka standalone runtime; the Vodka renderer module moved out of `vodka-phone-companion.patch` into `vodka/standalone/phone_companion.rs` (the patch is now minimal upstream wiring); `scripts/check.sh [--vodka <path>]` and `scripts/sync-relay.sh` check the whole tree (relay sync, `cargo fmt`, PengVIn tests with `-D warnings`, relay tests, Android JVM tests, optional Vodka patch + `cargo xwin check`).
- **Android companion app `0.3.0`** (`versionCode 5`): pure-Java WebSocket client with HTTP fallback, viewfinder touch-drag aiming plus two-finger pinch zoom and `−`/`+` buttons, live FPS (`60/30/15`) and JPEG quality (`Low 45 / Bal 62 / High 82`) presets, `ifruit://pair` deep-link prefill, pure-Java JPEG SOF dimension parsing (one native decode per frame), 500 ms live polling (2 s heartbeat while WebSocket is open), immediate tap release and TLS teardown fixes.
- **Host relay:** tunnels `/api/ws`, serves the built-in **Universal Web Companion** at `GET /` (CSP, `#t=&pin=` fragment pairing, live MJPEG + WebSocket, touch/scroll, viewfinder drag/pinch/gyro, FPS/quality presets), prints terminal QR codes with `--show-qr` (`--qr-android` optional), retries `GET /stream` and `GET /api/ws` once when a reused upstream keep-alive socket closes early, and cancels legacy Vodka stows on `/api/touch` too.

## What's new in v0.2.9

- **Scoped `/dev/uinput` virtual mouse control:** `/api/look` and `/api/camera` mouse actions (`take`, `zoom_in`, `zoom_out`) now require the title to be ready, the title window to be focused (and focus not held), and the phone camera viewfinder to be active — returning `409 Conflict` (`camera_inactive`) or `503 Service Unavailable` (`loading` / `unfocused` / `uinput_unavailable`) otherwise. State is rechecked immediately before emitting to `/dev/uinput`, and queued events are cleared on focus or camera loss.
- **Non-blocking camera mouse worker:** moved `/dev/uinput` open (350 ms registration wait) and 70 ms shutter holds onto a single lazily-started `ifruit-uinput` worker thread (always releasing `BTN_LEFT` on focus loss or shutdown).
- **Release build hardening:** `/api/camera?action=key&vk=...` is now gated behind `#[cfg(debug_assertions)]` (rejected with `400 Bad Request` in release builds).
- **Hook safety & shutdown:** wrapped `before_phone_switch`, `read_screen`, and all six phone-touch callbacks in `catch_unwind`; added a shared `HOOK_GATE` so a partial touch-hook stage stays completely inert and `shutdown()` disarms touch hooks cleanly; verified the offset target prologue at `FWUI_CTRL_SET_TARGET + len`.
- **Off-thread Gallery & viewfinder work:** moved Gallery directory scanning, JPEG decoding/resizing, and camera viewfinder frame scaling onto the `ifruit-jpeg` encoder thread; fixed `saves_dir()` to prefer `XDG_DATA_HOME` over `~/.local/share`.
- **Toolchain & docs:** added `rust-toolchain.toml` (`1.100.1`), fixed the Live Settings table default stream FPS (`30` → `60`), and added `jf-pc-native-controls` attribution below.

## What's new in v0.2.8

- Quick swipes preserve the initial press and final movement between game ticks. Lists respond on the first drag step. Closing the phone cancels pending Snapmatic actions.
- The encoder reads RGBA directly through the optional system library `libturbojpeg.so.0`. The Rust JPEG encoder remains available automatically. Check the mod log for the chosen backend.
- Camera exit can return from a real first-person view even when the state already reports stowed. The mod ignores a stale cell camera flag after exit. A wake during stow waits for the hand animation to finish (up to 1.1 s). If the game ignores the wake, the mod retries once after 1.2 s while the viewer is still connected and the phone remained hidden.
- The companion APK coalesces movements within one gesture and sends the lift even when a move was delayed. The Android app version remains `0.3.0-dev`.

## PengVIn renderer patch

BuckMe, News stories and Snapmatic comments draw a second pass with depth/stencil bound. Stock PengVIn skips that pass. The included [patch](pengvin-0.3.1-phone.patch) defers capture until the completed page when the same watched 512×1024 colour target continues with depth/stencil. It preserves the original capture interval and uses the existing Screens ABI.

The separate [post-paint patch](pengvin-post-paint.patch) adds an opt-in read of the finished frame. Existing screen watchers still receive their original pre-paint image. Only the active app on the observed screen can receive a companion press through this extension. For upright folders and registered touch apps, the latest extension carries the layout ID with each frame. The host rejects touches after a layout change, while another input is pending, or when multiple paints compete. Older helpers still support their original controls. The helper applies compatible patches to a separate local build. No game executable is distributed.

Some PengVIn builds switch to first person automatically when the character takes out the phone on foot. The separate [phone view patch](pengvin-phone-view.patch) lets the companion skip that switch when **Keep 3rd-person camera on phone** is enabled and a viewer is connected. Connect before opening the phone. The request ends if the last viewer disconnects, the game loses focus, or the camera app takes over. It leaves an existing first-person view alone. If the patch does not fit your version, the helper can still install the other compatible patches.

### Automatic updates on Linux

Install this mod under `PengVIn/mods/ifruit-companion`, enable it in the launcher, and close the launcher. Use your normal user account with Python 3.11+, Git, GNU coreutils, systemd user services and the same Rust build environment used to install PengVIn.

```sh
helper="${XDG_DATA_HOME:-$HOME/.local/share}/PengVIn/mods/ifruit-companion/renderer.py"
python3 "$helper" install
```

The first build can take several minutes. The helper checks at login, when the launcher switches versions and when the mod settings change. It waits for the launcher's update lock, checks the installed source revision and applies the patch to a private copy. It releases the lock during compilation and checks the active revision again before switching. If the launcher has pruned the original build, uninstall removes the watcher and leaves the current renderer in place until the next launcher update. It preserves the channel and original version, checks the new executable with `--version`, then switches `current` atomically. It reuses a matching local build when possible. An update that changes the renderer may need a revised patch. If the patch or build fails, the new stock installation stays active.

**Restart the launcher after activation.** The helper leaves running games alone. Check progress, retry a failed build or remove the watcher with the following commands.

```sh
systemctl --user is-active ifruit-pengvin-renderer.path
journalctl --user -u ifruit-pengvin-renderer.service -n 30
python3 "$helper" sync
# Before removing the mod, restore the matching stock version and remove both units.
python3 "$helper" uninstall
```

Disabling the mod in launcher settings also selects the original version if the helper managed the active build. The launcher owns version cleanup. Keep the helper and patch together when updating the mod.

Stopping the service cancels its private compiler group and removes the temporary build. After a crash, the next sync or uninstall removes abandoned build workspaces from `.ifruit-builds`. Uninstall also removes the directory when empty. A separate lock protects an active build while PengVIn updates.

### Manual builds

For a custom layout or a system without systemd, use a separate checkout matching your installed PengVIn. The page patch supports 0.3.1 (`2aba0df3a036`) and 0.3.2 (`e83ca8f484ed`). The post-paint patch targets 0.3.3 main (`868b0c824a88`). All three patches also apply together on `96397a9f6cb8` and `2a07e65b9b35`. Earlier 0.3.2 builds such as `d3d6687c` support only the page patch. Run these commands from that checkout with the path to the extracted mod package.

```sh
mod=/path/to/ifruit-companion
for patch in "$mod/pengvin-0.3.1-phone.patch" "$mod/pengvin-post-paint.patch" "$mod/pengvin-phone-view.patch"; do
    git apply --check "$patch" && git apply "$patch"
done
cargo build --locked --profile quick -p pengvin
target/quick/pengvin run
```

After updating a manual build, check a News story and the BuckMe account card. An APK update alone cannot recover a missing drawing pass.

## What's new in v0.2.7

- **Snapmatic: tap the heart to like a post.** The heart is not a focusable widget in the game
  (no controller, the game's own selectable check is false for it), so the touch layer now
  recognises a tap on a post's heart icon (19–50, 819–854 from the card's top left) and instead
  of Accept sends the game's Post options key (F, `0x46`) — that menu opens with **Like**
  focused — waits, Accepts, and sends Back to close the menu. Liking toggles (Like/Unlike).
  Tapping anywhere else on a post still sends Accept (View comments).
  E2E: `snapmatic-like` check (heart dark pixels double).

## What's new in v0.2.6

- **Companion stream FPS default is now 60** (was 30): the phone screen is read every 16 ms instead of
  33 ms. Measured in-game while scrolling Snapmatic: ~33 frames/s delivered (the title's phone screen
  itself redraws at about 30 Hz), so the capture cap no longer adds to latency; make it 30 again in
  PengVIn → Mods → iFruit Companion if you prefer less CPU.

## What's new in v0.2.5

- **Gallery photo browser**: the title's Gallery app has one placeholder card, so the mod now
  browses every photo the phone camera has taken (the `GA8…` records beside the save, newest
  first): **tap the card** to open the photo full screen (tap again to go back) and **swipe left /
  right** for the next / previous photo. The Gallery screen's touches go to that browser instead
  of the widget touch layer; the in-game 3D phone and the companion stream both show the photo
  you are on. New photos appear on their own.
- **Gyro aiming sensitivity**: default is now **×2** the old 1:1 mapping, and a gear button
  (**⚙ 2.0×**) on the camera bar opens a slider (0.50×–5.00×, saved in the app's preferences).
- **No more slip into the title's own phone close-up**: opening the phone is kept in 3rd person
  for 4 s after the last `/stream` viewer was seen, so a stream reconnecting (or an idle/closed
  stream) no longer turns the open into the title's first-person phone view (`state -1`), which
  used to lose the companion's touch layer and stream.
- **Back swipe note**: the left-edge swipe sends one Back (Esc) in the phone's touch mode.
- **E2E test**: stepping out of the vehicle the save starts in uses **Triangle** (RICO binds
  `PAD_TRIANGLE = E`, pressed as `KEY_E` on a uinput keyboard) — the phone Camera app is
  "Unavailable" while seated in a vehicle. `--no-device`, `--no-launch`, `--keep-open` and
  `--frames DIR` unchanged.

## What's new in v0.2.4

- **Phone camera viewfinder on the companion**: opening the Camera app or a selfie reply switches the game to its square viewfinder instead of drawing the phone screen. The mod now streams the centre square of the game frame (top half of the 512×1024 stream) while the phone state is 13 (rear camera) or 14 (selfie), reports `"camera": true` / `"mode": "camera"` in `/api/status`, and stops sending phone touches. The Android app shows its own camera bar — **Photo**, **Selfie**, **Light**, **Gyro on/off**, **Exit** — and aims by phone gyro: rotation deltas go to `POST /api/look?dx=&dy=` and drive a uinput virtual mouse on the host (the title's camera look). `POST /api/camera?action=` handles `take`, `zoom_in`, `zoom_out`, `selfie`, `light`, `exit`.
- **Back swipe fixed**: in touch mode a left-edge swipe is recognised again (sent as one `Esc`; on Android gesture navigation the system's own back gesture is used without double-firing), and the two-finger tap is measured from the second finger so it no longer depends on how the gesture starts.
- **Gallery photo card**: the title's Gallery app draws its card with a blank grey placeholder even though the phone camera's `GA8…` photo records exist. The mod paints the newest photo over that box while the placeholder is on screen (both the in-game phone picture and the streamed frames).
- New relay allow-list entries: `/api/look`, `/api/camera`. Re-run `install-relay.sh` (or copy `relay/ifruit-relay.py` to `~/.local/libexec/`) and restart `ifruit-companion.service` when updating the mod.

## What's new in v0.2.3

- **No first-person flash when opening or stowing the phone**: the phone's own call of the title's view-switch fade is skipped while the companion keeps the camera in third person — the screen no longer dips to black as the phone comes out.
- **Real positional touch** (`POST /api/touch?x=&y=&down=1|0`): the Android app sends the finger's normalized position on the 512×1024 phone screen. The mod moves the phone's own widget focus to whatever is under the finger and taps it, so app icons, list rows and WhatUp reply buttons (e.g. **Check In**) can be tapped directly; press-and-drag scrolls lists. `/api/status` now reports `"touch": true`; the relay forwards `/api/touch`.
- `/api/touch` requires the updated Android app (the app falls back to the old d-pad gesture path on Vodka or builds without the touch layer).

## What's new in v0.2.2

- **Hardened host relay**: bounded `close_writer()` (2 s `wait_closed()` + `transport.abort()`), keep-alive connections close after a forwarded `401`/`403`, chunk framing/extensions/trailers count toward the 64 KiB body limit, and upstream retries are `GET`-only (`POST` is never replayed).
- **3rd-person phone camera mode with stow latch** (live toggle in **Pause → Settings → PengVIn → Mods**): keeps the camera in crisp unblurred third person when opening, using, or stowing the phone — disconnecting `/stream` no longer snaps back to 1st person.
- **RICO key bindings fixed**: `B` = `Esc` (`0x1B`), `X` = `F`, `Y` = `Space`, `LB` = `Q`, `RB` = `E`.
- **Server-side multi-level stow**: `POST /api/lock` returns `{"ok":true,"stowing":true}` and backs out nested apps guarded by `state >= 0` (ignoring stale `mode=1`) so `Esc` never triggers the Pause menu.
- **30 FPS zero-allocation capture + batched input queue** (`POST /api/input/seq`).
- **Self-contained package**: bundles `relay/ifruit-relay.py` (latest-frame-wins MJPEG pump) and `relay/install-relay.sh`.

Looking to help make this better? Contributions, mission/chat testing, and bug reports are very welcome on [GitHub](https://github.com/iggut/gta6-ifruit-companion).

## How it works

The title stays inside PengVIn's network namespace. This mod listens only on a private Unix socket:

```text
$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock  (mode 0600)
```

The native relay listens on the selected private IP (default port `8768`) and forwards the companion API to `pengvin.sock`. It serves the web companion and signed APK locally.

## Pairing credentials

On first load, if no pairing file exists yet, the mod automatically generates one with restrictive permissions (`0600`) at:

```text
<mods-folder>/.pengvin/data/ifruit-companion/companion.json
```

Format:

```json
{
  "token": "<16+ hex characters>",
  "pin": "<4-digit PIN>"
}
```

If you also use Vodka / FruitBowl, copy the same `token` and `pin` between Vodka's `ifruit_companion.json` and PengVIn's `companion.json` so your phone stays paired to one address and one set of credentials.

Never share `companion.json` publicly.

## Optional Python service

For a separately managed service, run the bundled installer script:

```sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Then pair the Android app to `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768` using the `token` and `pin` from `companion.json`.

> Security note: The app sends the token and PIN in headers. HTTP is unencrypted, and legacy query strings can also expose credentials in logs. Prefer binding the relay to a Tailscale IP or private interface and avoid `0.0.0.0` on untrusted networks. While the in-game phone camera is open and the title window is focused, pairing credentials can also drive the virtual `/dev/uinput` camera mouse (`look`, shutter, zoom).

## Live Settings (**Pause → Settings → PengVIn → Mods**)

| Setting | Default | Range | Effect |
|---|---|---|---|
| Keep 3rd-person camera on phone | `true` | on/off | Suppresses 1st-person zoom when companion is connected |
| Companion stream FPS | `60` | `10–60` | Screen capture cadence |
| Companion JPEG quality | `62` | `35–90` | Quality vs Wi-Fi/Tailscale bandwidth |

## Supported input endpoints & buttons

- `POST /api/input?btn=<B>&ms=<ms>&replace=<0|1>`
- `POST /api/input/seq?keys=<B1,B2,...>&ms=<ms>&replace=<0|1>` (max 16 keys)
- `POST /api/touch?x=<0..1>&y=<0..1>&down=<0|1>` (presence of the positional touch layer on PengVIn)
- `POST /api/look?dx=<counts>&dy=<counts>` (gyro aiming while the camera viewfinder is up)
- `POST /api/camera?action=<take|zoom_in|zoom_out|selfie|light|exit>` (camera bar buttons)
- Valid buttons: `A`, `B`, `X`, `Y`, `UP`, `DOWN`, `LEFT`, `RIGHT`, `LB`, `RB`.
- Other endpoints: `GET /api/status` (fields include `viewer`: a `/stream` reader is attached), `GET /stream` (multipart MJPEG), `POST /api/unlock`, `POST /api/lock`, `POST /api/resync`.

## Automated end-to-end test

`tests/e2e.py` runs the whole check by itself: it launches the title when none is running, presses
Enter at the title screen's PLAYER prompt until the game loads into the world, then drives the phone
through the API and checks status + streamed frames.

```sh
python3 tests/e2e.py                # leaves the phone stowed at the end; frames in $TMPDIR/ifruit-e2e-frames
python3 tests/e2e.py --pages        # also check all three depth-clipped pages (Pillow required)
python3 tests/e2e.py --phone-view   # verify a third-person pickup on foot with the helper enabled
python3 tests/e2e.py --keep-open    # leave the phone open
python3 tests/e2e.py --no-device    # skip the adb left-edge back swipe check
```

Steps: title loads (`game_hooked`), `/api/status` fields, the character steps out of the vehicle the
save starts in, `UP` opens the phone with a 512×1024 frame, Camera app (icon tap → `camera: true`,
viewfinder frame, selfie, exit), Gallery app card shows the newest photo, Snapmatic heart tap likes
the first post (Post options → Like → Back; heart dark pixels double), the Fold7 left-edge swipe
sends one Back, and `/api/lock` stows the phone. The phone must be unlocked and paired. The harness checks the foreground window and live screen bounds before injecting a swipe. ADB input targets the built-in display. The harness uses the local relay or this PC’s Tailscale address. Set `IFRUIT_RELAY_URL` to override the base URL.

The check drives a live game, takes a photo, and toggles a Snapmatic Like. It leaves the game running. Exit code 0 means every executed check passed. Review skipped checks separately.

Notes for anyone scripting the title:

- Press **Enter/A** at the title screen with a real key event: a virtual keyboard on `/dev/uinput`
  (`KEY_ENTER` = 28, also `KEY_A`). `wtype -k Return` arrives at the title as `VK 0x1b` (Esc/Back),
  which backs out instead of loading the game.
- The save loads with the character in a vehicle (Rico's input context turns to
  `vehicle veh=true`), and the phone's **Camera app says "Unavailable"** while in a vehicle. Step
  out with `KEY_E` (18) on the uinput keyboard (`INPUT_VEH_EXIT = E` in the RICO binds); the mod's
  injected `/api/input?btn=RB` (E) did not trigger it.
- For a hidden phone, wait for `game_hooked` before requesting a wake. The mod checks the
  loading screen, fade, the character’s permission to use the phone and whether a previous
  phone task is still finishing. A character can exist long before phone input works. In a
  scripted idle pose, resume play with the normal game controls. Android can stay open.
- Send a single conditional `POST /api/unlock`. A 503 means the request was rejected.
  Wait for readiness and focus before trying again. A rapid reopen can briefly report
  phone state `-1` while the home grid is still live. The mod checks the phone task and
  the Reminders prompt before treating that grid as interactive.
- The phone opens in 3rd person only while a `/stream` viewer is attached (connect the stream
  before sending `UP`).

## Credits & License

- Licensed under the **GNU General Public License v3.0 or later** (`LICENSE`).
- Positional phone touch (`src/phone_touch.rs`) was ported to PengVIn's native mod ABI from **`jf-pc-native-controls`** by **`jfmmm`** (GPL-3.0-or-later, `crates/larp-hle/src/mouselook/phone.rs`, commit `d0c78797`).
- Vendors the `pengvin-mod` ABI crate from **PengVIn** revision `96397a9f6cb8` (GPL-3.0-or-later).
