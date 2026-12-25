# Stock Vodka v0.5.0 release checklist

## Release and VIper listing copy

**iFruit Companion v0.5.0** brings the live in-game phone to Android or a browser on stock Vodka. Install one VISE plugin. Keep playing in third person, tap and scroll native apps, use camera controls and stow or wake the phone remotely. The plugin includes the local relay, browser client and signed Android 0.4.1 app.

Use the Windows x64 stock `vodka.exe` with SDL3, retail Series X 1.0.2.1 and VISE 0.9.8 or newer. The tested runner is 0.9.0-rc.2 on Proton. Close the game before installing or updating. Switch back to the stock runner and disable older phone mods, including FruitBowl, Phone2D, the separate third-person ASI and the Luau helper. Stop any old relay. Restart the game and open [desktop setup](http://127.0.0.1:18767/) on the PC to pair over a trusted network. Bring the game back into focus.

Read [setup and migration](https://github.com/iggut/gta6-ifruit-companion/blob/v0.5.0/vodka/asi/INSTALL.md) for upgrade and removal instructions. Use a fresh QR for each device. HTTP traffic is unencrypted. Wait for photos to finish saving before pressing Back.

## Before publishing

1. Run the [build and test steps](README.md). Confirm the signed APK certificate and version against the existing release values in `scripts/package.sh`. Check that only the ASI is installed. Run the manager checks below.
2. Test on native Windows and with a physical Android device for hardware-specific issues, especially gyro, focus, reconnect and simultaneous controller input. Record the tested environment when publishing. Keep the Android and PengVIn releases at 0.4.1.
3. Publish the matching source under tag `v0.5.0` with `ifruit-companion-vodka-vise.zip` and `SHA256SUMS.txt` from `dist/v0.5.0/`. Verify the public download against the checksum. The registry entry assumes this tag, asset name and URL. Update the release date if publication moves.
4. Update the existing [VIper listing](https://viper-mods.com/mods/ifruit-companion) using My Mods. Select VISE and Vodka, use version 0.5.0 and the release ZIP. Retain the listing ID so managed upgrades can retire the old helper files. The repository's [portwatch.json](../../portwatch.json) describes the one-file layout.
5. Submit the generated `aVIary/mods/ifruit-companion.json` as `mods/ifruit-companion.json` following the [community guidelines](https://github.com/CrumbleCode/aVIary-registry/blob/main/CONTRIBUTING.md). Check for an intervening entry and preserve any published history. Run the registry validator with `--download` after the release URL is live.

## Repeat the local manager checks

Start from the project root. Use disposable checkouts of [VIper Mod Manager](https://github.com/viper-community/viper-mod-manager/tree/9909168), [aVIary](https://github.com/CrumbleCode/aVIary/tree/8bba21d) and [the registry](https://github.com/CrumbleCode/aVIary-registry/tree/faad76e). Assign their absolute paths to `VIPER`, `AVIARY` and `REGISTRY`. Set `OLD_ZIP` to the original VIper v0.2.9 archive. VIper's Linux build may refresh its lockfile.

```bash
set -eu
out=$PWD/dist/v0.5.0
zip=$out/ifruit-companion-vodka-vise.zip
entry=$out/aVIary/mods/ifruit-companion.json
testdir=$(mktemp -d)
mkdir -p "$VIPER/crates/viper-patch/examples" "$AVIARY/registry-tools/examples"
cp vodka/asi/tests/viper.rs "$VIPER/crates/viper-patch/examples/check_ifruit.rs"
cp vodka/asi/tests/aviary.rs "$AVIARY/registry-tools/examples/check_ifruit.rs"
cp "$entry" "$REGISTRY/mods/"
(
    cd "$VIPER"
    cargo run -p viper-patch --example check_ifruit -- "$zip" "$testdir/fresh"
    cargo run -p viper-patch --example check_ifruit -- "$zip" "$testdir/upgrade" "$OLD_ZIP"
)
(
    cd "$AVIARY"
    cargo run -p registry-tools --bin registry-tools -- validate "$REGISTRY" --community --only mods/ifruit-companion.json
    cargo run -p registry-tools --example check_ifruit -- "$entry" "$zip"
)
```

The examples use VIper's actual install, enable, disable and remove code and aVIary's archive validator. The registry check verifies the community rules. These tests run locally and do not submit or publish anything.
