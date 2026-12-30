# VISE guided setup and recovery

Close the game. Verify and extract the VISE ZIP outside the runner folder. From that extracted folder, run `python3 install.py` on Linux or `py -3 install.py` on Windows. Paste the runner folder, check the detected host and choose an action. Enter cancels. Only typing `yes` at the final prompt accepts a change. [Setup, prerequisites and removal](../vodka/asi/INSTALL.md)

## After an interruption

1. Keep the game closed. Use the **same extracted package**. Run `python3 install.py status "/path/to/runner"` to check the files without changing them.
2. If status reports an interrupted action, repeat that action. If the file already changed, the installer can finish the receipt without replacing the plugin again. If status reports an unexpected file or a bad checksum, preserve the folder and your backups. Resolve the mismatch before continuing.
3. Run status again. After a successful rollback, the previous managed version is active and the undo step is spent. Backups remain on disk. To upgrade again, run install from the newer package.

## Checks on December 28, 2026

The previous ZIP could reverse a rollback on retry. In a copied stock Vodka folder we stopped the installer after it restored the old plugin but before its final receipt update. Repeating rollback silently reinstalled the newer plugin. The updated installer records the action during a change and verifies the available rollback backup when checking status.

We repeated the process with the new ZIP on separate Linux copies of stock Vodka and Bogdy VIctory AMD with VISE 0.9.8. Both had a managed 1.0.0 plugin starting with SHA-256 `09510d0a`. The package contained `8c968f195ef51c0a3b4e077e40d8504f9eb2f91e3499a274bfb7162da740d379`.

- Installed the new plugin and forced process exit before the final receipt rename during rollback, upgrade and removal. Used guided setup to finish each operation. A second rollback after the first recovery left the older plugin intact. Restoring after removal matched the ZIP byte for byte.
- All 158 checked files in each copied data and user profile matched their original hashes after these operations. After gameplay we made a new hash list for the Bogdy copy. All 158 files matched after removal and again after restoring the packaged plugin. The separate source check matched all 83 files across the original game data and save locations.
- [Installer regression tests](../vodka/asi/tests/installer.py) also cover interrupted legacy receipts, changed files, conflicting plugins and cancellation. Run `python3 vodka/asi/tests/installer.py`. Native Windows, third-party managers and power loss remain untested.

## Recording in Bogdy

