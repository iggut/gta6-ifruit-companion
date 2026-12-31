# iFruit Companion on iPhone

The [native iPhone client](../ios/) targets iOS 17 and newer. It connects to the same desktop relay as Android on PengVIn and stock Vodka. It is experimental. This repository contains source and tests. There is no signed iPhone download for this version.

The client supports a live view of iFruit, portrait touch, camera controls (`Zoom −`, `Photo`, `Zoom +`, `Selfie`, `Light`), pinch zoom, local framing guides (None, Rule of thirds, Center cross, Golden ratio in **Settings → Phone**), page controls (`LB`/`RB` or Previous/Next when the game advertises `swipe_pages`), a left-edge Back gesture and foreground call controls, sounds and alerts when the game provides them. Only a picture matching the current input route can receive taps. If a page shows **View only**, use the game controls.

## Build on macOS

Use a Mac with Xcode, an installed iOS simulator and [XcodeGen](https://github.com/yonaskolb/XcodeGen). Keep the repository intact. The app uses the existing `phone_*.wav` files in [Android resources](../android/res/raw/).

```sh
cd ios
xcodegen generate
open iFruitCompanion.xcodeproj
```

Select the **iFruitCompanion** scheme and an installed iPhone simulator. Run **Product → Test**, then **Product → Run**. For a real device, select your signing team under **Signing & Capabilities** and choose a unique bundle identifier if required. Let Xcode manage signing. Keep private signing files out of the repository. The development target uses the default app icon.

## Pair with the PC

1. Launch the game and open [desktop setup](http://127.0.0.1:18767/) on the PC. Put the iPhone on the same private network and grant local network access when asked.
2. Choose **Pair Android securely**. Despite the name, this is the native encrypted endpoint for both clients. Use the iPhone Camera app to open the QR code or transfer its private link directly to the phone and paste it into **Settings → Pairing link**. Do not share the code, private link or screenshots of either.
3. Check the PC address and the **Encrypted connection** label. Tap **Review and pair**, confirm the address and tap **Pair**. A link alone cannot replace an existing pairing. The app checks authenticated status before saving the new credentials to this iPhone’s Keychain.
4. On the PC, expand **Paired devices**. Match the six-character reference to **Settings → Saved PCs**. The new entry uses the name **iPhone** and the relay’s Android transport category. **Forget** removes just that profile from the iPhone. Use **Revoke** on the PC to cut off the specific connection.
5. Tap **Open iFruit** or open the game phone using the controller. Swipe from the left edge for Back. Tap **•••** to show controls, stow the phone or return to settings.

### Switch between games

Pair each game once. Under **Settings → Saved PCs**, choose **Rename** and give the entries distinct names such as PengVIn and Vodka. The profiles can share an address and port. Check the six-character reference against the active game’s desktop if the addresses match.

Start the game you want, then tap **Connect** beside its profile. Connecting closes the previous stream and checks the new PC before saving the selection. If that check fails, the previous profile stays selected. Use **Reconnect** to reopen it. Forgetting the selected profile disconnects and leaves the others available without connecting automatically.

An existing single pairing appears in the list after an update. The next successful save migrates it to the new Keychain format. A fresh code creates a separate entry when the credentials change. Forget obsolete profiles and revoke their old device references on the PC.

After a certificate change, generate a fresh native code and review the new address. The client checks the advertised certificate for pairing, status, live pictures and controls. It does not follow redirects. A dropped confirmation read may retry once. It never resubmits the one-time code.

### Compatibility

The older browser link ending in `/setup#…` and manual token/PIN entry are available for compatible relays. HTTP mode sends data unencrypted. Use it only on a trusted network. HTTPS browser links require a certificate the system trusts. For a PC using the built-in self-signed certificate, use **Pair Android securely**. Current native pairings are private to each device. Manual credentials are shared and cannot be revoked individually.

Supported addresses include private IPv4, Tailscale IPv4 and HTTPS tailnet names under `.ts.net`. Pinned self-signed certificates (`cert=`) are accepted only for private/Tailscale IPv4 addresses, matching Android; HTTPS `.ts.net` names use system-trusted certificates. The relay must support authenticated WebSockets and route-stamped frames for interactive control. Available calls depend on the game and installed mods. Background call notifications, landscape gestures, Android screen sharing, interactive GPS and Camera Pro gyro/ARCore motion controls are outside this initial iPhone port.

## Verification

Run the following from the repository root on Linux with Swift 6 and Python 3. The relay test expects the Linux relay in the matching `dist/v<VERSION>/` directory.

```sh
swift test --package-path ios
python3 ios/Checks/test_relay.py
```

The Swift tests cover native and legacy pairing, invalid input, device references, route markers, multipart video parsing, calls, sound routing and the Back gesture. The Linux relay check uses a disposable configuration and a simulated game. Swift builds the requests and parses the responses. Python sends them to the packaged relay over loopback using the relay certificate. Only the PC address in the Swift parser’s sample is substituted to represent a phone on the LAN. The check verifies the device label and reference, authenticated status and HTTP 403 after revocation.

### iPhone simulator

On macOS with XcodeGen and an installed iPhone simulator, run `bash ios/Checks/simulator.sh` from the repository root. This builds the app and runs XCTest without a signing team.

The [cert-pinning and Camera UI simulator run](https://github.com/iggut/gta6-ifruit-companion/actions/runs/53038749956) passed 29 portable Swift tests and all 33 app-hosted tests on the simulator (including Android-matching `.ts.net` cert-pinning rejection in `NativePairingTests.testCompatibilityAndPrivateHosts`, `CameraDragTests.testCameraZoomStepsAndRejectsInvalidScale`, `CameraDragTests.testCameraGuideGeometry`, and the Camera `Light` button, pinch zoom and local guide overlay). The earlier [paging simulator run](https://github.com/iggut/gta6-ifruit-companion/actions/runs/53029252746) passed 27 portable Swift tests and 31 app-hosted tests, and the [saved PC simulator run](https://github.com/iggut/gta6-ifruit-companion/actions/runs/52942022174) passed 26 portable Swift tests and 30 app-hosted tests. The simulator suite includes the same portable tests, covering interruptions, reconnects and call handoff among other cases. Camera drag tests at 30, 60 and 120 updates per second check that combining movements and lifting the finger preserve the full distance. The remaining four cover platform features and the real relay.

* A native relay certificate matches its advertised fingerprint and host. Another certificate for the same host requires a new pairing. The fixtures contain only public certificates from temporary relays.
* An isolated Keychain entry migrates from the single-pairing format, preserves names across a fresh read and rejects malformed updates. Forgetting one profile leaves the other intact.
* Every phone cue resolves to a bundled audio file that AVAudioPlayer can decode.

The fourth check runs only in the [hosted workflow](../.github/workflows/ios-simulator.yml). The Swift client pairs with a temporary native Go relay backed by a simulated game. It receives status over HTTPS and WebSocket and decodes an MJPEG frame with the expected input route. Revoking the device closes both live channels and rejects the next status request. The test replaces the relay at the same address, verifies rejection of the old certificate pin and pairs using the new one. It also switches saved profiles, rejects a revoked profile and checks that the previous selection survives a fresh Keychain read. Running the simulator script locally skips this check.

The [two-client simulator run](https://github.com/iggut/gta6-ifruit-companion/actions/runs/52934185430) also verified that revoking one client clears its frame while the other receives a newer frame and can still request status. This used a simulated game and the native relay.

### Physical device checks

On a physical iPhone, check local network permission, the actual QR link, profile names and selection after restarting the app, switching between runners on the same address, cancellation when pairing a different PC, WebSocket and MJPEG startup, route changes during a held touch, camera controls, audible output and call handoff. On each runner, revoke an active iPhone and check that the video closes while a second client stays connected. The simulator tests exercise the connection model and storage directly. They do not tap through the Settings form. These live-device checks remain open.

[Source and attribution](../ios/NOTICE.md) · [Desktop setup](guide.md) · [Device management](device-management.md)
