# Vodka Setup Guide (FruitBowl + VISE + Capture Bridge)

Vodka uses a **patched executable** (`vodka-fruitbowl.exe`) paired with the **FruitBowl** payload and **VISE** script extender so the in-game `512×1024` portrait phone render target can be read back and streamed to your Android phone.

> **Important:** Stock `vodka.exe` does **not** include the `Local\iFruitCompanionFrame` shared-memory capture bridge. You must build `vodka-fruitbowl.exe` from Vodka/larp `v0.9.0-rc.2` with `vodka-phone-companion.patch` applied.

## 1. Prerequisites

- Working GTA VI Vodka installation (keep stock `vodka.exe` untouched).
- [FruitBowl](https://github.com/lethaltoast/FruitBowl) v1.1.0 payload copied into Vodka's `app/` directory:
  - `plugins/ifruit-companion.asi`
  - `scripts/fruitbowl.luau`
  - `scripts/fruitbowl_icons/*.png`
- VISE (`xinput1_4.dll`, `vise_core.dll`, `vise-bundle.json`, `ViceHook.dll`) in Vodka's `app/` directory.
- For third-person mode, build `vodka/ifruit-thirdperson/build.sh` with MinGW-w64 and copy the resulting `ifruit-thirdperson.asi` to `app/plugins/` alongside FruitBowl.
- Rust toolchain with `cargo-xwin` (for Linux → Windows cross-compilation) and `dxc`.

## 2. Build `vodka-fruitbowl.exe`

Get Vodka/larp source at tag **`v0.9.0-rc.2`** (commit `1066fa2b1815`), apply `vodka/vodka-phone-companion.patch`, and build with **`RUSTFLAGS='-C target-cpu=x86-64-v3'`**:

```sh
git apply /path/to/gta6-ifruit-companion/vodka/vodka-phone-companion.patch

RUSTFLAGS='-C target-cpu=x86-64-v3' \
DXC=/path/to/dxc/bin/dxc \
CARGO_TARGET_DIR=/path/to/target-v3 \
cargo xwin build --release --locked --target x86_64-pc-windows-msvc --bin vodka
```

> **Why `-C target-cpu=x86-64-v3` is mandatory:** Without it, the build crashed with an amdgpu page fault / `device removed: 0x887A0005` roughly 50–70 seconds after launch on RX 7900 XTX / RADV. The `x86-64-v3` build matches upstream `scripts/build-release.ps1` and runs cleanly.

Copy the compiled binary into Vodka's `app/` directory as `vodka-fruitbowl.exe`.

If an older build freezes when you enter Camera, rebuild the executable with the current patch. The bridge now honors FruitBowl's viewfinder request when the portrait render target disappears. The separate third-person plugin also releases the camera after a dropped viewer, even when the last visible flag is stale.

## 3. Port entry & native mods

See `vodka/launch/run-vicelauncher.cmd` and `vodka/launch/Play-Vodka.sh` for reference wrappers (Linux/Proton/ViceLauncher).

- Default runs launch `vodka-fruitbowl.exe` (`VODKA_FRUITBOWL=1`).
- Setting `VODKA_FRUITBOWL=0` (or passing `--stock` / `--vanilla` to `Play-Vodka.sh`) launches unmodded `vodka.exe`.
- Do **not** set `LARP_NO_MODS=1` — omitting it keeps native Vodka mods (such as GPS HUD and x3GPS) enabled alongside FruitBowl and VISE.

## 4. Proton / Wine DLL overrides (Linux)

VISE loads through `xinput1_4.dll`. Wine will only load it when `xinput1_4=n,b` is present in `WINEDLLOVERRIDES`.

**Critical:** **Prepend** `xinput1_4=n,b;` to the full Proton override list — never replace the list with just `xinput1_4=n,b`, or the game fails immediately with `D3D12CreateDevice failed 0x80070057`:

```text
WINEDLLOVERRIDES=xinput1_4=n,b;<full cached d3d12/dxgi/... list>;d3d12core=n
```

When using ViceLauncher, set this in `~/.local/share/ViceLauncher/settings.json` under `protonExtraEnv` and ensure `compatdata/.vicelauncher-prefix.json` carries the matching cached overrides.

## 5. Companion port & frame pacing

### Avoid the ViceLauncher MCP port collision (`:8765`)

If you run ViceLauncher (whose local MCP server occupies `127.0.0.1:8765`) and/or the shared host relay (`relay/ifruit-relay.py` on `:8768`), configure FruitBowl to listen on port **`8769`**:

- Edit `<prefix>/AppData/Local/larp/ifruit_companion.json` (see `vodka/ifruit_companion.json.example`) and set `"port_http": 8769`, **or** pass `LARP_PHONE_PORT=8769` in your launch environment.
- If you run Vodka standalone without ViceLauncher or the relay, direct HTTP on `:8765` works as well.

### Cap capture frame rate (`LARP_PHONE_FPS`)

The bridge defaults to a `30` FPS cap (range `1–60`). Remove any old `LARP_PHONE_FPS=10` override in ViceLauncher's `protonExtraEnv` to restore the default. For a slow connection you can lower the cap, for example with

```text
LARP_PHONE_FPS=15
```

in `protonExtraEnv` or your Windows environment. Frame rate and bandwidth depend on your PC, network, and the current phone app.

## 6. Share pairing with PengVIn

Copy the `token` and `pin` fields from `<prefix>/AppData/Local/larp/ifruit_companion.json` into PengVIn's `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` (or vice versa) so your Android app stays paired to one relay endpoint (`http://<pc-ip>:8768`) for both ports.

See `vodka/NOTES.md` for technical details on the patch fixes and verification results.
