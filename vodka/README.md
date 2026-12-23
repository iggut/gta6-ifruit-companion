# Standalone iFruit Companion for Vodka

Standalone Vodka serves the same Android companion protocol as PengVIn. The executable owns the phone render capture, positional touch, input queue, third-person hooks and loopback HTTP server. It supports the retail Series X 1.0.2.1 title on Vodka `v0.9.0-rc.2`.

## Build and install

1. Check out Vodka `v0.9.0-rc.2` (`1066fa2b1815`) in a dedicated checkout. Run `./vodka/build.sh /path/to/vodka` from this repository with Rust and `cargo-xwin` installed. The script applies the patch, stages the shared PengVIn sources and builds with the x86-64-v3 profile.
2. Copy the output to `app/vodka-ifruit.exe` next to the original Vodka executable. Use [run-vicelauncher.cmd](launch/run-vicelauncher.cmd) as the launcher batch file. Set `VODKA_IFRUIT=0` to select the original executable. The [Linux example](launch/Play-Vodka.sh) shows the equivalent Steam/ViceLauncher wrapper.
3. When upgrading an older iFruit install, move FruitBowl's `plugins/ifruit-companion.asi` and the separate `plugins/ifruit-thirdperson.asi` out of the active app directory before launching the integrated executable. Move the old FruitBowl Lua script and assets too if you are retiring that mod. Other installed mods can keep their existing configuration.
4. Start the shared relay with `./relay/install-relay.sh --address <your PC private address>`. The standalone executable listens on `127.0.0.1:8769`. On Windows, run `python relay/ifruit-relay.py --address <your PC private address>`.
5. Use the existing token/PIN from `%LOCALAPPDATA%\larp\ifruit_companion.json`, or find the generated pairing values there after the first run. Pair the same Android app to the relay on port 8768. To switch between Vodka and PengVIn, use matching token/PIN values on the two hosts.

The renderer tries to capture up to 60 FPS. Set `LARP_PHONE_FPS` to 1–60 to tune the cap. Check ViceLauncher's `protonExtraEnv` for overrides from older installs. `LARP_PHONE_PORT` changes the loopback port. Update the relay's `--vodka-port` to match.

Opening the Camera app switches the stream to the live viewfinder from the presented frame and the Android app shows its camera bar (Photo, Selfie, Light, gyro aim, Exit). The title keeps painting the phone canvas behind the viewfinder, so the runtime detects the viewfinder from the title's HUD component (`0x85f484de`) while the phone is visible instead of waiting for the portrait target to vanish.

## Shared source

`build.sh` copies the HTTP server, serialized input queue and phone widget implementation from [PengVIn's source directory](../pengvin/ifruit-companion/src). The [Vodka adapters](standalone) supply the Windows transport, input reports and game hooks. The renderer submits CPU copies to a latest-frame JPEG worker so encoding takes place off the presentation thread.

Run `./vodka/package.sh` to stage the standalone source kit. The kit includes the patch, build script and shared sources. The separately built executable stays local to the Vodka installation.
