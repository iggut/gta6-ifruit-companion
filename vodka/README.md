# iFruit Companion for Vodka

**For stock Vodka**, follow [ASI setup and migration](asi/INSTALL.md) or [build the ASI](asi/README.md). The following source kit and launcher instructions are for the legacy standalone executable.

For the Android display tile, use the stock Vodka ASI. The legacy source kit has no VISE GameUI host and supports only game-to-phone viewing and input.

## Standalone source kit

Standalone Vodka serves the same Android companion protocol as PengVIn. The executable owns the phone render capture, positional touch, input queue, third-person hooks and loopback HTTP server. It supports the retail Series X 1.0.2.1 title on Vodka `v0.9.0-rc.2`.

The [phone-capture bridge](standalone/phone_companion.rs) is adapted from [FruitBowl’s original Vodka capture bridge](https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs) by [lethaltoast](https://github.com/lethaltoast). Legacy Vodka releases also used FruitBowl’s iFruit Companion ASI.

## Build and install

For Linux cross-compilation, install Git, Rust with the toolchain and Windows MSVC target pinned by Vodka, `cargo-xwin`, Go 1.23+ and the host build of the DirectX Shader Compiler. Put `dxc` on PATH or set `DXC` to its executable path. Even a check build compiles shaders. The first run can download the Windows SDK.


1. Check out Vodka `v0.9.0-rc.2` (`1066fa2b1815`) in a dedicated checkout. Run `./vodka/build.sh /path/to/vodka` from the extracted kit. The script applies the companion, input and Gallery patches, stages the shared PengVIn sources and builds with the x86-64-v3 profile.
2. Copy the output to `app/vodka-ifruit.exe` next to the original Vodka executable. Use [run-vicelauncher.cmd](launch/run-vicelauncher.cmd) as the launcher batch file. Set `VODKA_IFRUIT=0` to select the original executable. The [Linux example](launch/Play-Vodka.sh) shows the equivalent Steam/ViceLauncher wrapper.
3. When upgrading an older iFruit install, move FruitBowl's `plugins/ifruit-companion.asi` and the separate `plugins/ifruit-thirdperson.asi` out of the active app directory before launching the integrated executable. Move the old FruitBowl Lua script and assets too if you are retiring that mod. Other installed mods can keep their existing configuration.
4. Launch with `LARP_IFRUIT=1` (set by the bundled wrapper). The executable starts its own Windows x64 helper and connects it to the loopback API on `127.0.0.1:8769`. A custom `LARP_PHONE_PORT` is passed through. No Python is required.
5. Open setup in the desktop browser. If it does not open under Proton, visit [desktop setup](http://127.0.0.1:18767/) on the PC. Scan **Install Android app** to download the signed APK if needed. After installing, choose **Pair Android securely** on the PC. Scan the new QR within 60 seconds, check the address and tap **Pair this phone**. For a browser select **Pair a browser**, scan within five minutes and choose **Use the web companion**. Each code works once. To share an Android screen in the game, use the [VISE plugin](asi/INSTALL.md) instead of this legacy source kit.

The host needs a trusted private IPv4 address or Tailscale. Select an adapter on the setup page or set `IFRUIT_ADDRESS`. Use `IFRUIT_NO_BROWSER=1` for manual browser opening, or `IFRUIT_AUTO_RELAY=0` for an entirely external service. The credentials remain in `%LOCALAPPDATA%\larp\ifruit_companion.json`. Back up this file and use the same token and PIN as PengVIn to share a phone pairing.

## Photos and calls

On the paired phone, open **Gallery** from standby to view saved Snapmatic photos. The standalone executable reads the running title’s storage directory. The gallery lists up to 200 records, newest first, and never writes a game save. To use a separate collection, set `IFRUIT_SAVES_DIR` to the folder containing the photo records before launching.

Standalone builds lack the VISE script interface. Use the game controls during calls. Automatic input protection for native calls and PhoneComms controls require the VISE plugin on Vodka.

## Waking during a cutscene

Leave the companion open on **Waiting for the game…**. A player and a rendered world can appear while the script still owns D-pad Up. The [input patch](vodka-phone-input.patch) samples the current mapping during the title’s input update, with the control-system lock held. It also supports controller-only sessions without subscribing keyboard actions.

For a hidden phone, [wake readiness](standalone/wake.rs) requires an active, enabled standalone Up binding for `INPUT_PHONE`. A simultaneous `INPUT_SCRIPT_PAD_UP` takes priority. A menu, a pipeline input hold, missing world rendering or an unavailable control table blocks wake. An interrupted sample has to be refreshed. The camera type and elapsed scene time do not determine readiness. This lets a stationary character use the phone while the spawn camera is still running.

An early `POST /api/unlock` returns HTTP 503 with `error: "loading"`. Wait for `game_hooked` before requesting wake again. Touch and stow remain available when the phone is already visible. The ordinary button hold and stow animation protections still apply.

## Streaming and camera

The renderer tries to capture up to 60 FPS. Set `LARP_PHONE_FPS` to 1–60 to tune the cap. Check ViceLauncher's `protonExtraEnv` for overrides from older installs. `LARP_PHONE_PORT` changes the loopback port. Update the relay's `--vodka-port` to match.

Opening the Camera app switches the stream to the live viewfinder from the presented frame and the Android app shows its camera bar (Photo, Selfie, Light, gyro aim, Exit). The title keeps painting the phone canvas behind the viewfinder, so the runtime detects the viewfinder from the title's HUD component (`0x85f484de`) while the phone is visible instead of waiting for the portrait target to vanish.

The [camera controller](../pengvin/ifruit-companion/src/camera_motion.rs) converts relative look commands into right-stick input. It uses elapsed time and recent direction to get slow pans past the game’s dead zone. The stick returns to neutral on a zero command or after 45 ms without input. See the [picture measurements](../docs/camera-response.md) for measured response and limitations.

## Shared source and maintenance

`build.sh` copies the HTTP server, zero-dep RFC 6455 WebSocket handler (`ws.rs`), serialized input queue and UI-thread phone widget implementation from [PengVIn's source directory](../pengvin/ifruit-companion/src), and stages `vodka/standalone/phone_companion.rs` into `crates/larp-gpu/src/` alongside the [Vodka adapters](standalone) so `vodka-phone-companion.patch` stays limited to minimal upstream wiring. The renderer submits CPU copies through a zero-allocation double-buffered mailbox to a `4:2:0` JPEG worker with dynamic IJG quantization tables (tunable live via `/api/config` or WS `config` for `10–60 FPS` and `35–90` quality), static-frame skip and center-square `D3D12_BOX` viewfinder readback (`512×1024`).

Use `./vodka/build.sh --check /path/to/vodka` (or `./scripts/check.sh --vodka /path/to/vodka` from the repository root) for fast verification without a full LTO link.

Run `./vodka/package.sh` to stage the standalone source kit. The kit includes both patches, build script, `phone_companion.rs`, and shared sources. The separately built executable stays local to the Vodka installation.
