# Release checklist

The packaging script prints unchecked items as reminders. Check them off after verification.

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
