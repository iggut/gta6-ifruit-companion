# Vodka FruitBowl capture bridge — notes

## What the patch does (`vodka-phone-companion.patch`, diff vs larp `v0.9.0-rc.2`, commit `1066fa2b1815`)

- `crates/larp-gpu/src/phone_companion.rs` (new): shared-memory frame bridge
  (`Local\iFruitCompanionFrame`, 16×u32 header: `magic 0x49465231, pad, seq, asi_clients,
  asi_unlocked, asi_viewfinder, phone_visible, width, height, jpeg_len, …`) plus hooks in
  `crates/larp-gpu/src/{lib,draw,host}.rs`. The bridge collects render-target candidates,
  recognises the portrait phone RT (512×1024), reads it back, encodes a JPEG and publishes it
  for the VISE plugin (`ifruit-companion.asi`) to serve on `:8765` `/stream`.
- **Fix vs the shipped FruitBowl bridge — escaped candidates**: `on_present` used to take
  `CANDIDATES` at the top of the function and then hit the capture throttle and return,
  discarding the render-target candidate on throttled frames (a phone screen drawn once could
  be lost forever). Candidates are now taken only after the throttle check, on a frame that is
  actually captured.
- **Fix — frame generation gating**: with DLSS/FSR FG active `Host::present` hand off to
  `dlssfg::present` and return before the present path the bridge hooks, so capture never saw
  the phone. `host.rs` now has
  `let dlssfg_presented = !xefg && !crate::phone_companion::is_capturing() && crate::dlssfg::present(...)`
  — FG is suspended while a companion client is capturing (the phone UI is static, so no
  visible loss) and resumes when capture stops.
- **Capture pacing**: `LARP_PHONE_FPS` (1–60, default 30) sets the cap in
  `capture_interval_ms()`. Lower it in `protonExtraEnv` for slow connections.
- **Camera viewfinder**: When FruitBowl requests the live viewfinder and the portrait
  target disappears, the bridge continues streaming the camera preview. After a viewer
  disconnects the third-person plugin allows up to 2.5 seconds for stow. If the game
  reports that the phone has closed, the remaining delay becomes 450 ms.
- **Diagnostics** kept in this build: capture-state changes
  (`capture state capturing=… candidates=… asi_clients=…`), RT bindings
  (`RT bound w=… h=… format=… score=…`), `portrait RT matched`, `first JPEG published len=…`,
  and SDL virtual-pad button changes (`host pads: virtual pad changed slot=0 buttons=… down=…`).
  Strip these if you want a quiet build.

## Build recipe (Linux, cargo-xwin → x86_64-pc-windows-msvc)

```
RUSTFLAGS='-C target-cpu=x86-64-v3' \
DXC=/path/to/dxc/bin/dxc \
CARGO_TARGET_DIR=/path/to/target-v3 \
cargo xwin build --release --locked --target x86_64-pc-windows-msvc --bin vodka
```

- `-C target-cpu=x86-64-v3` matches `scripts/build-release.ps1` and **matters**: the same
  source built without it crashed with an amdgpu GPU page fault / `device removed:
  0x887A0005` ~50–70 s after launch, while the stock `vodka.exe` and the v3 build were stable
  in every run on RX 7900 XTX / RADV.
- Install the result as `app/vodka-fruitbowl.exe`; leave stock `app/vodka.exe` alone.

## Earlier in-game observations (10 FPS override)

- With FG on (2×) and FSR upscaling, the normal settings: `./Play-Vodka.sh` (FruitBowl
  default) → in world, 36–39 fps. One `POST /api/unlock` → phone opens in ~0.3 s,
  `/api/status` `phone_visible=true mode=phone width=512 height=1024`, frames rising ~22/s at
  the default pacing (later capped to 10), log: `capture state capturing=1 candidates=3`,
  `portrait RT matched`, `first JPEG published len=14963`. No amdgpu page faults.
- `/api/input?btn=B` → status `app` changes (phone → home) and the virtual pad logs the
  XInput bits (`buttons=00000004 down=00001000` = A, `…08/2000` = B, `…40/0001` = D-pad Up,
  `…80/0002` = D-pad Down, `…200/0008` = D-pad Right).
- Android companion app against the live game through the shared host relay (`:8768` → Vodka
  `:8769`): stream 512×1024 at ~9–10 fps over Tailscale, touch press/release timing clean
  (150 ms spacing between D-pad steps), STOW blanks to the "phone stowed — tap OPEN" screen,
  tap on a home-grid icon walks the highlight and opens the app.

## Caveats

- `v0.9.0-rc.2` warns AMD Radeon support is experimental; always use the v3 build flag.
- `/api/unlock` is a no-op when the plugin session is already unlocked; `/api/input?btn=UP`
  always presses D-pad Up (toggles the phone). `/api/input` only accepts
  `A B X Y UP DOWN LEFT RIGHT LB RB` (R3/L3 rejected).
- `/api/lock` = one B press (from an app it backs out one level; from the home grid it
  stows the phone).
- `phone_visible` can stay stale-true in `/api/status` once capture stopped; capture only runs
  while the plugin has activity (`/stream` client or recent input call).
- `ifruit_companion.json` (in the prefix `AppData/Local/larp/`) holds the pairing token/PIN and
  HTTP port (`"port_http": 8769` when paired with the shared host relay / ViceLauncher);
  rotate via the in-game Companion app **Reset** or `POST /local/reset-token`. It is not stored
  in this repository.
- Do **not** set `LARP_NO_MODS=1` in `run-vicelauncher.cmd`; removing it allows native Vodka mods
  (e.g. GPS HUD, x3GPS) to load alongside FruitBowl and VISE.
- `vodka/launch/Play-Vodka.sh` and `run-vicelauncher.cmd` are reference copies from a Linux /
  Proton / ViceLauncher setup; paths and env vars are site-specific.
