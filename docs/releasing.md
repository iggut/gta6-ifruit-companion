# Releasing iFruit Companion

Use a Linux checkout with GitHub CLI signed in to the project, the [Android SDK and emulator prerequisites](../android/README.md#tests), Python 3.11+ with Pillow, the [Vodka cross toolchain](../vodka/asi/README.md), Rust 1.100.1 for PengVIn, Go, Node, zip and GNU binutils. Set JAVA_HOME, ANDROID_HOME and PATH for the local SDK. Set KEYSTORE to the original keystore used by the existing Android build. Never commit the key.

1. Set the next major.minor.patch in [VERSION](../VERSION). Write release notes covering each platform. Use a new tag every time.
2. Run `./scripts/release.py build`. The first sync for a new version increments Android’s versionCode once. Repeat builds retain it. The script checks the pinned signer before replacing the bundled APK, runs the signed emulator suite, builds both desktop packages and all helpers, updates the local catalog and verifies the outputs. Set PYTHON to the Python with Pillow. To also test migration, pass IFRUIT_UPGRADE_FROM with an absolute path to the prior signed APK. Set VODKA_SRC only for a disposable legacy source checkout. See [manager checks](../vodka/asi/RELEASE.md) for additional tests.
3. Review the diff and commit the release files on main. Keep notes outside the tree or commit them before building. Run `./scripts/release.py verify` to repeat package checks. Avoid repackaging individual files in the release directory.
4. Run `./scripts/release.py publish --notes /path/to/notes.md`. This checks the build record, tags and pushes main atomically, uploads only the named assets to a draft, checks their hashes, publishes as latest and compares every anonymous latest download to the local build. If an upload fails, inspect the draft and tag before retrying. Keep published assets immutable.
5. Run `./scripts/release.py remote-check` to repeat the download verification and regenerate manager files under `dist/v<version>/`. Replace only the linked iFruit entry in the PengVIn community catalog with `pengvin-linked.json`. Update the existing VIper listing with the ZIP under `VIper/` and the setup notes for stock Vodka and experimental Suspect Native. PortWatch reads the repository manifest. Append the new version from `aVIary/mods/ifruit-companion.json` to the registry entry, preserving its history and curator fields. Compare the English setup instructions as well. If they still say to close all phone mods, update them from the generated entry while retaining other translations. Verify the catalog after the upstream review. These external review and listing steps are separate from GitHub publication.

### Catalog updates after RC1

Keep [RC1](https://github.com/iggut/gta6-ifruit-companion/releases/tag/v1.0.0-rc.1) immutable. Its tag contains the suffix, but its manifests say 1.0.0. [PengVIn review 447](https://git.gtahub.st/pengvin-community/pengvin-community-mods/pulls/447) explains why the update prompt hid the prerelease status. For the next stable release, compare the release tag, Cargo manifest and lockfile, mod manifest, catalog version, source commit, archive hash and byte size. Preserve the original listing date. The stable listing generator rejects draft and prerelease metadata.

[aVIary review 523](https://github.com/CrumbleCode/aVIary-registry/pull/523#issuecomment-8224364819) confirms there is one update channel. After stable publication check the automated import before updating the existing submission. Leave both catalog submissions unchanged during local qualification.

### Package verification

The standalone Vodka installer compiles the Go relay locally. The release verifier compares the archive’s Go sources, module files, bundled assets and QR license with the checkout. After changing the relay, rebuild the source ZIP along with the other artifacts. The [delivery test](delivery.md#reproducing-the-distinction) exercises the packaged Linux binary separately.

The verifier also checks for the current desktop setup page, download page, browser companion, icon and APK checksum in the Linux and Windows relay binaries and the VISE plugin. PengVIn must contain the matching Linux relay. A mixed build with the earlier Windows relay passed the version, APK and regenerated checksum checks but lacked the [keyboard recovery fix](desktop-pairing.md#keyboard-recovery). The embedded asset check rejected that build. Run the [packaged setup test](development.md#verification) separately to check behavior.

## Check repeat packaging

For a repeat signed build on Linux, set `SOURCE_DATE_EPOCH` to the timestamp of the original DEX file in Unix seconds before running `./scripts/release.py build`. Info-ZIP stores that timestamp in the APK and changing it changes the signature. Keep the same timezone, user and group IDs, file creation mask, SDK and signing key. Without this setting the APK uses the new DEX file time. Always compare the signed files before reusing test results.

With the same checkout, build tools, compiled inputs and pinned signed APK, two packaging runs should produce identical distribution checksums. Run these commands in Bash from the project root. The output folders are separate from the release directory.

```bash
export RUSTUP_TOOLCHAIN=1.100.1
work=$(mktemp -d)
(umask 022 && TZ=UTC bash scripts/package.sh "$work/a")
(umask 077 && TZ=Pacific/Honolulu bash scripts/package.sh "$work/b")
cmp "$work/a/SHA256SUMS.txt" "$work/b/SHA256SUMS.txt"
(cd "$work/b" && sha256sum -c SHA256SUMS.txt)
```

Before the archive changes, two consecutive builds changed the PengVIn catalog checksum and the standalone Vodka kit checksum even when their contents were identical. The tar now uses a fixed timestamp and normalizes access modes. The source ZIPs use the earliest ZIP timestamp in UTC and omit host-specific extra fields. The standalone kit also sorts paths. Staging leaves source timestamps unchanged. The [release tests](../scripts/test_release.py) compare standalone archives under both sets of environment settings.

The local build 46 repeat matched all nine assets. A fresh extraction also passed the PengVIn installer’s status, guided install, remove and rollback checks. This verifies repeated packaging on one build host. It does not cover an independently rebuilt APK, another compiler or a different operating system.

## Verify an upgrade from a previous package

Use two trusted local package directories, each with its original `SHA256SUMS.txt`, Linux mod archive and VISE ZIP. For an installer-managed upgrade they must have different payloads and both must include guided installers. This Linux check executes the installers from those directories. Only use builds you trust independently of the checksum files.

```sh
python3 scripts/test_packaged_upgrade.py "$PREVIOUS_BUILD" "$CURRENT_BUILD" \
  --vodka "$VODKA_APP" --bogdy "$BOGDY_APP"
```

Each optional runner argument points to a folder with the corresponding runner executable, VISE libraries and profiles. The test copies those inputs into temporary profiles. It never starts a game or runs an installer on the input folders. Omit both flags to check only PengVIn.

The test starts with status on a fresh profile. It installs the previous build, upgrades to the current one twice, checks status again, rolls back and reinstalls. Both status checks must leave the profile files unchanged. It then removes, restores and removes the package. At every step it compares the entire active mod or plugin with the expected payload and checks the original runner files, dummy save, settings and unrelated mod files. The packages containing Android builds 55 through 58 passed all three consecutive upgrade tests on PengVIn and on copied stock Vodka and Bogdy inputs with VISE 0.9.8. This covers package operations on Linux. Native Windows, launch and live pairing require separate checks.

### Check an upgrade from a manual copy

Run this additional check with trusted release directories for 0.8.0, 0.9.0 and 1.0.0-rc.1. It tests the first upgrade of a manually copied mod or ASI, including versions that shipped without a setup helper. Only the current installer runs. Each directory must contain both original archives and their checksum list.

```sh
python3 scripts/test_packaged_upgrade.py "$PREVIOUS_BUILD" "$CURRENT_BUILD" --manual \
  --vodka "$VODKA_APP" --bogdy "$BOGDY_APP"
```

The test extracts the earlier PengVIn tree or copies its VISE plugin into each temporary profile. It checks status, uses the earlier tarball with `--previous` on PengVIn or the explicit `upgrade-manual` action for VISE, then repeats the regular install, rollback, reinstall, removal and restore checks. The input folders stay outside the temporary profile. For a release with its own installer, run the regular test too. See the [build 65 upgrade results](installer-recovery.md#upgrading-from-rc1).

The December 29 build 67 packages with keyboard recovery passed the manual upgrade sequence on disposable Linux profiles for PengVIn, stock Vodka and experimental Bogdy from each of 0.8.0, 0.9.0 and 1.0.0-rc.1. The regular managed sequence also passed from RC1 and the preceding local build. VISE rejected a manually copied unpublished development plugin. Use the manager that installed such a plugin. These checks cover installation and recovery, leaving gameplay and native Windows to separate tests.

### Build 69 package checks

Two local packaging runs with different file creation masks produced matching checksums for all nine artifacts. The Linux relay served the exact signed APK. Chromium checked keyboard access, code expiry and replacement, dashboard recovery and operation with Android unavailable.

We ran the upgrade script on disposable Linux profiles for PengVIn, stock Vodka and experimental Bogdy. Each profile passed all five upgrade paths below, including the repeat install, rollback, removal and restore checks. The test checked file hashes for unrelated data, including a sample save.

| Original installation | Packages checked |
| --- | --- |
| Guided installer | 1.0.0-rc.1 and local build 68 |
| Manually copied release | 0.8.0, 0.9.0 and 1.0.0-rc.1 |

A manually copied **unpublished** build 68 plugin has no VISE installer receipt or recognized release hash. Both Vodka and Bogdy rejected status, install and manual upgrade for this copy and left the profile files unchanged. A build 68 installation with its installer receipt upgraded successfully. These checks used copied runner files and did not start the games or exercise native Windows.
