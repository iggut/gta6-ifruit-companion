# Pattern

An independent test tile for PengVIn's phone API. It registers a single tile and waits for the user to open it. The app paints only when it opens, rotates or receives a press or wheel event. It has no global input listener.

## Build and load

Run these commands in this directory with the vendored SDK from PengVIn revision `96397a9f6cb8`. Keep the fixture out of your regular mod directory.

```sh
cargo test --release --offline --locked
cargo build --release --offline --locked
mkdir -p phone-pattern
cp mod.toml target/release/libphone_pattern.so phone-pattern/
```

Copy `phone-pattern` to an isolated test profile’s mod directory. Enable `phone-pattern = true` under `[enabled]` in that profile's `.pengvin/state.toml`. Use a separate save directory too.

## Verify

1. Open Pattern from the phone. Expect red, green, blue and yellow quadrants in reading order with white at the top and a small dark stripe at the bottom. The log should show `paint 512x1024 step=0 accepted=true` in portrait.
2. Disconnect and reconnect an idle viewer. The same pattern should remain visible without another press.
3. Press Down once. Each quadrant advances by one colour. The log should show `press=2` followed by a successful step 1 paint.
4. Turn the phone with the configured rotate control (default R). The pattern should still have its white stripe at the top when looking at the rotated handset. The log should show `paint 1024x512`. Turn it back.
   With the v5 helper, try the sheet's X and Y buttons. Expect one `press=64` and one `press=128`. Wheel up and down should log `wheel=1` and `wheel=-1`, returning to the same colours. Rotate from the sheet and confirm the change happens in Pattern alone. Closing the app should leave the host home screen in its original orientation.
5. Press Back. Expect a single `closed reason=0` and a working phone home screen. Check the isolated profile's `.pengvin/logs/phone-pattern.log` for unexpected presses or rejected paints.

The optional JPEG check uses Python 3 and Pillow. Use the step reported for the captured frame, with `--orientation turned` only for raw landscape images packed clockwise into the portrait texture.

```sh
python3 verify.py opened.jpg
python3 verify.py down.jpg --step 1
python3 verify.py raw-rotated.jpg --step 1 --orientation turned
```
