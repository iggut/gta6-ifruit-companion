# Companion 1.1.0 in-game checks

Both runners used separate game profiles and copies of the same save. The companion ran on a physical REDMAGIC 9 over Wi-Fi and in Chromium. The Android preview used the release app code with its own package name and signing key so the installed app and pairings stayed intact.

| Check | PengVIn on Linux | Stock Vodka under Proton |
| --- | --- | --- |
| [Phone-kit](phone-kit.md) | Opened Wallet and Gallery from Apps | Opened Wallet and Gallery from the home screen |
| Wallet | Selected Withdraw and $1,000 | Selected Withdraw and $1,000 |
| Gallery | Selected Settings, switched Alerts off and moved the slider | Selected Settings, switched Alerts off and moved the slider |
| [Android GPS](interactive-gps.md) | Chose Food and confirmed a 372 m destination. Cleared the pin. | Filtered for Food, confirmed the same destination and cleared it. |
| Browser GPS | Searched places, set and cleared a pin, zoomed, cancelled and confirmed another point | Passed the same sequence |
| [Desktop devices](device-management.md) | Renamed and revoked one of two live clients, then revoked the active REDMAGIC stream | Passed the same sequence |

## What changed in the game

The route to Food measured 662 m on the road. On both runners the phone showed a left turn in 61 m and another left 18 m later. The game HUD showed the destination 0.23 miles away in a straight line. These pictures show the same test on each runner.

| Runner | Android GPS | Game HUD |
| --- | --- | --- |
| PengVIn | <img src="images/110/pg-food.jpg" width="155" alt="PengVIn directions on Android" /> | ![PengVIn route and HUD](images/110/pg-food-hud.jpg) |
| Vodka | <img src="images/110/vod-final-gps.jpg" width="155" alt="Vodka directions on Android" /> | ![Vodka route and HUD](images/110/vod-final-hud.jpg) |

## Touch and pairing

PengVIn initially reused a previous Wallet image when changing the amount and opening Gallery. The renderer now varies its image dimensions and crops back to the phone canvas. A clean restart reproduced the intended changes in both apps. The amount selector changed the label. No transfer was submitted.

| PengVIn Wallet | PengVIn Gallery | Vodka Wallet | Vodka Gallery |
| --- | --- | --- | --- |
| ![Amount](images/110/pg-fixed1.jpg) | ![Controls](images/110/pg-controls.jpg) | ![Amount](images/110/vod-final-wallet.jpg) | ![Controls](images/110/vod-final-gallery.jpg) |

The Android app kept separate names for two games at the same address. An unsuccessful switch left the current entry intact. After restarting PengVIn, the saved entry reconnected without a new code. Forgetting Vodka left PengVIn intact.

On each desktop, revoking a test pairing closed its socket and rejected its next status request. The other socket answered a new ping and retained HTTP access. Revoking the active REDMAGIC pairing stopped the live picture and displayed a pairing rejection on [PengVIn](images/110/pg-revoked.jpg) and [Vodka](images/110/vod-revoked.jpg).

Two earlier Android attempts needed a fresh code and left extra records on the disposable desktop. The trigger was not isolated. The Android confirmation check now uses a separate connection and retries an interrupted status read once. A transport test drops the first read and checks that a 403 never retries. A pairing POST is never replayed. The updated preview paired successfully on the first attempt with each runner. If setup still fails, compare the saved references with the desktop list and revoke unused pairings.

The last change in the parked test affected pairing only. The live tests used the updated preview on both runners. Vodka loaded the desktop build from just before the APK was repackaged. PengVIn also ran the rebuilt archive.

## Coverage limits

The test covered two upstream phone-kit 0.3.0 examples with the optional Linux renderer. Custom canvases, unrelated mod combinations and native Windows were outside this run. The vehicle was stationary in these checks. [Later driving tests](voice-driving.md) cover movement, rerouting, offline voice playback and the downloaded game map on both hosts. The tests used private pairing links. They did not exercise the handset camera scanner.

