# Stock Vodka release checks

Follow the [unified workflow](../../docs/releasing.md) and the [installation guide](INSTALL.md). Keep the existing VIper ID and update the current aVIary entry, retaining earlier versions. Run the live checks in [README.md](README.md) with a disposable save when testing hardware or game interaction.

## Repeat the local manager checks

Start from the project root. Use disposable checkouts of [VIper Mod Manager](https://github.com/viper-community/viper-mod-manager/tree/9909168), [aVIary](https://github.com/CrumbleCode/aVIary/tree/8bba21d) and [the registry](https://github.com/CrumbleCode/aVIary-registry/tree/faad76e). Assign their absolute paths to `VIPER`, `AVIARY` and `REGISTRY`. Set `OLD_ZIP` to the original VIper v0.2.9 archive. VIper's Linux build may refresh its lockfile.

```bash
set -eu
export IFRUIT_VERSION=$(cat VERSION)
out=$PWD/dist/v$IFRUIT_VERSION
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