The [experimental Bogdy build](compatibility.md#bogdy) ran under Proton with frame generation off. The first launch showed a white window for about 37 seconds without plugin startup or relay listeners. The last observed engine log entry mentioned `XMemVirtualAlloc`. We stopped the attempt. The cause is unknown. A retry in the same copied profile reached gameplay and logged positional touch, `iFruit 1.0.0 ready` and a virtual SDL3 gamepad.

Both phones ran separate build 38 previews paired with the packaged embedded relay through desktop setup. The harness supplied the QR payload directly. We checked Wi-Fi routes, both active connections and empty ADB forward and reverse lists. Fold7 used wireless ADB and REDMAGIC used USB for instrumentation.

Both phones recorded the same moving game camera during two 54-second horizontal sweeps at JPEG quality 62. The first used the Record button and the second used Android Volume Down events injected through ADB. Optical QR scanning and a physical button press still need separate checks.

| Phone | Gaps over 250 ms in two originals | Gaps over 250 ms in two PC copies | Longest original gap | Longest copy gap |
| --- | ---: | ---: | ---: | ---: |
| Fold7 | 38 | 1 | 555.64 ms | 263.88 ms |
| REDMAGIC | 47 | 1 | 493.09 ms | 263.88 ms |

All eight silent 512 × 512 H.264 files matched handset hashes, decoded completely and showed motion. The optional [PC copy](camera-stop.md) captured the game feed before delivery to the phone. Both copies had a 263.88 ms gap in the second sweep. These paired observations share a source. They measure recording cadence and cannot establish a change in live display latency or identify the cause of a stall.

[Per-file measurements](bogdy-install.csv) use [the clip checker](../scripts/benchmark/clips.py) with `--motion`. Motion counts adjacent 32 × 32 grayscale thumbnails with mean absolute change over three levels. The availability column gives seconds from the end of the stop commands until polling saw the file, with roughly one second of polling uncertainty. The final column gives the relay time recovered at the end of each copy in microseconds. The preview apps and temporary handset videos were removed after verification.

## Windows names and redirected output

**December 28, 2026 · local 1.0.0 preview, Android build 46.** The VISE ZIP contains an updated installer and instructions. Its ASI is byte-identical to the earlier build 46 package.

If setup reports an **ambiguous** name, close the game and inspect the folder named in the message. On Linux, `Plugins` and `plugins` can coexist. Back up both outside the runner. Check the launcher’s active folder before moving an extra copy. Keep the installer receipt with its backups. Run **status** again before making a change. A single mixed-case folder needs no renaming.

The earlier installer on Linux missed `Scripts/ifruit_companion_helper.luau` in both test profiles. The same ZIP caught the conflict under Windows Python on Wine. The updated installer uses the on-disk spelling of each unique match, including profiles, plugin, installer receipt, lock and backups. It checks again after confirmation and under the installer lock. The check applies to installer-controlled paths within the folder you select. You still need to select the correct runner directory.

A separate test redirected Windows output using code page 1252. In a folder named `Тест игры`, the earlier installer reported a character encoding failure **after** installing the ASI. If that happened to you, run **status** before retrying. The updated installer escapes unprintable log characters and keeps the original path for file operations. Status, rollback, install, removal and restore completed in that folder.

### Extracted package checks

We used four new folders with copies of the two [documented runner builds](compatibility.md#local-build-identities-at-commit-1e890ab), their existing managed plugins, VISE 0.9.8 and copied data. The Windows interpreter ran in its own Wine 11.23 prefix. No runner was launched for this installer test.

| Interpreter | Runner copy | Conflict detected | Interrupted changes resumed | Data and settings verified |
| --- | --- | --- | ---: | ---: |
| Linux Python | Stock Vodka | Yes | 3/3 | 158/158 |
| Linux Python | Bogdy VIctory AMD | Yes | 3/3 | 158/158 |
| Windows CPython 3.12.15 under Wine | Stock Vodka | Yes | 3/3 | 158/158 |
| Windows CPython 3.12.15 under Wine | Bogdy VIctory AMD | Yes | 3/3 | 158/158 |

For each copy we first checked that status, install and rollback rejected the conflicting script without replacing the plugin or receipt. After moving the test conflict outside the folder, we changed the case of the runner, manifest, SDL library, directories, plugin and receipt. Guided setup upgraded the existing plugin in place. We then forced exit after each file change but before committing the final receipt for rollback, upgrade and removal. Guided setup finished all three. Repeating a completed rollback left the old version intact. A final restore matched the packaged plugin, with just one matching ASI in the folder.

Run `python3 vodka/asi/tests/installer.py` on Linux or `py -3 vodka/asi/tests/installer.py` on Windows. These tests create their own temporary folders. Linux passed all 22. Windows Python under Wine passed 20 and skipped two cases that require a filesystem capable of holding duplicate names that differ only by case. Native Windows, third-party mod manager upgrades and power loss remain unverified.

## Manual upgrade from 0.8.0

The [upgrade instructions](../vodka/asi/INSTALL.md#which-upgrade-should-i-use) cover the original VISE plugin copied by hand. Normal **install** still refuses an unmanaged plugin. **upgrade-manual** accepts only an exact match for the 0.8.0 or 0.9.0 plugin. The installer refuses a VIper store marker in the runner folder and asks about ownership during guided setup. A missing marker does not establish who manages the plugin. Stay with your mod manager if it installed the file.

### Checks on December 29, 2026

We checked the original 0.8.0 VISE ZIP against the saved release index before using the plugin. The earlier distribution had no installer receipt. The new VISE ZIP contains the same game binary as the [build 52 recording tests](camera-double-record.md). Only the ZIP with the revised installer and its instructions changed across the nine distribution files. Two packaging runs from the updated sources produced matching checksums.

| File | SHA-256 |
| --- | --- |
| Released 0.8.0 ZIP | `3b5d1f3f2361c4d83a54ad8a390011514618888068ecaf825d7b61ec8e214053` |
| Original manual ASI | `aa9a56dc1a61594c78073f68f2513dd6a138e391048082d541dc40d454ad2214` |
| Tested local 1.0.0 ZIP | `36a0a6573b8b2e796c9290922cff13b4121238ccdbb15e08025c34d1bbe78492` |
| Upgraded ASI | `7b62a42fd1883772b535f63e53e304ded8b31b5415860aca53f37e4e69e574c6` |

We used separate copies of stock Vodka and Bogdy VIctory AMD with VISE 0.9.8 on Linux and in Windows Python 3.12.15 under Wine. For each combination we placed the original plugin under a mixed-case name. We checked refusal with a conflicting phone helper and a VIper store marker, plus cancellation at confirmation. We interrupted the installer immediately before replacing the plugin, retried and interrupted it again after replacement but before finalizing the receipt. The same command completed the receipt. Rollback restored the 0.8.0 bytes, a second rollback was refused, and a normal install upgraded the managed copy.

All four profiles retained all 158 checked files per profile in copied game data and local profile directories. Guided upgrade and rollback also succeeded in four separate runner fixtures. Forced process exit can leave temporary files without an ASI extension. The installer leaves unknown files alone. We did not test power cuts, a running game, native Windows or third-party manager updates.

The installer suite passed 38 tests on Linux and 35 under Wine. Three alias and link tests were skipped in Windows Python. We also ran this archive check on both systems. It verifies the old ZIP checksum and compares the packaged script to the local source with the plugin checksum filled in. It uses a temporary runner fixture.

```sh
python3 vodka/asi/tests/manual_upgrade.py \
  /path/to/v0.8.0/ifruit-companion-vodka-vise.zip \
  dist/v1.0.0/ifruit-companion-vodka-vise.zip
```

## Manual upgrade from 0.9.0

Build 60 initially refused the manual plugin from [the 0.9.0 release](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.9.0). The revised installer recognizes the original file by SHA-256. If you installed it yourself, run **status**, check the reported version and use **upgrade-manual**. Keep mod manager installations with the original manager.

The released VISE ZIP matched GitHub’s published SHA-256 `cf0739d97970b4ba6006a7f8260bcda6dba14c97773ba5cfdece5bd5e364fd4b`. The plugin inside matched `d9212243a0fc5879e36f53de8ce76534c0a40844e11f83a9a8ac53e42afc2d94`.

The Linux archive test used a disposable profile. It refused a VIper store marker, a modified plugin and an ordinary install over a manual copy. After confirmation, setup created a verified backup and rollback restored the original bytes. Both 0.8.0 and 0.9.0 passed. This check covers file operations. It does not start the game or exercise native Windows.

```sh
python3 vodka/asi/tests/manual_upgrade.py \
  /path/to/v0.9.0/ifruit-companion-vodka-vise.zip \
  dist/v1.0.0/ifruit-companion-vodka-vise.zip
```

## Checking a matching plugin without a receipt

A mod manager can put the exact plugin from the ZIP in the game folder without creating a receipt for this installer. The RC1 installer stops here and asks you to back up the file. The revised local [setup helper](../vodka/asi/INSTALL.md#which-upgrade-should-i-use) recognizes an exact match, checks the package and runner, then shows the last VISE startup result. You can leave the plugin in place. Use its original installation method for changes. A mismatched receipt still stops setup.

On December 29, 2026 we built the revised VISE archive twice. Both copies matched byte for byte. Compared with the RC1 archive, only the helper and its installation guide changed. These checks cover the updated local archive.

- Four disposable profiles covered stock Vodka and experimental Bogdy with Linux Python and Windows Python under Wine. Each used the actual runner and VISE files, the matching plugin in a mixed-case path, synthetic save data and a synthetic settings file. **Status** and guided setup inspected each profile. **Install**, **upgrade-manual**, **rollback** and **remove** were refused. The file inventory, contents and modification times stayed unchanged. No manager or game ran during this check.
- All 44 [installer tests](../vodka/asi/tests/installer.py) passed on Linux. Windows Python under Wine passed 41 and skipped three tests for case aliases and POSIX links. This leaves native Windows unverified.
- The extracted helper correctly identified two early [phone setup stops](vise-startup.md#when-startup-stops-during-phone-setup) and three successful launches from saved VISE logs on both Python environments. The logs stayed unchanged.
- The [archive test](../vodka/asi/tests/manual_upgrade.py) first checks a matching external plugin, then exercises manual upgrade and rollback. Both original 0.8.0 and 0.9.0 ZIPs passed on Linux.

## Upgrading from RC1

**Use the newer helper after closing the launcher and game.** These checks cover local build 65 packages. The [published RC1 prerelease](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v1.0.0-rc.1) predates the changes. If you used a mod manager, update through that manager. If you used a previous installer, keep the receipt and run **install** from the new package.

| If you copied RC1 by hand | How to check before changing anything | How to upgrade |
| --- | --- | --- |
| [PengVIn](../pengvin/ifruit-companion/README.md#guided-installation-from-a-linux-archive) | From the extracted newer package run `python3 install.py status --previous "/path/to/rc1.tar.gz"`. Supply the original RC1 Linux archive. | Run `python3 install.py --previous "/path/to/rc1.tar.gz"` and choose **install**. |
| [Vodka or experimental Bogdy](../vodka/asi/INSTALL.md#which-upgrade-should-i-use) | Run `python3 install.py status "/path/to/runner"`. Look for **Unmanaged 1.0.0-rc.1 (prerelease)**. | Run `python3 install.py` and choose **upgrade-manual** only if you installed that copy yourself. |

On PengVIn the older helper rejected a manually copied RC1 archive because it already contained a manifest. The new helper verifies that manifest against the files inside the archive, then checks the installed tree. It also accepts the earlier layouts without a manifest. Launcher-managed copies, changed files, duplicate files in the archive and mismatched receipts stop setup. Keep the original archives and any local edits outside the mod directory.

On VISE, both RC1 and build 65 can log `1.0.0`. The RC1 ZIP digest starts with `e033e49bae05a108` and its plugin digest starts with `49cf07984c50b7df`. The helper checks the full plugin digest, labels the prerelease and identifies it again when available for rollback. If a VIper store appears during an interrupted upgrade from a recognized release, the helper stops on retry. Check your manager and keep the store, backup and receipt intact. A mixed-case plugin keeps its name on upgrade and rollback. Restoring a removed plugin creates the standard lowercase `ifruit-companion.asi`.

### Local package checks on December 29, 2026

- The [manual package test](releasing.md#check-an-upgrade-from-a-manual-copy) passed all nine Linux combinations of PengVIn, stock Vodka and experimental Bogdy with the original 0.8.0, 0.9.0 and RC1 packages. The installer-managed RC1 test passed on the same three profiles. Each test checked the previous payload after rollback and preserved synthetic saves, settings and unrelated mods.
- All three VISE ZIPs passed the [manual upgrade test](../vodka/asi/tests/manual_upgrade.py) on Linux and with Windows Python 3.12.15 under Wine 11.23. The helper refused a modified plugin, a VIper marker and ordinary installation over a manual copy. Declining the guided upgrade left the plugin untouched and created no receipt. A confirmed upgrade saved a byte-identical backup.
- Four additional RC1 profiles used copied stock Vodka or Bogdy binaries, VISE 0.9.8, mixed-case plugin names and a path containing Cyrillic text and spaces. On Linux and under Wine each completed upgrade, rollback, reinstallation, removal and restoration. Each retained 11 unrelated files with unchanged contents and modification times, and ended with exactly one companion plugin.
- All 13 PengVIn installer tests and 46 VISE installer tests passed on Linux. Under Wine the VISE suite passed 43 and skipped three POSIX link or case-alias checks. Two complete packaging runs matched across all nine assets. Both game plugins and the signed Android APK stayed unchanged from the preceding local build 65 bundle.

These checks used disposable profiles. The next section covers gameplay. Native Windows and manager-driven upgrades still need separate tests.

### Local package checks on December 30, 2026

We compared the earlier Linux and VISE archives with the SHA-256 digests on the [0.9.0 release](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v0.9.0) and [RC1](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v1.0.0-rc.1). The new Linux archive began with `ee8160fd88ef` and the VISE archive with `92743dd8d968`. Both bundled signed Android build 73. Its package name and signing certificate matched the published build 63 APK.

**Older touch controls.** Close the game, install the new plugin and run **status**. If it reports older Apps or Palmshift controls, repeat **enable-apps** or **enable-palmshift** from the new ZIP for the indicated mod. On a disposable Linux profile we upgraded from ZIP `797dd4e00a85` with both controls and TRAP enabled. Setup recognized the older scripts, refused to overwrite edited copies, then updated the unedited copies. Removal restored the original mod scripts.

**Several touch controls enabled together.** The earlier installer could disable Palmshift and Apps before noticing a change to the TRAP script. Removal and rollback now check all managed scripts and the required plugin backups before restoring any script. If you edit a script, save a separate copy of your edits before following [the recovery steps](../vodka/asi/INSTALL.md#undo-or-recover-a-change). Keep the game closed throughout. File changes made during setup or an interruption can still require recovery.

We ran the extracted installer with Linux Python 3.15.3 and Windows Python 3.12.15 under Wine 11.23. Each used three disposable stock Vodka profiles with VISE 1.2.2, VISE Apps 0.2.0, Palmshift RT 2.0.0 and VICEHUSTLING 1.7.1. We tested Windows line endings on the 0.9.0 and fresh installs and Unix line endings on RC1.

- With all three controls enabled, editing the TRAP script stopped removal on all three profiles and rollback on both upgrades. In each case all files in the profile matched their hashes from just before the command.
- After undoing that edit, both rollbacks restored all 18 original files. Removing the fresh install restored all 17 original files. These counts exclude the installer's private backup folder.
- On the fresh install, **disable-palmshift** restored the exact original even with the VISE manifest missing. Enabling controls still requires a supported runner. These are installer tests. Native Windows gameplay remains unverified.

On disposable Linux profiles, the [packaged upgrade test](../scripts/test_packaged_upgrade.py) verified the installed payload and unrelated files through upgrade, rollback, reinstall, removal and restore.

| Earlier installation | Profiles that passed |
| --- | --- |
| Manual 0.9.0 or manual RC1 | PengVIn, stock Vodka with VISE 0.9.8 and 1.2.2, experimental Bogdy with VISE 0.9.8 |
| Installer-managed RC1 | PengVIn, stock Vodka and experimental Bogdy with VISE 0.9.8 |

The fixture used copied runner files, test settings and a placeholder save. These results cover the desktop installers. They do not establish game behavior, an Android upgrade or a manager-driven update.

### Playing after an RC1 upgrade

On stock Vodka and experimental Bogdy under Proton, Android **kept its pairing and recordings through both the upgrade and desktop rollback**. We paired once per runner. RC1 served Android build 63. After the desktop update the app upgraded in place to build 65. When we rolled the desktop back, setup served build 63 again. We kept the newer Android app installed and reopened Camera without a second QR.

For a desktop rollback, close the game and use **rollback** from the same extracted installer that performed the upgrade. Reopen the existing app before trying another QR. These tests did not require clearing app data or installing an older APK. If the address or pairing changed, see the [pairing guide](guide.md#pair-android-without-a-camera).

| Runner | Desktop / Android | Seconds on Android | Frames on Android / PC copy | Longest frame interval on Android / PC (ms) |
| --- | --- | ---: | ---: | ---: |
| Vodka | RC1 / 63 | 6.69 | 171 / 170 | 64.80 / 64.80 |
| Vodka | Local update / 65 | 6.69 | 171 / 170 | 67.23 / 67.23 |
| Vodka | Local update / 65, past PC limit | 73.28 | 1861 / none | 74.76 / — |
| Vodka | RC1 rollback / 65 | 6.50 | 167 / 166 | 67.92 / 67.93 |
| Bogdy | RC1 / 63 | 6.41 | 159 / 158 | 65.88 / 65.88 |
| Bogdy | Local update / 65 | 6.31 | 157 / 156 | 69.66 / 69.66 |
| Bogdy | Local update / 65, past PC limit | 73.80 | 1795 / none | 80.60 / — |
| Bogdy | RC1 rollback / 65 | 6.45 | 161 / 161 | 63.79 / 63.79 |

[Frame counts and intervals for all 14 recordings](vise-upgrade-65.csv)

Both long pans saved only the Android recording, as [expected after the PC limit](long-recording.md). After the first minute, 175 consecutive-frame comparisons on Vodka and 194 on Bogdy showed movement. We counted a change when the mean absolute difference between 32 × 32 grayscale thumbnails exceeded three levels.

#### Test conditions on December 29, 2026

- The runner SHA-256 prefixes were `15df4824b8451fc7` for stock Vodka and `c65f9bd6954e8eb4` for Bogdy. We used Proton Experimental, VISE 0.9.8, copied saves and a populated cache with frame generation off. Each launch started from the same copied save. We changed the plugin only while the game was closed, using the new package’s `upgrade-manual` and `rollback` commands. We compared the mapped plugin with the package and checked the current VISE log, game connection and moving Camera view on each launch.
- The RC1 plugin and APK had SHA-256 prefixes `49cf07984c50b7df` and `0c7e7e749e71b185`. The local plugin and APK had prefixes `453154fcab67acc5` and `22df30c281b3ceb8`. We compared full digests. The private configuration, pairing file, TLS certificate and key were unchanged from the first pairing.
- A disposable Android 16 emulator used the desktop QR payload directly. Each short pan started with the Record button and stopped with an injected Volume Down event. We checked each saved file on Android against its exported copy, decoded every frame and rechecked earlier file hashes after the update and rollback.
- We ran the steps individually on stock Vodka and used the scripted sequence on Bogdy. The original game plugins and all 108 files checked in the original save folders matched their pre-test hashes.
- The [repeatable check](camera-signed.md#keep-the-same-pairing-across-a-desktop-update) uses the emulator network. It does not measure handset Wi-Fi, optical QR scanning, physical keys, Android downgrades or behavior on a fresh Proton profile. One run per stage cannot establish a performance trend.

### Offline manager checks on December 30, 2026

We used the same archives as in the [local package checks](#local-package-checks-on-december-30-2026). All profiles and catalog changes were disposable.

- **aVIary.** We added the 1.0.0 entry to registry snapshot `6e96782` and revised the setup warning about competing plugins. The archive check from `13f9a9d` passed. The registry's pinned tools at `298476f` accepted the community entry and built an index containing all nine prior versions, four screenshots and the new version. The install list contains just the ASI. Apps, Palmshift and TRAP touch remain optional.
- **VIper.** We used the [manager test](../vodka/asi/tests/viper.rs) with `9909168` on Linux for a clean install and upgrades from 0.9.0 and RC1. All three installed the exact packaged plugin, disabled it, restored it on re-enable and removed it. In a separate manual RC1 upgrade on a copied VISE 1.2.2 profile, we enabled Apps, Palmshift and TRAP touch together. Rolling back restored all three scripts and the RC1 plugin byte for byte.
- **PengVIn.** We simulated the stable tag and publication time with the local package. Replacing the 0.9.0 linked entry in a saved catalog preserved its original listing date and left 153 unique IDs, names and library names. We checked the source path, build manifests, archive digest and size. The packaged mod defaults to disabled. The library resolved its dependencies locally, required at most GLIBC 2.35 and exported `pengvin_mod_entry` and the existing `ifruit_phone_v1` SDK entry point.

These checks used saved snapshots. The [release workflow](releasing.md#catalog-updates-after-rc1) still requires a published stable tag, public download checks and verification of the live listings. Manager UI updates and native Windows installations need separate testing.
