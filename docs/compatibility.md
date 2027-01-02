# Runner compatibility · 1.0.0 preview

**Use stock Vodka or PengVIn for normal play.** On Windows runners (`vodka.exe`, `victory-amd.exe`, `suspect-native.exe`), the same DLL operates either as a **VISE plugin** (`plugins/ifruit-companion.asi`) for full VISE mod integration or **standalone** (`version.dll` with `WINEDLLOVERRIDES="version=n,b"` on Proton; placed in `native/version.dll` on Suspect Native 3.3.1+ where the game launches from `native/suspect-native.exe`, handled automatically by `install.py`) with zero VISE dependency or runner patches; standalone mode automatically yields whenever `vise_core.dll` is present (same or parent directory) or loaded. PengVIn runs natively via `pengvin-mod` and integrates optionally with VISE when installed. The 1.0.0 label identifies a local test build. See [VISE and standalone setup](../vodka/asi/INSTALL.md) or the [PengVIn setup guide](guide.md#pengvin). Keep a backup outside the active plugins directory and use a separate profile for testing. An existing manual installation stays under your control.

See [camera-free Android setup](guide.md#pair-android-without-a-camera) and the [Fold7 Wi-Fi checks](desktop-pairing.md#fold7-over-router-wi-fi) for PengVIn and stock Vodka.

Current browser clients also show [speed and directions on standby](web-driving.md) when the game supplies vehicle readings. See [video recovery and browser checks](browser-video.md) for Chromium, Firefox and WebKit on Linux and [background and return on Fold7](browser-video.md#fold7-background-and-return-over-wi-fi) in an isolated Android WebView.

See [changing the browser and installer port during play](web-port.md) for the game-managed relay on both runners.

Both packaged plugins now identify the returning portrait after Camera closes. See the [Fold7 and desktop control tests](control-routes.md) for the supported screen transitions and the limits of this check.

The [three-minute Camera Pro recordings](long-recording.md) checked both phones on stock Vodka, including how the game handles a recording beyond the PC copy limit.

The [Camera Exit checks](camera-exit.md) count game inputs when a player taps Exit twice. They also cover a missed first press on PengVIn and the longer single press used there. The [single-Exit recording tests](camera-exit-recording.md) and [build 52 double taps during recording](camera-double-record.md) cover both phones on PengVIn and stock Vodka with the Android preview.

The [Vodka Exit measurements](vodka-control.md) cover faster confirmation after closing Camera with the stock VISE plugin. See the [first-tap checks](bogdy-wake.md) and the [faster wake path on stock Vodka and Bogdy](selection-wake.md) for input timing and remaining limitations.

[Build 73 preview recordings](long-recording.md#redmagic-build-73-on-both-runners) on REDMAGIC decoded completely. In the first 180 seconds, stock Vodka had 39 gaps over 250 ms and PengVIn with the iFruit renderer had 63. The [build 63 recording comparison](camera-rc1.md) covers eight in-game captures on PengVIn and stock Vodka with Fold7 and REDMAGIC. The [VISE startup notes](vise-startup.md#when-startup-stops-during-phone-setup) cover a fresh Proton profile that needed a retry.

## Suspect Native

The experimental Suspect path is scoped to `suspect-native.exe` and the verified retail 1.0.2.1 title layout. Suspect can use a dedicated phone action instead of depending on a D-pad Up binding. Companion submits that action only when the focused game has released input and the player can open the handset. Phone navigation uses the SDL virtual controller.

On Suspect Native 3.3.1 with Proton Experimental, VISE 1.2.6 and SDL 3.4.20, the loopback browser protocol passed single-use QR pairing, remote wake on foot, live portrait JPEG, positional touch and stowing. The same check passed after a checked install into a second mod configuration with the existing VISE plugins and scripts enabled. VISE logged exceptions during startup in the modded run and gameplay continued. Native Windows, Android over Wi-Fi, Camera Pro, Gallery, driving and third-party phone apps still need testing.

## What has been tested

[Build 56](camera-progress.md) covers the PC recording limit and transfer feedback on Android. The [packaged upgrade and rollback check](releasing.md#verify-an-upgrade-from-a-previous-package) exercised build 55 and 56 on Linux in separate profiles for PengVIn, stock Vodka and experimental Bogdy. The tests used copies of runner files and synthetic user data. For live gameplay with both phones see the [build 55 interruption study](camera-resume-live.md).

| Host | Live controls and Camera | Android tile and streaming | Dashboard and recording | Installation |
| --- | --- | --- | --- | --- |
| PengVIn, Linux | [Build 73 on REDMAGIC with and without the renderer helper](phone-mods.md#pengvin-search-on-build-73). [Recording pauses on the unmodified build](long-recording.md#four-minutes-without-the-renderer-helper). | [Router Wi-Fi trials](flight-video.md) on Fold7 and REDMAGIC | [Driving](driving.md#live-driving-checks--build-26) and [vehicle switches](vehicle-switch.md) on both phones. 66 live Camera Pro clips in builds 20, 21, 22, 25 and 28. Four more with the [packaged relay](camera-embedded.md). | [Guided archive install](guide.md#pengvin), upgrade, rollback and removal verified. Both phones reconnected on [build 44](pengvin-setup.md#two-game-sessions). [Live RC1 upgrade and rollback](pengvin-setup.md#manual-rc1-upgrade-in-gameplay) used emulated Android. |
| Stock Vodka 0.9.0-rc.2, VISE 0.9.8 | Prior physical handset tests | Same Wi-Fi study | [Driving](driving.md#live-driving-checks--build-26) and [vehicle switches](vehicle-switch.md) on both phones. 70 live Camera Pro clips in builds 20, 21, 22, 25 and 28. Four more with the [packaged relay](camera-embedded.md). | [Manual RC1 upgrade and rollback in gameplay](installer-recovery.md#playing-after-an-rc1-upgrade) with Android 16 in an emulator. |
| Stock Vodka 0.9.0-rc.2, VISE 1.2.2 | [Phone Wallpaper and PhoneComms on Fold7 cover and REDMAGIC](phone-mods.md#vise-122-on-stock-vodka), [Apps and Palmshift on REDMAGIC](phone-mods.md#apps-and-palmshift-on-stock-vodka) | [In-game tile setup, privacy and Back](vise-startup.md#stock-vodka-with-vise-122). Handset video upload unverified. | Untested on this bundle | Local VISE ZIP on Proton. Upgraded an isolated profile from 1.2.1. |
| Stock Vodka 0.9.0-rc.2, VISE 1.2.1 | [Phone Wallpaper and PhoneComms on Fold7 and REDMAGIC](phone-mods.md#phone-wallpaper-on-stock-vodka) | Untested on this bundle | Untested on this bundle | Local VISE ZIP on Proton. Separate profile, checked install and removal. |
| Bogdy VIctory AMD fac3da1a, VISE 0.9.8 | 1.0.0 phone, touch, on-foot camera, saved photo, Gallery, reconnect and Back | [Both preview apps paired in game and streamed over Wi-Fi](bogdy-wifi.md). | Live guidance on both phones. Four earlier recordings with long frame gaps. [Build 38](installer-recovery.md#recording-in-bogdy) saved four more recordings and all four requested PC copies. | Checked installer, standalone and embedded relay in a copied profile. [Live RC1 upgrade and rollback](installer-recovery.md#playing-after-an-rc1-upgrade) with emulated Android. Experimental. |
| [Suspect Native 3.3.1, VISE 1.2.6](#suspect-native) | Experimental browser pairing, wake, portrait video, touch and stow on Proton | In-game tile registered. Physical handset tests pending. | Untested | [Separate Native profile](../vodka/asi/INSTALL.md#suspect-native) |
| VIvidia, VISE 0.9.8 | Failed during loading | Untested | Untested | **Unsupported.** Installer rejects `victory.exe`. |
| Standalone Vodka 0.9.0-rc.2 | [Gallery on both phones](#snapmatic-gallery-on-fold7-and-redmagic) | Game to phone only, no VISE GameUI Android tile | Dashboard and recording unverified | [Source kit instructions](../vodka/README.md) |

The [build 43 recording comparison](camera-review.md) used local PengVIn and Vodka footage on both handsets. It covers the Android player and the Linux relay. The [signed build 51 check](camera-signed.md) covers live capture, comparison and draft recovery in Android 16 emulation against both packaged games. Five optional tests also passed with locally installed game media and private copies of the supported VISE scripts. These exercised the media reader, revision fallback, catalog adapters, ViceGarage startup and the garage family in the Luau test harness. They do not establish compatibility with other mod revisions or loaders.

The [live Camera Pro trials](camera-pro.md#live-viewfinder-cadence--100-preview) used the packaged plugins and relay from `eff40bf` with separate Android previews from build 20 on Fold7 and REDMAGIC. Across the [recordings](clip-live.csv), PengVIn had 124 gaps longer than 250 ms and stock Vodka had 211. These counts include solo and paired recordings. After [testing per-viewer pacing with replayed footage](camera-pro.md#same-sequence-wi-fi-replay), [build 21 live trials](camera-pro.md#live-confirmation-on-both-games) added eight clips per game with both handsets recording at once. [These recordings](flow-live.csv) included 62 gaps over 250 ms on PengVIn and 75 on stock Vodka. Different quality presets, trial counts and Wi-Fi conditions prevent a direct comparison with build 20.

The [build 22 camera comparison](camera-pacing.md) added 12 live clips per game with packaged plugins, a test relay and separate handset previews. Both experimental policies had drawbacks. The packaged relay retained the existing pacing policy.

The [build 25 TCP comparison](camera-tcp.md) added 12 live clips on PengVIn and 16 on Vodka with the packaged plugins, a test relay and separate Android previews. Both phones recorded and saved all clips. One Vodka pair had incomplete socket measurements. The original clips remain in the report alongside the repeats. The release relay retains the system TCP default.

The [build 28 live recordings](camera-clock.md#live-game-recordings) used the packaged plugins and Linux relay with separate handset previews. Twelve movies per game passed full decoding. Of 145 pauses over 250 ms, 143 spanned pictures visible in the desktop stream that the handset reader missed.

The [camera JPEG follow-up](camera-jpeg.md) added eight movies per game using the same Android build 28 preview and updated game packages. Both phones decoded the new streams. The Bogdy profile, legacy source kit and browser clients were outside this comparison.

The [build 22 dashboard checks](driving.md#foldable-layout-checks--december-28-2026) used a signed APK in emulation and separate previews on the two phones with simulated telemetry. A test with a previous companion build does not qualify the 1.0.0 release. The studies linked above distinguish preview APKs from signed packages. In a [build 69 Fold7 preview](camera-pro.md#build-69-on-a-physical-fold7), one Wi-Fi replay verified Volume Down during a photo prompt on the cover. Another recorded through opening the phone. A live game recording across both displays, long sessions, additional hosts and cross-runner parity remain release checks. See the [milestone criteria](roadmap.md).

The [build 27 save tests](camera-pro.md#blocked-saves-and-finalization--build-27) used the signed APK in Android 16 emulators. An in-place upgrade from build 26 retained pairing, playback, recording details and the original MP4. The [build 28 recording tests](camera-clock.md) also verified a signed 27 to 28 upgrade in emulation and measured both handset previews against replayed footage. The [build 46 recovery checks](camera-recovery-46.md) cover a signed upgrade from 45 in emulation and recovery after renaming a movie in the separate previews on both phones. The installed apps on the physical phones were left in place.

## Snapmatic Gallery on Fold7 and REDMAGIC

On December 30, 2026, each game ran with a private copy of its title storage. Fold7 and REDMAGIC each ran Android 17 and the separate build 73 preview. We tested one phone at a time. Each run started with a fresh pairing over router Wi-Fi using HTTPS. ADB drove the test without forwarding or reversing any ports.

| Host | Records listed and decoded | Companion binary SHA-256 prefix |
| --- | --- | --- |
| PengVIn 0.3.3, local build of `8462b442` with VISE 1.2.2-pengvin.2 and Palmshift 2.0.0-pengvin.1 | 64 of 64 | `4ad42cafdbb3` |
| Stock Vodka 0.9.0-rc.2 with VISE 0.9.8 | 10 of 10 | `80a865906de7` |
| Standalone Vodka built from `1066fa2b1815` without VISE | The same 10 of 10 | `44a04ca8f13b` |

The authenticated Gallery response contained a `photos` array. Every photo request returned the exact JPEG embedded in the matching game record. Each download decoded at 960 × 536 or 536 × 536. On both phones, the count matched the host and tapping the first thumbnail opened the matching filename. We compared the displayed image area with the original, resizing both to 112 × 80 for comparison. The mean absolute difference stayed below one level per channel on a 0–255 scale.

This check covers the Companion viewer with existing photos. New photo creation and exporting to Android storage remain unverified for this change. Loading Palmshift alongside Companion does not exercise its menus. The standalone executable lacks the VISE Android tile, PhoneComms integration and automatic native call protection.

## Gallery downloads and Gallery Exporter

**Browser selection.** The previous relay could show photo A under photo B’s filename if A arrived late. The regression test holds A until B is visible, releases A, then compares the viewer pixels to both thumbnails. Chromium 159, Firefox 153 and WebKit 26.5 all reproduced the mismatch. With the updated relay all three kept B selected, saved its exact JPEG and filename, navigated back to A and closed the viewer by keyboard. Both images together required two photo requests. The controls fit at 320 × 568 and 740 × 320. Run [the browser checks](../scripts/test-web-engines.cjs) against a packaged build to repeat the test.

**In game.** We loaded stock Vodka 0.9.0-rc.2, VISE 0.9.8, Companion ASI `2c946b647e63` and [Gallery Exporter 1](https://github.com/kzolka/GalleryExporter/releases/tag/v1) DLL `27266555b9d5` in an isolated Proton profile. The identifiers are SHA-256 prefixes. Each Linux browser opened the live game's Gallery over loopback, decoded all ten thumbnails and downloaded ten distinct JPEGs. Every download matched its original game record. This covers desktop browsers. See the separate [handset checks](#snapmatic-gallery-on-fold7-and-redmagic) for Wi-Fi.

**PC exports.** The exporter loaded but wrote zero files with Vodka’s default Local AppData storage. [Version 1](https://github.com/kzolka/GalleryExporter/blob/5900a0acba0308ee3bddb8ec272d47205c33d86e/GalleryExporter.cpp) searches Roaming AppData. A relative link to the copied storage folder let it export all five GA811 records. The five GA411 records stayed visible in Companion but the exporter skips them by design. Adding a GA812 test record during gameplay produced a sixth JPEG identical to Companion’s copy. The test used a copy under a new record name, so it does not measure shutter-to-export time.

**Packaged setup.** On a second clean prefix we ran the [optional helper](../vodka/asi/INSTALL.md#gallery-exporter-1-on-proton) twice before launching. The same five photos exported at startup. The new record appeared in both apps. Disabling the link twice after exit left all eleven records and six exported JPEGs byte-for-byte intact. This applies only to default Vodka storage under Proton. Native Windows, custom profiles, other runners and other exporter versions have not been qualified.

## First installation and pairing · build 41

[Setup and upgrade checks](setup-41.md) cover the packaged Linux relay, Chromium with and without an Android listener, and a signed Android 16 upgrade from build 40.

## Android reconnect after an update · build 40

If you already paired, open iFruit from its icon after updating. It should reconnect with saved access. A fresh QR link still asks you to confirm **Pair this phone**.

Both handset previews reopened a used pairing request after an in-place update from build 39. Force-stopping the app hid the failure. On REDMAGIC, Android restored the QR launch with CLEAR_TASK before delivering the normal launch. When an already configured app receives a plain launch after such a restoration, build 40 can dismiss the untouched request and reconnect. Opening setup, touching the screen or starting pairing cancels this behavior. The app never redeems the restored code automatically.

We installed corrected previews over the affected builds on both handsets. Both reconnected over router Wi-Fi. After opening a fresh pairing link, switching apps and reopening iFruit, both retained confirmation and paired after the tap. The installed user apps were left in place.

The [Android 16 test](../android/tests/share_emulator.py) separately upgraded signed build 39 to signed build 40 without a preparatory force-stop. Saved access worked. Because the emulator does not always restore the QR launch, the test also explicitly replays the observed launch sequence and checks a fresh proposal across app switches.

## Manual VISE upgrades

For a plugin you copied yourself from the original 0.8.0, 0.9.0 or 1.0.0-rc.1 ZIP, use [upgrade-manual](../vodka/asi/INSTALL.md#which-upgrade-should-i-use). The [December 29 checks](installer-recovery.md#manual-upgrade-from-080) used 0.8.0 on copies of stock Vodka and Bogdy. The [0.9.0 check](installer-recovery.md#manual-upgrade-from-090) used a disposable runner fixture on Linux. The [build 65 checks](installer-recovery.md#upgrading-from-rc1) include RC1 manual copies and installer-managed upgrades. For profiles managed by another tool, use the original manager.

## Installation evidence · December 28, 2026

The installer ZIP includes an optional Python installer. It checks the x64 file headers, the VISE 0.9.8 bundle layout, both retail profiles, common conflicting mods and the packaged plugin digest. Check the ZIP against the distribution checksums before running it. The embedded digest detects mismatched files after extraction. It cannot authenticate the archive itself.

In separate Linux folders for stock Vodka and Bogdy, we used the installer with the previous 0.11.0 ASI as a managed fixture. We installed the 1.0.0 ZIP's plugin, restored 0.11.0 byte for byte, upgraded again, removed the plugin and restored it from backup. Each profile retained the hashes of all 158 checked files in the copied game data and local pairing directories. The 0.11.0 installer fixture was created for this test. An actual older manual install is treated as unmanaged. Native Windows installation and mod-manager upgrades still need testing.

The [guided setup and interruption tests](installer-recovery.md) used two managed 1.0.0 builds on both profiles. A completed rollback now consumes the undo step, even after an interruption. The updated Bogdy profile also ran Camera Pro over Wi-Fi before removal and restoration.

The [mixed-case installer checks](installer-recovery.md#windows-names-and-redirected-output) covered the extracted ZIP in Linux Python and Windows Python under Wine. All 12 interrupted file changes across the four test profiles resumed. The [repeat packaging check](releasing.md#check-repeat-packaging) matched all nine asset checksums.

[Build 69 on fresh Proton profiles](vise-startup.md#fresh-proton-profiles-with-build-69) reached gameplay and a moving Camera view on three stock profiles on the first attempt. Two of three Bogdy profiles needed a retry. One stalled before any ASI was mapped and one after all six loaded. Four follow-up [Bogdy launches](vise-startup.md#bogdy-controls-with-and-without-ifruit) reached rendering with or without the plugin. The revised local VISE installer warns about stale logs and can check whether desktop setup is responding with the expected APK. Bogdy remains experimental.

The [startup check](vise-startup.md) distinguishes plugin loading, touch support, gamepad readiness and Android tile registration. The two earlier stalls did not recur in 16 warm starts. In [four further launches](vise-startup.md#starting-with-empty-caches), stock Vodka and Bogdy reached gameplay in about seven minutes each with empty caches. Repeat launches took 88 and 37 seconds respectively. Linux and Windows Python under Wine agreed on all 28 saved log snapshots.

The [installer tests](../vodka/asi/tests/installer.py) cover interrupted swaps, unrecognized plugins, changed files, corruption, symlinks, conflicting mods, unsupported hosts and retail image mismatch. Repeat with `python3 vodka/asi/tests/installer.py`.

## Additional runner results

The initial private sessions used retail Series X 1.0.2.1, Proton Experimental, a Radeon RX 7900 XTX and copied saves. The installed runners, VISE files and saves were left in place. The initial tests used the package’s Linux relay on loopback because another service owned the default port. The later [physical handset runs](bogdy-wifi.md) used Bogdy’s embedded relay on a private Wi-Fi address.

### Bogdy

The private profile used a copy of VISE 0.9.8 in place of the installed profile's 0.7.1. Cold starts spent extended time building pipelines. Using the runner's copied shader cache and matching D3D12 libraries restored cache reuse. Frame generation was disabled. The host reported positional touch, the SDL3 virtual controller and the plugin ready.

The first camera tap from the parked truck timed out. On foot, a short tap selected Gallery without opening it. A longer press opened the page. The [live test](../vodka/asi/tests/live.py) now allows 1.5 seconds after wake, holds touch for 180 ms and waits for the Gallery thumbnail. This demonstrates the tested interaction, not the minimum required timing.

The completed run checked browser QR redemption and replay rejection, authenticated WebSocket changes, signed APK bytes, wake, live frames, Camera by touch, controls, a thumbnail, multi-level stow, reconnect and queued buttons. It counted 181 JPEGs before reconnect. Two on-foot camera runs created two new pairs of photo records in the copied save. The Gallery had too few photos to scroll, so we used `IFRUIT_TEST_SMALL_GALLERY=1`. The normal scroll assertion remains enabled by default.

We opened the Android tile by touch, verified active status, decoded its in-game pairing QR and closed it with Back. Separately, the [QR test](../vodka/asi/tests/pair_tile.py) verified pinned TLS, one-time redemption, replay rejection and authenticated status against the packaged Linux relay with a simulated game endpoint. The [build 27 follow-up](bogdy-wifi.md) verified game-to-handset redemption, replay rejection, direct D3D12 presentation and both directions of video on the Fold7 and REDMAGIC. It used a warm shader cache, a custom Android port and a separate preview on each handset. A [later wake test](bogdy-wake.md) covers first taps on foot. Cold startup, vehicle input and recording cadence remain open.

### VIvidia

The first profile stayed at player selection while compiling pipelines. A second start with a copy of VIvidia's cache and its matching GE-Proton11-14 D3D12 libraries reached the loading scene. The game logged a successful VISE image match, positional touch and virtual controller registration. It failed before free roam.

At 05:15:56 EST the kernel recorded a graphics ring timeout in the game's `vkd3d_queue` thread. At 05:15:58 the ring reset succeeded and the runner reported device removal (`0x887A0005`). The game exited. The evidence does not isolate the runner, graphics driver or plugin as the cause. Do not retry this combination on a working desktop. Requalification needs an isolated machine and a runner-only baseline.

## Local build identities at commit `1e890ab`

| Component | SHA-256 |
| --- | --- |
| 1.0.0 ASI tested in both additional runners | `09510d0a09d75eb589f8891cd29af44564c6efd13592f109893aad248781c7a9` |
| Stock Vodka EXE in installer fixture | `15df4824b8451fc75212da390316c91529d7ffc4aea17f96cdf0367e9f4b7ccb` |
| Bogdy EXE | `c65f9bd6954e8eb4e6e6829306ce56f2aef4939e7f18e5d30e713796220a34aa` |
| VIvidia EXE | `21bf5dd21a9e24098bad00b6290ffe647f1ed00cd4fd069efbe147eaac2f8c60` |