## Build 75 follow-up

After the [navigation drives](voice-driving.md) we launched both rebuilt plugin packages with the Android preview matching build 75. We used temporary game profiles and an isolated Android app ID.

| Check | PengVIn | Vodka under Proton |
| --- | --- | --- |
| [Camera Pro](camera-framing.md) on foot | Cinema, horizon lock and rule of thirds | Glide, horizon lock and golden ratio |
| Clean viewfinder | Hid controls, panned by touch and restored the controls by tapping | Same result |
| [Optional phone alerts](phone-alerts.md) | Generic on-screen tip appeared and a second immediate signal was rejected | Same result |

The camera guide followed the square game image when we hid the controls. The regular build changes how the game responds to aiming input. We did not measure physical horizon drift or try the separate ARCore build on a phone. The preview APK built successfully. [Simulated tracking tests](../android/arcore/tests/) verified that a lost pose cancels queued movement even if tracking recovers before the next UI update. Repeated frame times stop the tracker after 15 seconds without fresh data when the frame loop is still running.

For the alerts test we installed the optional script in each test profile and sent a synthetic signal over a securely paired connection. Both games displayed **Phone notification**. On the REDMAGIC we opened the permission explanation and cancelled. We did not grant access to personal notifications. The later end-to-end runs below used disposable emulators as the Android notification sources.

The packaged relay also passed the Chromium setup checks for map capture with a synthetic frame, capture-track shutdown, preview, discard, file selection, approval and removal. The actual game checks used the screenshot path. We inspected the signed APK and four distribution archives for accidental inclusion of the test map images.

The signed APK also passed `android/tests/handset_emulator.py` on a disposable Android 36 emulator. Three locked-screen calls woke the display, updated and closed. Two messages from one sender stayed on the same private notification card, while a second sender had a separate card. The emulator's 8 Hz motion test measured 122.1 counts of total movement with stabilization and 611.3 without. This comparison used synthetic gyro input.

On build 83, [the handset test](../android/tests/handset_emulator.py) used a [test-only listener](../android/tests/phone-alert/HistoryProbe.java) on a disposable Android 36 emulator. It checked the private notification flag and the exact sender, order and text of synthetic messages. After three locked calls, the listener dismissed one conversation. The next delivery started a fresh card for that sender and retained both messages for the other sender. Only fixture match results were logged. The listener is compiled separately from Companion and does not ship in the APK.

The [sharing check](../android/tests/share_emulator.py) started two single-app shares of a synthetic grid on a separate Android 36 emulator. During the second share we tapped **iFruit privacy** in Quick Settings. The relay received the stop command, Android released the projection, and the notification disappeared. Tapping the idle tile did not restart the frame stream. The game tests below check when the picture disappears from the in-game screen.

The [notification listener check](../android/tests/phone_alert_emulator.py) used two signed test senders on a fresh Android 36 emulator. Granting notification access alone stayed silent. The selected sender produced a single `{"t":"phone_alert"}` with no content. The wrong app, old, ongoing or grouped posts, a withdrawn offer and an immediate duplicate produced no signals. Revoking and granting access again or leaving and returning to Companion required a fresh choice. The test exercised Android's real listener with system commands for the permission changes.

## Android privacy controls in both games

On December 31 we paired the signed Android 1.1.0 APK (build 75) with the packaged plugins on PengVIn and stock Vodka under Proton. Each run used its own Android 36 emulator and a new copy of the test save. Both games were in free roam. No personal notification access or physical camera was used.

| Action | PengVIn | Stock Vodka |
| --- | --- | --- |
| Stow the phone and select one Android sender | **Alerts** changed to **Stop** | Same |
| Post from the other app | No tip | No tip |
| Post from the selected app | **Phone notification** appeared | **Phone notification** appeared |
| Post again immediately | One tip remained, then disappeared | Same |
| Share the test grid with the Android tile open | Changing frame numbers and moving grid | Same |
| Tap **iFruit privacy** in Quick Settings | Android stopped projection, the notification disappeared and the game showed **Ready to share** | Android stopped projection and cleared the notification. The game briefly retained the last frame, then showed **Ready to share** |

