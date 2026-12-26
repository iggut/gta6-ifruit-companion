# Phone Calls

This disabled-by-default fixture uses PengVIn ABI 1.9 to request one incoming in-game call from **Harbor Test**. It has no network access, game input or saved state. The player controls whether to answer or decline.

## Build and load

Use a separate save directory and set `TEST_MODS` to the mods directory of an isolated test profile. Run these commands here.

```sh
cargo test --release --offline --locked
cargo build --release --offline --locked
mkdir -p "${TEST_MODS:?}/phone-calls"
cp mod.toml "${CARGO_TARGET_DIR:-target}/release/libphone_calls.so" "$TEST_MODS/phone-calls/"
```

Enable `phone-calls = true` under `[enabled]` in the test profile’s `.pengvin/state.toml`. Set `IFRUIT_TEST_NATIVE_CALL=1` for that game process only.

## Optional message probe

Set **both** `IFRUIT_TEST_NATIVE_CALL=1` and `IFRUIT_TEST_NATIVE_MESSAGE=1` to test the companion’s native PengVIn sound listener without VISE. After opening the grid and stowing the phone continuously for 2.5 seconds, the fixture emits `ifruit:sound_v1` with `{"cue":"message"}` once per launch. It creates no SMS, banner or game audio. A connected companion with sound enabled can play the message cue on Android.

Check `.pengvin/logs/phone-calls.log` for one `MESSAGE_EVENT` with ID zero. A count of one means the host accepted the event. Verify playback separately. Reopening the phone before the cue restarts the wait. Reopening afterward never repeats the cue. The seven-second call timer runs independently with or without this probe.

## Verify

1. Wait at least seven seconds before opening the phone. There should be no test call.
2. Open the native phone grid, then stow the phone. Leave it stowed for seven seconds. Reopening restarts the wait after the next stow.
3. Check `.pengvin/logs/phone-calls.log` for `START DIALS=0` and `RINGS` with the same ID. PengVIn reports both incoming ringing and outbound dialing through `CALL_RINGS`. The title may queue the test call behind other calls.
4. Let it ring. After ten seconds from `RINGS` expect `END_REQUEST` and then `OVER` if still active. On a fresh run, try manually declining or answering and hanging up. Expect `DECLINED` or `ANSWERED` and `HUNG_UP`. If the player answers and stays on the silent line, the same ten-second limit applies.

The fixture makes one attempt per launch, including on refusal. It ignores events for other IDs. Times use milliseconds since fixture initialization. The event count is cumulative for the owned ID. For `END_REQUEST`, the count indicates whether the host accepted the request.

For a separate outgoing control run, add `IFRUIT_TEST_NATIVE_DIAL=1` alongside `IFRUIT_TEST_NATIVE_CALL=1`. The fictional in-game call then starts with `DIALS=1` and the title answers it automatically. Check that the phone never identifies an incoming caller based on that `RINGS` event.
