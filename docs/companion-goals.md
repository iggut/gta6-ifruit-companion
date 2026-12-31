# Companion research goals

Follow development on [feature/1.1.0](https://github.com/iggut/gta6-ifruit-companion/commits/feature/1.1.0). These five goals span multiple milestones. A branch build may contain changes that have yet to reach a published release.

| Work | What players should be able to do | Evidence and next check |
| --- | --- | --- |
| 1. [Phone-kit](https://github.com/dazacode/phone-kit) | Use one touch adapter across compatible apps, including tabs, dialogs, switches and sliders. | [Wallet and Gallery worked on both runners](live-110.md). Check additional apps against the [supported controls](phone-kit.md) before claiming compatibility. |
| 2. Interactive navigation | Follow a live minimap, search nearby places, set or remove game waypoints, see two upcoming turns and enable voice directions. | [Driven on both runners](voice-driving.md) with a [one-time map download](interactive-gps.md#download-the-game-map-on-android), two-turn directions, offline voice and rerouting. Check local system TTS and longer routes. |
| 3. Camera Pro | Choose a stabilization preset, lock the horizon, use a composition grid, clear the viewfinder and opt into physical tracking. | [Framing controls](camera-framing.md) support presets, pitch hold and a clean view. The [ARCore preview](../android/arcore/) builds and passes [simulated motion and tracking loss tests](../android/arcore/tests/). The [virtual camera](live-110.md#arcore-virtual-camera) reached tracking and respected horizon lock, but drifted at rest. Check physical movement on a supported phone. |
| 4. Native iPhone app | Pair securely and use the live display and touch controls on iOS. | The [SwiftUI port](ios.md) builds in Xcode and passed [25 simulator tests](https://github.com/iggut/gta6-ifruit-companion/actions/runs/52914799173) and a Linux relay check. Test a physical iPhone with both games. |
| 5. Everyday controls | Switch between named PCs, revoke one device, browse conversations by contact, stop screen sharing immediately and optionally forward selected Android notifications into the game. | [Saved PCs and revocation](device-management.md) passed on both runners. On Android 36 the signed app grouped messages, stopped sharing from the [privacy tile](share-privacy.md) and honoured [notification access revocation](android-phone-alerts.md). The signed APK also passed [notification and sharing checks in both games](live-110.md#android-privacy-controls-in-both-games) on disposable emulators. Physical handset checks remain. |

## Navigation test method

Use independent copies of the same save and keep the game window focused. Set a real waypoint, compare both maps and drive the vehicle using game controls. Record vehicle speed, route distance, upcoming maneuvers and voice playback. Include a route change or cancellation and label any unverified behavior. A stationary screenshot alone cannot verify when to announce a turn.