The two [synthetic sender apps](../android/tests/phone-alert/AlertPost.java) posted through the Android notification manager. We opened Android Settings from Companion and used the emulator’s notification command to grant and revoke access. The selected app’s synthetic title and body did not appear in either game. Separate [listener tests](../android/tests/phone_alert_emulator.py) check the exact WebSocket message and suppression rules. Both test pairings were revoked after use.

For screen sharing we selected only the [moving grid](../android/tests/share-grid/) in Android’s system prompt. We repeated the stop test on Vodka to time the last frame. Sixty samples of the in-game display covered the stop and the next 3.5 seconds. Measured from issuing the Android tap command, the projection and notification were gone by 208 ms. The last sample showing the grid finished at 219 ms and the first idle sample finished at 299 ms. All further samples stayed idle. This was one local emulator run. It does not establish a delay bound for physical phones, congested Wi-Fi or a disconnected PC.

### Stop during an upload

We then changed the native relay to cancel outstanding uploads when the owner stops sharing or loses access. A [local transport test](../pengvin/ifruit-companion/native/android_stop_test.go) held the game’s response open while Android queued a second picture. Before the change, Stop timed out after two seconds. With the fix, ten repetitions each of the single-picture and queued-picture cases passed under the Go race detector. The 20 Stop responses took 12–17 ms on loopback, rounded to whole milliseconds. A delayed Stop and another phone’s request both left the next share running.

We repeated the moving grid check in both games with the rebuilt relay and signed Android build 75. PengVIn used the matching Linux relay and Vodka used the relay inside the VISE plugin. We sampled a region of the in-game tile 63 times in each run and checked the frames before and after Stop. Times start when the test issued the Quick Settings tap over ADB.

| First observation after Stop | PengVIn | Stock Vodka |
| --- | ---: | ---: |
| Android projection and notification both gone by | 232 ms | 373 ms |
| First sample of the idle tile completed at | 272 ms | 289 ms |
| Last sample, still idle | 3.599 s | 3.787 s |

The Android status query and display sampling ran independently. Each time is an observation in a single emulator run. Only the transport test deliberately stalled the connection.

## ARCore virtual camera

On December 31 we ran the optional [AR preview](../android/arcore/) based on build 75 with ARCore 1.58.0, an Android 13 x86-64 AOSP image and Android Emulator 36.3.10. We used the emulator’s rear VirtualScene camera and disabled the front camera. A simulated game received aim commands through the native relay on camera route 49 with the regular gyro off. This check used no physical camera.

Denying permission left the camera off. Granting it also left the camera off until a fresh opt-in. We opened three sessions. **Stop**, leaving the app and changing away from the game camera each closed the virtual camera. Returning to the app required another opt-in.

In the first run the horizontal movements panned in the expected direction. Both vertical movements produced negative vertical input. We repeated the test with three seconds to settle, two seconds at rest and a pause between movements. Each movement requested 0.20 m/s for about one second. The [148 recorded commands](camera-ar-emulator.csv) use local receipt times relative to each movement. The table sums input during the movement and the next 0.8 seconds. The CSV also includes the next 1.2 seconds of rest.

| Virtual movement | Horizon lock | Commands | Horizontal input | Vertical input |
| --- | --- | ---: | ---: | ---: |
| Right | Off | 11 | 112.13 | −15.58 |
| Left | Off | 12 | −358.67 | −25.77 |
| Up | Off | 12 | 138.86 | −165.77 |
| Down | Off | 11 | 132.09 | 96.36 |
| Depth | Off | 13 | 135.83 | −68.53 |
| Right | On | 17 | 177.34 | 0 |
| Up | On | 10 | 89.70 | 0 |

