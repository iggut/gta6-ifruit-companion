# Companion research goals

Follow development on [feature/1.1.0](https://github.com/iggut/gta6-ifruit-companion/commits/feature/1.1.0). These five goals span multiple milestones. A branch build may contain changes that have yet to reach a published release.

| Work | What players should be able to do | Evidence and next check |
| --- | --- | --- |
| 1. [Phone-kit](https://github.com/dazacode/phone-kit) | Use one touch adapter across compatible apps, including tabs, dialogs, switches and sliders. | [Wallet and Gallery worked on both runners](live-110.md). Check additional apps against the [supported controls](phone-kit.md) before claiming compatibility. |
| 2. Interactive navigation | Follow a live minimap, search nearby places, set or remove game waypoints, see two upcoming turns and enable voice directions. | [GPS controls](interactive-gps.md) passed while parked. Drive through junctions on PengVIn and Vodka, measure route progress, verify actual voice playback and check that stale directions stop. |
| 3. Camera Pro | Choose a stabilization preset, lock the horizon, use a composition grid, clear the viewfinder and opt into physical tracking. | Test each control against the game camera. Identify where the game or device limits movement. Verify ARCore tracking separately from gyro input. |
| 4. Native iPhone app | Pair securely and use the live display and touch controls on iOS. | Evaluate [NukaFR's SwiftUI client](https://github.com/NukaFR/gta6-ifruit-companion/tree/ios-v0.2.1/ios) against the current protocol. Separate protocol tests from tests on Apple hardware. |
| 5. Everyday controls | Switch between named PCs, revoke one device, browse conversations by contact, stop screen sharing immediately and optionally forward selected Android notifications into the game. | [Saved PCs and revocation](device-management.md) passed on both runners. Keep notification forwarding off by default. Test what each side sees when permission or a pairing is removed. |

## Navigation test method

Use independent copies of the same save and keep the game window focused. Set a real waypoint, compare both maps and drive the vehicle using game controls. Record vehicle speed, route distance, upcoming maneuvers and voice playback. Include a route change or cancellation and label any unverified behavior. A stationary screenshot alone cannot verify when to announce a turn.
