# iFruit for iPhone

This is an experimental SwiftUI client for iOS 17 and newer. Use [the setup guide](../docs/ios.md) to build, pair and test it. The app builds and runs XCTest on an iPhone simulator. A physical iPhone still needs verification before distribution.

- **Build the app on macOS** with XcodeGen using `project.yml`. Open the generated `iFruitCompanion.xcodeproj` in Xcode.
- **Run the iOS tests on macOS** with `bash Checks/simulator.sh` here. The script selects an installed iPhone simulator and runs the app-hosted XCTest suite.
- **Test the wire format on macOS or Linux** with `swift test` here. `Package.swift` only builds portable code.
- **Test a packaged Linux relay** with `python3 Checks/test_relay.py`. The check starts its own relay and game fixture. It does not interact with your game or saved pairings.

## Story calls

Leave iFruit open on a paired iPhone. A compatible host advertises story audio over the control socket. **Story calls on iPhone** is on by default, and **Start calls on speakerphone** is off. Answer starts with the receiver or an attached audio accessory. Tap **Speaker** to change the output. **PC audio** returns playback to the game. Tap **iPhone** to move it back. A second phone shows when the call is on another phone and leaves the audio there.

**Decline** and **End** ask the game to dismiss a call. Some story scenes require the conversation to continue. If the game keeps the call active, the ringtone or dialogue stays on the phone and the button becomes available again.

An interrupted session, a stalled player, or leaving the app releases the audio route to the PC. This is foreground playback only. The app does not record microphone input. Check the actual earpiece, speaker and proximity sensor on a physical iPhone.

Based on [NukaFR’s SwiftUI client](https://github.com/NukaFR/gta6-ifruit-companion/tree/5c42c104481d66604ffbafa90dbca10634d66264/ios). See [source credits and license](NOTICE.md).
