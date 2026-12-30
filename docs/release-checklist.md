# Release checklist

The packaging script prints unchecked items as reminders. Check them off after verification.

## Phone mod compatibility for v1.0.0

- [ ] Refresh the [phone mod inventory](phone-mods.md) and verify full compatibility with all popular mods that use the phone on every supported runner where they are available.
- [ ] Verify the packaged builds in game on Fold7 and REDMAGIC, individually and with common mod combinations. Resolve missing actions, input conflicts, alerts, instability and install conflicts. Preserve settings and saves.

## VISE 1.1.0 compatibility

- [x] Build [catalog revision `10fb250`](https://git.gtahub.st/pengvin-community/pengvin-community-mods/commit/10fb25001a8734f9beaeb5b4128abada77ec3d38) from source and verify the VISE library used in each isolated profile. All 35 tests in `modshop_odr`, `hud_replay`, `phone_folder` and `phone_social` passed. The original bridge allocated 872 bytes for a 912-byte `ModShopRegistry`. This revision defines `PENGVIN_NATIVE` across the C++ build.
- [x] Repeat cold starts and close the game window normally with ViceGarage 0.5.0, Boats 0.2.0, Pictures 0.3.3 and The Contractor 2.0.0-beta.9.1-pengvin.4. All six runs on PengVIn 0.3.3 reached gameplay and exited with code 0. Two excluded ViceNet. Four used ViceNet 2.2.40 with a local socket and synthetic chats. The original 83 save files matched after every run.
- [x] Compare the stock ViceNet notification writer with the optional touch build on the RedMagic 9 Pro. Each produced one six-second preview and one Android message sound per text, both over The Contractor and on standby. The stock writer test retained the SDK’s other Linux changes. The touch build kept its own handler.
- [x] Repeat with a copy of the VISE library installed from source by the PengVIn mod browser and the final local companion package. The seventh run passed the foreground and standby checks with the stock notification writer, exited with code 0 and preserved all 83 save files. Browser metadata showed commit `10fb250` and source tree `682846ee7ddec82bb9dc5ec938099e425d96fec7`. The earlier source tree `66fc2c1d57edcf5890847b83f8151681e6818023` predates the fix. Both revisions report 1.1.0.

Earlier loading stalls remain unexplained. One occurred without ViceNet. Another occurred with ViceHustling and Trailer Hoes in place of The Contractor. Disabling Pictures in that profile allowed a clean run, and other runs passed with Pictures enabled. These seven runs did not cover the ViceHustling combination, live ViceNet accounts or an unchanged ViceNet binary.

## Follow-ups for the release after v0.6.0

From [gw1337’s review of PengVIn community PR #232](https://git.gtahub.st/pengvin-community/pengvin-community-mods/pulls/232#issuecomment-1217364). These checks cover the development tree and a local PengVIn package.

- [x] Cancel the compiler group on SIGTERM and prune abandoned renderer workspaces on sync and uninstall. The helper tests cover interrupted builds, live locks, symlinks and missing stock versions.
- [x] Recover VISE staging directories after a crash or PID reuse. The startup test preserves live sessions, symlinks and unrelated files.
- [x] Refresh the post-paint patch against PengVIn main `868b0c824a88`. The previous patch also applied on this revision. All three patches applied and reversed together, and the patched runtime and GPU unit suites passed with five GPU tests ignored. See the [compatibility notes](../pengvin/ifruit-companion/README.md#manual-builds) for older revisions.
- [x] Catch Rust panics in the VISE `init` and `stop` callbacks. Exercise invalid initialization and repeated shutdown.
- [x] Ship the ViceNet MIT notice and remap local Rust paths. Verify the packaged notice against source, check the library for local paths and keep the existing `ifruit_phone_v1` export.
- [x] Restore “Avoid other mods controlling the same phone.” in [catalog.json](../catalog.json) for the next submission. The VISE notes rewrite in `efa8448` dropped this warning. Compatible phone apps can stay enabled.

## Follow-ups from v0.4.1

From [gw1337’s approval of PengVIn community PR #172](https://git.gtahub.st/pengvin-community/pengvin-community-mods/pulls/172#issuecomment-1206232).

- [x] Verify the three wording fixes in the [published PengVIn catalog](https://git.gtahub.st/pengvin-community/pengvin-community-mods/src/branch/main/catalog.json). The v0.6.0 entry includes `--address <PC_IP>`, the `python3 renderer.py uninstall` step before mod removal and the conditions under which pairing credentials allow virtual mouse control.

- [x] Let launcher updates and rollback proceed during a renderer build.

In [renderer.py](../pengvin/ifruit-companion/renderer.py), take a private snapshot under `update.lock` and release the lock before running Cargo. Keep the build outside directories the launcher can prune. Reacquire the lock before publishing or switching. If the active version, stock source, patch or mod state changed, discard the stale result.

Regression test in [test_renderer.py](../pengvin/ifruit-companion/tests/test_renderer.py) — pause the stub compiler, acquire the real lock from a second process without blocking, then simulate an update or rollback. Resume the build and verify the launcher's choice remains active. Cover both directions.

- [x] Make renderer uninstall safe when the launcher has removed the original stock folder.

Remove the helper units even when the stock path recorded in `.ifruit-stock` is missing. Preserve a working `current` link, explain how to restore stock through the launcher and avoid switching to an unrelated version.

Regression test — activate the patched fixture, remove its original stock folder and run uninstall twice. Check for a clear recovery message, no traceback, no remaining watcher and a runnable active version. Also verify normal uninstall still restores the matching stock build.
