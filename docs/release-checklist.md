# Open release items

From [gw1337’s approval of PengVIn community PR #172](https://git.gtahub.st/pengvin-community/pengvin-community-mods/pulls/172#issuecomment-1206232) for v0.4.1. The packaging script prints unchecked items as reminders. Check them off after verification.

## Next catalog submission

- [ ] Carry the three wording fixes into the PengVIn community catalog and verify the published entry.

Compare the community entry with [catalog.json](../catalog.json). Check that the manual relay command includes `--address <PC_IP>`, that users who installed the renderer helper run `python3 renderer.py uninstall` before removing the mod, and that the notes explain when pairing credentials allow virtual mouse control.

## Later renderer release

- [x] Let launcher updates and rollback proceed during a renderer build.

In [renderer.py](../pengvin/ifruit-companion/renderer.py), take a private snapshot under `update.lock` and release the lock before running Cargo. Keep the build outside directories the launcher can prune. Reacquire the lock before publishing or switching. If the active version, stock source, patch or mod state changed, discard the stale result.

Regression test in [test_renderer.py](../pengvin/ifruit-companion/tests/test_renderer.py) — pause the stub compiler, acquire the real lock from a second process without blocking, then simulate an update or rollback. Resume the build and verify the launcher's choice remains active. Cover both directions.

- [x] Make renderer uninstall safe when the launcher has removed the original stock folder.

Remove the helper units even when the stock path recorded in `.ifruit-stock` is missing. Preserve a working `current` link, explain how to restore stock through the launcher and avoid switching to an unrelated version.

Regression test — activate the patched fixture, remove its original stock folder and run uninstall twice. Check for a clear recovery message, no traceback, no remaining watcher and a runnable active version. Also verify normal uninstall still restores the matching stock build.
