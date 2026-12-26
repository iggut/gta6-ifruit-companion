# Phone Targets

Targets is a small postcard viewer for testing PengVIn’s registered phone apps. It uses [the optional tap handler](../../sdk/ifruit_app.rs) and the same stock PengVIn SDK as [Phone Pattern](../phone-pattern). It has no global controls, game actions, network access or saved state.

## Build and load

Run these commands from this directory. Set `TEST_MODS` to an isolated profile’s mods directory. Use a separate save directory.

```sh
cargo test --release --offline --locked
cargo build --release --offline --locked
mkdir -p "${TEST_MODS:?}/phone-targets"
cp mod.toml "${CARGO_TARGET_DIR:-target}/release/libphone_targets.so" "$TEST_MODS/phone-targets/"
```

Enable `phone-targets = true` under `[enabled]` in the test profile’s `.pengvin/state.toml`. Its stable folder key is `phone-targets/targets`. Open **Targets** on the in-game phone. The log in `.pengvin/logs/phone-targets.log` reports `direct=true` when the host supports the tap extension. A stock host logs `direct=false` and supports the usual physical controls.

## Verify

1. Beach starts highlighted in mint. With direct taps enabled, touch Hills without moving the focus first. Look for the mountains and `tap page=detail selected=HILLS` in the log. Press Back and check that Hills remains highlighted.
2. Touch Night or a gap between cards. The selection, page and revision should stay unchanged.
3. Open City, turn the phone using the configured rotate key, then tap the visible Back button. Check for the two-column layout with City still selected. A tap sent with a previous page or orientation’s revision should do nothing.
4. Use physical directions to move between enabled cards and Accept to open one. Back returns to the list. A second Back closes the tile through PengVIn.

These coordinates are pixel centers in the app’s painted image.

| Control | Portrait 512 × 1024 | Landscape 1024 × 512 |
| --- | --- | --- |
| Beach | 256, 280 | 266, 200 |
| City | 256, 476 | 758, 200 |
| Hills | 256, 672 | 266, 390 |
| Locked Night on list, Back on detail | 256, 868 | 758, 390 |
| Gap on list | 256, 378 | 512, 200 |
