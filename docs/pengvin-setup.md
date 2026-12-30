# PengVIn installation and pairing

Use [Mods → Browse](guide.md#pengvin) for launcher-managed installations. For manual Linux archives, the [guided installer](../pengvin/ifruit-companion/README.md#guided-installation-from-a-linux-archive) can verify the installation, update it, undo the last change and remove the mod. Keep the original archive if you plan to upgrade an older manual installation.

## Manual RC1 upgrade in gameplay

**Close the game and launcher before installing or rolling back.** For a manual copy, keep the exact original RC1 archive outside the mods folder. Use the [newer extracted installer with `--previous`](installer-recovery.md#upgrading-from-rc1). After the first successful upgrade, use that same installer without `--previous`. Keep using Mods → Browse for copies managed by PengVIn.

On December 29, 2026, we started a manually extracted RC1 package with a copied Linux profile and saved game. The installer rejected both an attempted upgrade and a later rollback while the title had the mod loaded. Each time it reported “The installed mod is in use” and the complete mod directory still matched its package. After shutdown the same operations succeeded. Keep the game closed even if your launcher or system prevents the installer from detecting it.

The three launches used the same runner binary with SHA-256 prefix `2573eecd884db326`. Each time we checked the extracted package files, the temporary library mapping in the game process, the managed relay on disk and the APK from the running game’s local setup page. We compared full hashes or file contents. This table shows SHA-256 prefixes.

| Launch | Game plugin | Managed relay | Served APK | Installed app |
| --- | --- | --- | --- | --- |
| Manual RC1 | `a3af5a7802c7af74` | `2b7ee79b0eacc21f` | `0c7e7e749e71b185` | 63 |
| Updated package | `53de49f29015b338` | `2e11f8dbd3b04634` | `22df30c281b3ceb8` | 65 |
| Desktop rollback | `a3af5a7802c7af74` | `2b7ee79b0eacc21f` | `0c7e7e749e71b185` | 65 |

The Android 16 emulator connected to Camera with its saved pairing after the update and again after rollback. Configuration, paired credentials and TLS files matched their hashes from immediately before the upgrade. The complete rolled-back mod folder matched the RC1 archive. **Keep the current Android app installed when rolling back this desktop version.** This test did not downgrade Android or exercise a mod manager. See the [signed recording results](camera-signed.md#two-consecutive-long-takes-on-build-65), including the failed dark-scene trial and recovery after the test process exited.

## Two game sessions

These earlier Wi-Fi checks used build 44.

We used a private Linux profile with a copied save and PengVIn 0.3.3 (`d5df33fffc8f-89a31c30-ifruit-c3d78f00504e`). The host executable's SHA-256 was `297d4785cc750e25b73e831a787388d4ceee5e083dd76447cace620836d65f6d`. The comparison covered the previous manual archive, an installer package with Android build 43 and the build 44 upgrade. Each phone ran a separate preview package. The Fold7 used its cover screen and wireless debugging. REDMAGIC used USB debugging. Both phones connected over router Wi-Fi without ADB forwarding.

1. We checked a fresh profile and upgraded an exact copy of the older manual installation using its original archive. Rollback restored the previous files. After reinstalling, we launched the game and paired both phones on TCP port 53317.
2. With the game closed, we upgraded the mod, rolled back and upgraded again. The launcher state, phone configuration, mod settings, credentials, paired state, Android port, certificate and key all kept their original hashes across those switches. We also upgraded the phone previews in place.
3. In the second game session, both previews reconnected without a fresh pairing code. The game served the packaged Android APK and ran the expected relay. Opening Camera in the game showed **Record** and **Last clip** on both phones.
4. We switched the desktop setup to its default Android port, 9768. With a fresh secure pairing link per phone, both showed the timeout instructions below. After switching back to 53317 and issuing fresh links, both returned to Camera while the game was still running.

The desktop listened on both ports in turn. A diagnostic preview on REDMAGIC located the original failure at TCP connect. The result does not establish why the default port was unreachable. We left the firewall alone. Port 53317 was a working choice on this network only. See [Android connection help](guide.md#if-android-pairing-times-out) for the recovery steps.

| Fold7 cover | REDMAGIC |
| --- | --- |
| ![Fold7 shows the affected port and directs the user to Android connection help, an allowed port and a fresh QR.](images/pair-timeout-fold7.png) | ![REDMAGIC shows the same timeout advice in four lines above the pairing button.](images/pair-timeout-redmagic.png) |

We delivered the secure links to the preview app by intent and exercised the pairing button. These checks cover setup and reconnection. They leave optical QR scanning, installation of the signed APK on these phones and streaming performance outside this test. The phones retained their regular app installations. We removed the previews and checked the normal desktop mod, launcher state, runner and saves against their pre-test hashes.

## Running-game protection

Close the game and launcher before making changes. PengVIn loaded a temporary copy named `.pengvin-mod-libpengvin_ifruit_companion-…` and unlinked it. Checking the original library with `fuser` alone missed the running game. The revised check detected the mapped copy in the live session using the exact profile directory. For the build 44 check we called the detection code directly. This check is best effort. Process visibility and executable names vary, and the launcher could start after the check.

After the session, we rebuilt the archive with this installer change and compared the native plugin byte for byte with the one used in the game. We installed the final archive, rolled back, installed again and verified refusal to remove the enabled mod. After disabling it in the test profile, we removed, restored and removed it again. We compared the eight private files after each change, taking a new baseline after the deliberate enablement change. Read-only status recognized the regular launcher-managed installation and directed us to **Mods**.

## Repeat the checks

From the repository root on Linux with Python 3.11 or newer, run the following commands. The last two require a packaged build.

```sh
python3 pengvin/ifruit-companion/tests/test_installer.py
python3 scripts/test_release.py
bash scripts/check.sh
python3 scripts/release.py verify
python3 scripts/test-native.py --packaged
```

The installer tests use temporary directories. They interrupt switches before and after the rename, exercise resume, check modified files and damaged backups, and simulate the unlinked library under a path containing spaces. To repeat the physical checks, use an isolated profile and disposable app IDs. Record the launcher and save hashes before starting. Verify the package checksum independently before running the installer. Its internal file list detects changes to the extracted tree and does not authenticate the publisher.
