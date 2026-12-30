# iFruit Companion release goals

These are acceptance criteria for future releases. The version in a test build does not mean that milestone has shipped.

| Milestone | What a player should be able to do | Evidence to collect before release |
| --- | --- | --- |
| **v0.9.0 · [Streaming and connectivity](#streaming-and-connectivity)** | Pair securely from the game, share a chosen Android app and stay connected as motion or Wi-Fi quality changes. | Exercise setup, invalid and expired pairing, revocation, privacy on lock, adaptive bitrate, refresh recovery and fallback. Measure frame age, touch-to-visible response, host frame time, bandwidth and handset energy separately. |
| **v0.10.0 · [Second screen](#second-screen)** | Follow a route and see driving information on the handset. Switch between Fold7 cover and inner screens without losing the route. | Compare guidance and telemetry with the game during rerouting, vehicle changes and reconnects. Check rotation, folding, safe areas, legibility and touch targets on both phones. |
| **v0.11.0 · [Camera Pro](#camera-pro)** | Stabilize the camera, use physical controls and start, stop and review recordings. | Compare steady and moving footage, measure control response and verify playable files, interruption handling, storage exhaustion, permission denial and an unambiguous recording indicator. |
| **v1.0.0 · [Compatibility and polish](#compatibility-and-installation)** | Install, upgrade, play and uninstall across supported runners without losing settings or saves. | Qualify additional runners. Publish a feature matrix with exact tested versions and explicit gaps. Test clean installation, upgrades, rollback, conflicts, repeated sessions and long runs with the packaged builds. |

For every milestone, check the signed or packaged artifacts separately from instrumented previews. Record the test environment, sample counts, failures, uncertainty and known limitations. Keep reproducible regression tests and accessible instructions for setup, recovery and removal. Preserve existing installations and saves during qualification. Release publication is a separate decision.

## Streaming and connectivity

**Still to verify**

Measure energy with a calibrated instrument and time physical contact to a visible panel change. If the earlier PengVIn delays over 200 ms after status changes recur, trace the game and GPU while waiting for portrait pixels.

| Area | Evidence so far |
| --- | --- |
| Secure pairing | The [pairing recovery checks](revocation.md) cover failed and confirmed unpairing on Android, the web and the desktop relay. [Build 33](revocation.md#in-game-recovery--build-33) checks live revocation and fresh pairing on both runners. The [upgrade check](compatibility.md#android-reconnect-after-an-update--build-40) covers restored pairing prompts. |
| Port changes | The [Android port checks](android-port.md) cover pairing through desktop setup when the default ports are blocked. The [browser port checks](web-port.md) cover web pairing and download recovery while keeping the secure Android address. |
| Browser recovery | The [browser recovery checks](browser-video.md) cover a broken stream, a stalled stream, a silent control socket, backgrounding on Fold7 and a rejected browser pairing. |
| Stream measurements | The [streaming studies](bidirectional-mirroring.md) track the current measurements. The [Android stream report](stream-report.md) explains the on-device measurements and their limits. The [build 53 delivery tests](delivery.md) separate Android feedback waits from gaps in successful game responses. |
| Startup and feedback | The [build 40 receiver comparison](feedback.md) isolates startup and long feedback waits. The [in-game follow-up](startup.md) matches accepted video pictures to the game screen on both runners. |
| Vodka presentation | The [Vodka queue comparison](swapchain.md) measures the two presentation settings independently. The [build 44 repeat](queue-44.md) covers four more Vodka launches, both phones on PengVIn and a measured REDMAGIC fallback to TCP. Keep the default presentation settings. The repeat did not reproduce a consistent advantage from a shorter queue. |
| Transport recovery | The [build 45 recovery study](fallback-45.md) compares keeping the live encoder and recreating it when UDP fails. On REDMAGIC, reusing the encoder reduced the controlled interruption from 243 to 115 ms on PengVIn and 294 to 142 ms on Vodka. |
| Touch response | The [touch-response study](touch-response.md) follows Android touch-down to the first changed desktop picture on both runners. The [native control study](control-response.md) follows Fold7 taps through both games to the returning Camera picture. The [REDMAGIC repeat](control-redmagic.md) compares Android drawing with simultaneous desktop receipts on both games. |
| Game controls | The [screen matching checks](control-routes.md) cover stale commands, portrait returns and desktop timings. The [PengVIn exit study](pengvin-exit.md#reverse-order-on-build-65) checks buffer reuse in both launch orders and follows one desktop delay to the wait for portrait pixels. The [Vodka exit study](vodka-control.md) separates input, HUD, GPU and encoding times. |
| Battery use | The [build 39 battery report](stream-report.md#battery-report-in-build-39) excluded externally powered sessions on both phones. The [playback comparison](playback-charge.md) checks whole-phone current and charge while sharing and playing locally on both games. |

## Second screen

**Still to verify**

Capture repeated physical folds with the release-signed app on both runners. Calibrate speed independently and follow a longer route to completion through a network interruption.

| Area | Evidence so far |
| --- | --- |
| Driving and routes | [Build 64](drive-fold.md#rerouting-during-a-display-change-in-build-64) checks fast reroutes and notification updates across simulated folds. The [driving dashboard preview](driving.md) covers minimap turns, direct waypoint fallback and vehicle speed. [Build 26](driving.md#live-driving-checks--build-26) kept guidance visible during a loss of phone controls and passed interruption and exit checks on both runners. Speed comparisons cover 83 moving intervals. |
| Vehicle changes | The [vehicle switch checks](vehicle-switch.md) covered pickup-to-semi changes and waypoint replacement on both runners, 182 additional moving intervals and a replay of 60 handset observations. |
| Standby | The [browser dashboard](web-driving.md) brings vehicle speed and route guidance to web standby. The [build 42 dashboard](standby-drive.md) showed live guidance on both phones in PengVIn and Vodka with notifications denied. Both cleared the route on exit and restored it on re-entry. [Build 66](standby-drive.md#pairing-with-the-game-map-open-in-build-66) showed guidance during pairing and opened the game phone after four PengVIn map closes. |
| Screen sizes | Build 22 passed simulated posture and window changes on Android 16. The Fold7 cover and REDMAGIC passed a Wi-Fi replay and restart. [Build 31](driving.md#large-text-and-folding-in-build-31) passed the signed foldable and large-text checks plus Wi-Fi replay on both phones. |
| Physical Fold7 | [Build 48 on a physical Fold7](drive-fold.md) kept controlled guidance across a cover-to-inner-to-cover transition. Both phones recovered after a failed video wake. [Build 65 on live PengVIn](drive-fold.md#live-navigation-on-pengvin-with-build-65) covered a physical fold, unlock, detour and two app restarts. The replay found 51 matches in 54 readings. [Build 66 on live Vodka](standby-drive.md#live-vodka-recovery-in-build-66) captured one fold and unlock, two restarts and 104 matching screen readings, including repeated samples. Both live fold checks used preview apps. |

## Camera Pro

**Still to verify**

Test the updated controller with live hand movement and mechanical volume keys. Check device-specific access restrictions and longer runs on additional drivers. Separate receiver and network waits during [slow writes on paired streams](camera-paired-65.md). Repeat longer signed-app takes on physical phones. The [consecutive signed-app takes](camera-signed.md#two-consecutive-long-takes-on-build-65) used emulators and leave handset hardware and Wi-Fi unverified on this build.

| Area | Evidence so far |
| --- | --- |
| Recording | The [Camera Pro preview](camera-pro.md) records the game viewfinder and supports local replay. The new queue passed a controlled replay. [Build 28](camera-clock.md#live-game-recordings) preserved the source timeline in 24 live recordings on both games. All decoded, but every file had pauses over 250 ms. The [JPEG update](camera-jpeg.md) cut picture size at equivalent decoded quality and passed 16 more live recordings. |
| Gyro and volume controls | [Build 63](camera-pro.md#build-63-shortcut-checks) checked both shortcuts together with injected long presses on both handsets. [Build 29](camera-gyro.md) reduced simulated pan lag and verified six volume-triggered recordings on both phones. [Build 30](camera-gyro-30.md) reduced moderate-pan shake in trace replay on both phones and in the signed emulator. A small increase in movement after stopping remains. |
| Stabilization | [Build 50](camera-motion-50.md) reduced residual movement in handheld sensor replay on both phones. [Build 51](camera-motion-51.md) reduced tracked picture travel in PengVIn and addressed a small movement spike seen on Vodka. |
| Pan response | The [Vodka camera update](camera-response.md) brought horizontal pan speeds closer to PengVIn across eight speeds in replay. A Fold7 hold showed more movement. The [Wi-Fi replay](camera-wifi.md) verified eight recordings on both phones and exposed 21 pauses over 250 ms. The local pan speed match did not hold over Wi-Fi. |
| Wi-Fi timing | The [shared camera timing and repeat test](camera-pan.md) measured steadier holds and closer fast pan speeds on PengVIn, with 28 recording gaps over 250 ms across the eight new clips. The [long Camera Pro trials](camera-timeline.md) matched phone recording times to game publications. |
| Delivery | Per-viewer pacing reduced stalls in a controlled Wi-Fi replay. A [live comparison](camera-pacing.md) found no consistent benefit from more aggressive backoff or spaced writes. A [live TCP comparison on both runners](camera-tcp.md) found lower average pause time with CUBIC but a worse maximum pause on Vodka. Both phones still showed long pauses. |
| Desktop timing | The [PengVIn buffer reuse test](camera-readback.md) reduced allocation time on both phones and avoided six long pauses in the Fold7 comparison. The [Vodka socket timing study](camera-writes.md) matched three long video intervals to waits in the desktop writer. The [build 65 paired test](camera-paired-65.md) measured write overlap for all 15 long intervals in six simultaneous takes. |
| Low storage and interruptions | [Low-space recovery](camera-pro.md#storage-recovery--build-24) passed in an Android 16 emulator. [Interrupted recording recovery](camera-pro.md#interrupted-recordings--build-25) passed a forced stop and restart on Android 16 and [both handset previews](camera-pro.md#physical-recovery-and-three-minute-replay). The signed emulator build also recovered from a blocked output folder. |
| Saving and recovery | [Build 27](camera-pro.md#blocked-saves-and-finalization--build-27) passed an Android 16 media access denial, repeated save failure and forced stops on either side of the final MediaStore update. [Build 46](camera-recovery-46.md) recovered a renamed recording on both phones and the signed emulator with matching timestamps and decoded pictures. |
| PC copy | The [build 34 PC copy](camera-source.md) tests a second recording from the game feed before Wi-Fi delivery. [Build 35](camera-budget.md) keeps a sample across the recording when memory fills and offers up to 60 seconds. [Build 36](camera-transfers.md) retained all eight requested copies in the completed live recording sweeps. The two Vodka copies on REDMAGIC were about 1.2 seconds shorter than the originals. |
| Start and stop | [Build 37](camera-start.md) corrects the recording start when an old picture arrives after Record. [Build 38](camera-stop.md) can recover pictures still in transit at Stop for the optional PC copy. |
| Long recordings | [Build 58 on stock Vodka](long-recording.md) checks the PC copy deadline, the saved phone video and movement in each minute. |
| Camera bandwidth | [Build 57](camera-pack.md) removed repeated bytes from timed camera pictures and reconstructed 8,120 archived JPEGs exactly. Wi-Fi replay lowered average TCP data rate on both phones. Long pauses remain, so the feature is optional. |
| Camera delivery | [Build 57 socket timing](camera-socket.md) measured 137 preview pauses across eight controlled recordings. The desktop usually saw slow acknowledgement progress while Android waited for bytes. The affected wireless hop remains unknown. |
| Retry and progress | The [build 55 transfer test](camera-resume.md) recovered from a cut in the middle of a picture on both phones. The [live transfer checks](camera-resume-live.md) verified four interrupted copies on both runners and found 21 long gaps in the originals. The [build 56 progress display](camera-progress.md) shows the PC limit during recording, then the retry and save stages. |
| Review | [Build 43](camera-review.md) lets players compare and play the phone recording and PC copy. The [build 54 player](camera-review-54.md) lets you inspect the longest gap in each saved version. The [live playback check](camera-seek-54.md) compares the paused image with decoded frames from that file. [Build 65](camera-match.md) lets you choose a pause with extra PC pictures and play it in either file. The [eight RC1 recordings](camera-rc1.md) compare shared pauses and phone-only gaps on both runners. The [PengVIn pressure study](camera-pressure.md) compares game stalls and delivery gaps. |

## Compatibility and installation

**Still to verify**

Check longer recordings on additional Vodka hosts with physical phones, repeatability on fresh Proton profiles after [one launch with copied saves and a warm shader cache](standby-drive.md#live-vodka-recovery-in-build-66), installation on native Windows and feature parity across additional hosts. Keep Bogdy experimental and VIvidia unsupported until their results justify a change.

| Area | Evidence so far |
| --- | --- |
| Runner support | The [runner matrix](compatibility.md) covers checked upgrades and rollback, the experimental Bogdy profile, and VIvidia's graphics timeout. The [Bogdy handset checks](bogdy-wifi.md) cover in-game setup, encrypted streaming, four Camera Pro clips and live guidance on the two phones. |
| First setup | The [desktop pairing checks](desktop-pairing.md) cover camera-free Android setup and replacement of a code in another tab. The [build 41 setup checks](setup-41.md) cover install-only downloads, secure link review and same-tab browser pairing. |
| PengVIn upgrades | The [build 44 PengVIn checks](pengvin-setup.md) cover manual installation, rollback and removal, saved pairing after an upgrade and recovery from a TCP timeout on both phones. |
| VISE installation | The [guided installer checks](installer-recovery.md) cover interrupted operations on stock Vodka and Bogdy and four paired Camera Pro recordings with PC copies on Bogdy. The [manual VISE upgrade](installer-recovery.md#manual-upgrade-from-080) preserved the original 0.8.0 plugin for rollback on copied stock Vodka and Bogdy profiles. The [0.9.0 archive](installer-recovery.md#manual-upgrade-from-090) passed upgrade and rollback in a temporary profile. |
| Recovery | The [installer checks under Wine and Linux](installer-recovery.md#windows-names-and-redirected-output) cover mixed-case folders and 12 interrupted operations. The [VISE startup check](vise-startup.md) covers 28 log snapshots and four copied installer profiles. The [cache comparison](vise-startup.md#starting-with-empty-caches) follows stock Vodka and Bogdy from launch to a moving Camera preview. |
| Live upgrades | The [PengVIn check](pengvin-setup.md#manual-rc1-upgrade-in-gameplay) and [VISE checks](installer-recovery.md#playing-after-an-rc1-upgrade) follow saved Android pairings across RC1 upgrades and desktop rollback on PengVIn, stock Vodka and experimental Bogdy. The [test procedure](camera-signed.md#keep-the-same-pairing-across-a-desktop-update) checks the bundled APK, new recordings and older clips. |
| Release packages | The [build 65 upgrade matrix](installer-recovery.md#upgrading-from-rc1) covers manual copies of 0.8.0, 0.9.0 and RC1 plus installer-managed RC1 on PengVIn, stock Vodka and experimental Bogdy. [Repeat packaging](releasing.md#check-repeat-packaging) matched all nine asset checksums. [Package upgrade tests](releasing.md#verify-an-upgrade-from-a-previous-package) cover consecutive upgrades and rollbacks for builds 55 through 58 on Linux. |
| Wake and selection | The [Bogdy wake study](bogdy-wake.md) and [selection checks](selection-wake.md) separate preview availability from input readiness. |
| Camera controls | The [Camera Exit checks](camera-exit.md) cover two quick requests on PengVIn and stock Vodka. The [recording follow-up](camera-exit-recording.md) verified one Exit and a playable file in eight Android preview trials. The [build 52 recording tests](camera-double-record.md) verified one Back and one saved movie for each of eight double taps on PengVIn and stock Vodka. |
| Pacing | You can [choose pacing on each phone](camera-pro.md#early-pacing-for-one-phone) because the [early pacing results](camera-guard.md) differed between phones. |
