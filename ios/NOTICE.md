# iPhone source and license

This directory adapts [NukaFR’s native iOS client](https://github.com/NukaFR/gta6-ifruit-companion/tree/5c42c104481d66604ffbafa90dbca10634d66264/ios), branch `ios-v0.2.1`, commit `5c42c104481d66604ffbafa90dbca10634d66264`. The [upstream README](https://github.com/NukaFR/gta6-ifruit-companion/blob/5c42c104481d66604ffbafa90dbca10634d66264/ios/README.md) identifies the license as GPL-3.0-or-later. This project distributes the adapted code under the same terms. See the [GNU General Public License](../LICENSE).

The original SwiftUI app, touch and streaming implementation, call and audio handling, project description and three test suites came from NukaFR. The client uses iFruit Companion’s existing phone sound files from `android/res/raw`. No upstream IPA, build products, signing materials, app icon or third-party runtime dependencies are included.

Changes on 31 December 2026 by the iFruit Companion project include certificate-pinned native pairing, compatibility with per-device credentials and revocation, a separate Keychain service and bundle ID, explicit connection review, English interface text and portable protocol tests. This is a separate adaptation from NukaFR’s earlier iPhone release.