The second run got all four directions right. Horizon lock held vertical input at zero across all 47 commands in the two locked movements and their pauses. **Drift remains unresolved.** Before the first movement, the two-second rest alone produced 15 commands totalling 84.16 horizontally and −34.18 vertically. Depth movement produced unwanted pan. Test a stationary physical handset and deliberate movements before relying on AR for a shot.

## Additional compatibility checks

On this branch, `bash scripts/check.sh --mod-replays` passed all five optional VISE cases, including ViceGarage startup and the Grand Land Lord adapter. The local replay also exercised the VISE phone protocol, generic notification signal and ViceNet scripts for versions 2.2.3, 2.2.40 and 2.3.2. These checks used [local test inputs](development.md#replay-pengvin-phone-mods) without an active game or ViceNet service.

The [iPhone simulator](ios.md#iphone-simulator) passed all 28 tests with Xcode 26.6. No physical iPhone was paired in these game sessions.

## Phone-kit control checks on the Fold7

On 31 December 2026 we tested the packaged adapter from `3179ac3` on PengVIn and stock Vodka under Proton. Each used VISE, phone-kit 0.3.0, a separate renderer and a private copy of the save. The Fold7 ran the build 83 preview. The [Controls fixture](../phonekit/fixtures/controls) has no game actions. To repeat, follow [the renderer instructions](phone-kit.md) and pass the absolute path to that one directory after `--apps`.

1. Open **Controls** from the in-game phone. Both vertical sliders start at 50.
2. Tap a quarter of the way down each track. The left slider should read 25 and the reversed right slider 75.
3. Tap **Original**. Focusing the checkbox changes its label to **Changed**. The original tap must leave the box unchecked.
4. Tap **Normal**. Only that box should be checked, as shown below.
5. Tap **Changed** on the updated page. Both boxes should now be checked.

| PengVIn | Stock Vodka |
| --- | --- |
| <img src="images/110/pg-kit-labels.jpg" width="180" alt="PengVIn shows 25 and 75 with only Normal checked"> | <img src="images/110/vod-kit-labels.jpg" width="180" alt="Vodka shows 25 and 75 with only Normal checked"> |

Both runners passed the sequence. The [browser suite](../phonekit/test_adapter.py) repeats it and separately checks a label reassigned between frame publication and touch delivery. That exact timing case was tested in Chromium only.

### Select and listbox checks on REDMAGIC 9

After extending [touch.js](../phonekit/touch.js) with unavailable-option skipping, listbox row hit-testing and `selectedIndex` revision tracking, we expanded the [Controls fixture](../phonekit/fixtures/controls) with a dropdown (`#mode`: `First`, disabled `Locked`, `Last`) and a 4-row listbox (`#choices`: `One`, disabled `Skip`, `Three`, `Four`). On REDMAGIC 9 (`NX769J`, build 85 preview APK) over Wi-Fi, both PengVIn and stock Vodka under Proton passed the full sequence identically:

1. Both vertical sliders started at 50 and moved to 24 and 76 (reversed) when tapped roughly a quarter down the track.
2. Tapping **Original** changed its label to **Changed** without checking the box; tapping **Normal** and then **Changed** checked both.
3. Tapping unfocused **Mode** (`First`) drew the focus ring without changing the value; tapping again skipped disabled **Locked** and selected **Last**.
4. Tapping disabled **Skip** in unfocused **Choices** drew the focus ring and kept **None**; tapping **Four** selected and highlighted **Four**.

| PengVIn | Stock Vodka |
| --- | --- |
| <img src="images/110/pg-kit-select.jpg" width="180" alt="PengVIn shows 24 and 76, both checked, Last and Four"> | <img src="images/110/vod-kit-select.jpg" width="180" alt="Vodka shows 24 and 76, both checked, Last and Four"> |

The browser suite (17/17 tests) separately verifies `optgroup[disabled]`, hidden options, `pad left`/`right` clamping, `pad a` wrapping and stale-tap invalidation when distinct options share the same `value`.

## Build 85 Camera Pro and ARCore verification

On 31 December 2026 we repeated the Camera Pro framing check on foot with the isolated build 85 preview APK on REDMAGIC 9 (`NX769J`) over Wi-Fi against both PengVIn and stock Vodka under Proton (separate save copies, no phone-kit renderer):

| Check | PengVIn | Stock Vodka under Proton |
| --- | --- | --- |
| Preset, horizon lock and guide | Cinema, Horizon lock on, Rule of thirds | Glide, Horizon lock on, Golden ratio |
| Guide alignment | Aligned to the square viewfinder | Aligned to the square viewfinder |
| Clean viewfinder | Centered square, controls hidden, toast shown | Centered square, controls hidden, toast shown |
| Touch pan while hidden | Viewfinder panned cleanly on horizontal drag | Viewfinder panned cleanly on horizontal drag |
| Restore and reopen | Back restored controls; exit/reopen showed controls | Back restored controls; exit/reopen showed controls |
| Saved clip cleanliness | Recorded a `512×512` H.264 clip (`37.6 s`) with Rule of thirds active; extracted frame showed zero guide lines | Not re-recorded in this pass |

The temporary test clip created during the PengVIn check was pulled for frame inspection and removed from REDMAGIC 9.

For the optional [ARCore preview](../android/arcore/), build 85 passed all simulated tracking and hold-to-pan checks (`python3 android/arcore/tests/run.py`), compiled both debug APKs cleanly with Gradle 8.10.2, and passed `bash android/arcore/tests/support.sh` on both **REDMAGIC 9** and **Fold7** (`availability=SUPPORTED_INSTALLED`, `INSTRUMENTATION_CODE: -1`, camera permission denied before and after, test packages removed on exit). Physical rear-camera tracking was not opened on user handsets.

### Build 86 Camera Pro single-tap restore, Vodka clip and ARCore drift decay

On 31 December 2026 we verified the build 86 preview APK on **REDMAGIC 9** (`NX769J`) over Wi-Fi against both PengVIn and stock Vodka under Proton (Fold7 was left untouched during this pass):

| Check | PengVIn | Stock Vodka under Proton |
| --- | --- | --- |
| Preset, horizon lock and guide | Steady, Horizon lock on, Center cross | Glide, Horizon lock on, Golden ratio |
| Clean viewfinder | Centered square, controls hidden, toast shown | Centered square, controls hidden, toast shown |
| Touch pan while hidden | Viewfinder panned cleanly; controls stayed hidden | Viewfinder panned cleanly; controls stayed hidden |
| Single-tap restore | Single tap on viewfinder restored all controls without Back | Single tap on viewfinder restored all controls without Back |
| Saved clip cleanliness | Verified on build 85 (`512×512` H.264, `37.6 s`, zero guide lines) | Recorded `512×512` H.264 (`5.23 s`, `137` frames, `353,734` bytes) with Golden ratio active; extracted frame showed zero guide lines |

Only the newly recorded stock Vodka test clip was pulled for inspection and removed from REDMAGIC 9; pre-existing media stayed unchanged.

In [ArMotion.java](../android/arcore/src/debug/java/com/gta6/ifruit/ArMotion.java), sub-deadband residual displacement (`<= 6 mm`) now decays exponentially (`exp(-seconds / 0.5)`) so slow drift cannot accumulate across the threshold. [ArMotionTest.java](../android/arcore/tests/ArMotionTest.java) verifies 90 frames (3 s) of `8 mm/s` drift emits zero movement while 30 frames (1 s) of `3 cm/s` pan emits `> 0.01`. Build 86 passed `python3 android/arcore/tests/run.py`, Gradle 8.10.2 `assembleDebug assembleDebugAndroidTest`, and `bash android/arcore/tests/support.sh` on **REDMAGIC 9** (`SUPPORTED_INSTALLED`, `INSTRUMENTATION_CODE: -1`, camera denied before/after, temp packages uninstalled). Physical rear-camera movement remains unverified.

## Build 85 everyday controls, privacy and alerts

On 31 December 2026 we re-ran the everyday controls, privacy, sharing and notification checks on build 85 without enabling personal notification access on either physical handset:

* **Native relay and setup**: `python3 scripts/test-native.py --packaged` (including two pairings, rename, selective revocation, persistent decisions, port change/recovery and camera/transfer checks) and `python3 scripts/test-setup.py` (Chromium setup, dashboard, QR reveal/copy, device management and GPS map controls) both passed.
* **Stop, privacy and Vodka presentation**: `go test -race -run '^TestAndroidStopDuringUpload$' .` (`ok 1.140s`), `bash android/tests/privacy/run.sh`, `bash android/tests/phone-alert/run.sh`, `bash android/tests/transport/run.sh` and `bash vodka/asi/tests/run.sh` (3 + 3 + 15 tests) all passed.
* **Android 36 emulators**: `share_emulator.py` (Quick Settings Stop, power-report exclusion, pairing confirmation), `phone_alert_emulator.py` (explicit grant/select, fixed content-free signal, revocation/leave/duplicate suppression, GPS position stability) and `handset_emulator.py` (8 Hz stabilization `135.0` vs `617.7` unstabilized, 3 locked calls, private message ordering/dismissal/restoration) all passed.
* **Physical message cards**: `bash android/tests/message-cards/run.sh` passed on both **Fold7** (`SM_F966W`) and **REDMAGIC 9** (`NX769J`) with `INSTRUMENTATION_CODE: -1` (grouping, dismissal, restoration and eight-message limit).

Personal notification forwarding access and live physical Quick Settings sharing stops remain unverified on user handsets to avoid granting broad notification access or capturing personal screens without an explicit user session.

### Build 86 everyday controls, privacy and alerts

On 31 December 2026 we re-verified everyday controls, sharing privacy and opt-in notification forwarding on build 86 (Fold7 was left untouched throughout this pass):

* **Native relay, setup and stop race**: `python3 scripts/test-native.py --packaged`, `python3 scripts/test-setup.py` and `go test -race -run '^TestAndroidStopDuringUpload$' .` (`ok 1.206s`) all passed.
* **Android 36 emulator suites**: `share_emulator.py` (Quick Settings stop, power-report exclusion, pairing/upgrade/paste), `phone_alert_emulator.py` (explicit grant/select, content-free signal, revocation/leave/duplicate suppression) and `handset_emulator.py` (8 Hz stabilization `137.7` vs `595.2` unstabilized, 3 locked calls, private message ordering/dismissal/restoration) all passed.
* **Physical message cards**: `bash android/tests/message-cards/run.sh` passed on **REDMAGIC 9** (`NX769J`, `INSTRUMENTATION_CODE: -1`).
* **Live in-game privacy stop and notification tip**: Because host `MemAvailable` was `11.67 GiB` idle with `70 MiB` free swap—leaving `3.47–3.76 GiB` once either game loaded while a `swangle` Android 36 AVD required `3.9 GiB`—we ran the live in-game checks with a paired pinned-TLS/WebSocket client rather than running a concurrent AVD. On both **PengVIn** and **stock Vodka under Proton** with `ifruit_phone_alerts.luau` loaded, `/api/status` exposed `phone_alert: true` in standby, a WebSocket `{"t":"phone_alert"}` displayed the generic **Phone notification** tip with no content, an immediate duplicate stayed suppressed and the tip cleared cleanly afterward. Opening the in-game **Android** tile displayed four `512×1024` checkerboard frames; `POST /api/share/stop` returned HTTP `204` in `2.9 ms` (PengVIn) and `8.0 ms` (stock Vodka), and both runners returned the in-game tile to **Ready to share** by `0.5 s` and stayed idle at `2.5 s`. Test pairings were revoked afterward.

Personal notification access and live physical Quick Settings sharing stops remain unverified on user handsets.

### Physical Android message cards

The Fold7 (SM-F966W) and REDMAGIC 9 (NX769J) passed the [isolated message card check](../android/tests/message-cards/run.sh). The test posted synthetic, interleaved messages for two contacts. It checked line order, separate and stable notification tags, private visibility metadata and a positive expiry of at most two minutes. After cancelling one card, the next message from that sender started a new history while the other contact kept its messages. Adding more lines trimmed the oldest messages across both contacts and removed the empty card at the eight-message limit.

On an Android 13 or newer test device, run `bash android/tests/message-cards/run.sh SERIAL` with its adb serial. The build uses the app's MessageHistory class, notification builder flags and HandsetService restore and publish loops. A temporary test package uses a low-importance channel, a system icon and no tap action. The script grants only notification posting to that package, reads its own cards and uninstalls it. It leaves an existing installation alone. REDMAGIC also reported an unrelated notification ID, so the check selects message ID 803 as the service does.

This exercises the Android notification manager on real devices. It does not test live game delivery, manual swiping, lock-screen rendering, notification forwarding or the screen-sharing privacy tile.

## Build 87 integrated GPS, BC7 icons and opt-in teleport

On 31 December 2026 we verified build 87 (`versionCode="87"`) over real Wi-Fi on **REDMAGIC 9** (`NX769J`, isolated `com.gta6.ifruit.preview`, uninstalled afterward with `com.gta6.ifruit` untouched; Fold7 was left untouched throughout) against both **PengVIn** and **stock Vodka under Proton** using independent copies of the same save:

| Check | PengVIn on Linux | Stock Vodka under Proton |
| --- | --- | --- |
| Nav pills & live morph | Standby pill and live top pill (`0.056` height, dead-level between clock and weather) opened GPS cleanly | Same; zero stray phone touches |
| Local map cache (`gps-cache/`) | `icons.bin` `305K` (76 sprites), `roads.bin` `2.2M`, `shapes.bin` `2.4M` | `icons.bin` `301K` (75 sprites), `roads.bin` `2.9M`, `shapes.bin` `3.1M` |
| Real 64×64 BC7 blip icons | All 76 crisp sprites rendered on map and **Nearby** rows (Barber, Food, Weapons, Fuel, Clothing, Garage, Gang, Kx, MW, Shop, Car mod, Race, Meditation) | Self-healed previously all-zero `icons.bin` (`75/75` zero tiles stripped on load); `vodka_readback_bc7` restored all **75/75** sprites byte-for-byte identical to PengVIn (`GPS icon readback active via Vodka bc_level0 (tls_off=0x28 tls_block=0x714d3570 gctx=0x0)`) |
| Opt-in long-press teleport (default OFF) | Long-pressed Barber (`362 m` north) → popup (`SET WAYPOINT \| CANCEL \| TELEPORT`) → vehicle teleported `X −6399 Y 2930 m → X −6325 Y 3285 m` in `<1.2 s` onto the shop roof | Same exact route (`X −6399 Y 2930 m → X −6325 Y 3285 m`), `"Teleported"` toast, zero freeze/crash |

**Verified limitations and notes:**
- Indoor shop blips probe the highest solid surface above the target coordinates, landing on the roof when a shop sits beneath one.
- On full-screen native apps (such as Weather) where `managedApp`/`textInput`/`keyCapture` are false, `liveNavPill` remains at top-center and can overlap centered app header text.
- On stock Vodka, the first-time bounded `bc_level0` readback (6 sprites per 1.5 s scan tick) logged initial frame hitches (`167 ms`, `72 ms`, `31 ms` in `vise.log`) until cached locally in `icons.bin`.
- Unit and package verification: `pengvin` `cargo test --lib` (`370 passed, 0 failed`, 0 warnings), Vodka ASI `cargo +1.98.1 check --target x86_64-pc-windows-gnu` (0 warnings), Go relay `go test ./...` (PASS), Android `./android/tests/run.sh` (PASS), `scripts/package.sh` verified all 9 release artifacts.
