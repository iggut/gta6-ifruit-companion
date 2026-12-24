# iFruit Companion review · 24 December 2026

Reviewed the Android display, gestures, session lifecycle, pairing, shared PengVIn and Vodka command transport, and the relay’s web client at `ac020cd` plus the local display fix. **Prioritize lost or duplicated inputs before tuning frame rate.** A faster stream cannot correct a stuck finger or an extra Back.

## Fixed in this build

[PhoneScreen](../android/src/com/gta6/ifruit/PhoneScreen.java) previously expanded the first and last bitmap rows into the margins. It now draws one reusable [ribbon graphic](../android/res/drawable/stream_ribbons.xml) in the two unused areas, rotated at the bottom. The image and hit rectangle retain their original fit. [MainActivity](../android/src/com/gta6/ifruit/MainActivity.java) checks the starting point before routing camera, positional or controller gestures. Drags can still end outside the picture. The controls handle remains separate.

## Follow-up in Android 0.3.1 and matching desktop sources

The findings below describe the original review at `ac020cd`. The local desktop deployment includes the updated PengVIn mod, standalone Vodka executable and host relay. Use matching desktop builds alongside the APK. An older server may treat cancellation as a normal lift and cannot report the new rejection reasons.

| Finding | Change and regression coverage |
|---|---|
| Interrupted WebSocket reads | [The session reader](../pengvin/ifruit-companion/src/ws.rs) retains partially read frames across status changes. Rust tests interrupt a frame at every split and check the next command. |
| Replayed actions | [Android transport tests](../android/tests/transport/TransportTest.java) inject a flush failure after the peer receives the command. Only a write that never started can fall back to HTTP. The listener receives one disconnect. |
| Lost releases | [Session tests](../android/tests/SessionTest.java) cover stale moves, one lift, recovery and teardown. [Server tests](../pengvin/ifruit-companion/src/server.rs) cover connection ownership, explicit cancellation and the last HTTP viewer leaving. The shared touch code discards an unfinished gesture without tapping. |
| Web status and video recovery | [Web tests](../relay/test_web.cjs) cover independent polling, failed image retries, socket loss and obsolete callbacks after pairing changes. |
| Camera controls on standby | [Android emulator tests](../android/tests/emulator.py) stall the camera feed, check Setup remains available and restore controls when video resumes. |
| Duplicate polls | The emulator delays status responses during a series of taps and checks one 500 ms HTTP polling schedule and one two-second heartbeat after WebSocket upgrade. The session ignores old snapshots that have been overtaken by a push. |
| Web gesture cancellation | Both finger orders, the left edge and slow HTTP delivery are tested. The browser orders presses and releases and drops superseded moves. |
| Gesture instructions | The emulator switches the backend between direct touch and controller navigation and checks the sheet in each mode. |
| Unconfirmed pairing | ADB extras and links share a confirmation screen. The emulator forces a resource relaunch during review and checks that dismissing a replacement preserves the old pairing. |
| Credentials in Android URLs | Default requests use headers. The emulator rejects URL credentials. [Relay tests](../relay/test_relay.py) check that Vodka stow also preserves headers. Query authentication requires an explicit legacy choice in Android. Browser image and WebSocket requests still use query credentials. |
| Silent command rejection | Rust tests simulate focus loss, a full queue and unavailable camera input. Android and the web client show a reason and leave retry to the user. |
| Missing release checks | [The check script](../scripts/check.sh) runs the web and Python helper suites by default. See [emulator and cross-build instructions](../android/README.md#tests) for the optional checks. |

## Original high-priority findings

### 1. A status push can interrupt a WebSocket command

**Reproduced in Rust on loopback.** [The shared session loop](../pengvin/ifruit-companion/src/ws.rs) races a frame read against a status change. When status wins, dropping the read loses any bytes it already consumed. The next read begins partway through a frame. [Vodka also builds this module](../vodka/build.sh).

I sent one byte of a valid ping message, triggered a status change, read the status, then sent the remaining bytes. The connection reset while waiting for the pong. Both commands and finger releases travel through this reader.

Keep one reader alive across status changes. Give a single writer ownership of outgoing messages. Test every split point in a valid frame with a status push in between. Require exactly one response and a working next command.

### 2. Android can replay an action after an ambiguous write

**Reproduced the ambiguous result with an injected I/O failure.** I made the output stream throw after forwarding and flushing a Back command. The loopback server received Back, [sendFrame](../android/src/com/gta6/ifruit/WsClient.java) returned false, and the listener received no disconnect callback. Closing the socket clears `open` before the [finally block](../android/src/com/gta6/ifruit/WsClient.java) checks it.

[Button dispatch](../android/src/com/gta6/ifruit/MainActivity.java) and [camera actions](../android/src/com/gta6/ifruit/MainActivity.java) treat false as permission to send over HTTP. That creates a second chance to press Back or take a photo. The test established the failure state. It did not measure duplicate actions in gameplay.

Distinguish “never attempted”, “written” and “delivery unknown”. Allow automatic HTTP fallback only in the first case. Publish the disconnect exactly once. Test failures before write and after delivery and count commands across both transports.

### 3. A stalled video stream can strand a pressed finger

**Reproduced on Android.** I paused JPEG delivery half a second into a three-second drag while keeping HTTP available. The server recorded 52 pressed samples and zero releases. Once the last frame is 1.8 seconds old, [sendRawTouch](../android/src/com/gta6/ifruit/MainActivity.java) rejects even the cleanup event. [PhoneSession](../android/src/com/gta6/ifruit/PhoneSession.java) also requires live video for a release.

Track the session that actually sent a press. Permit one matching release on that session while video is stale, block new presses, and reset any held state server-side if the control connection disappears. Verify stall, resume, stow and re-pair. A release must never cross into a new session.

### 4. The web client can lose both status polling and video recovery

**Reproduced with the relay’s embedded JavaScript and simulated timers.** [Reconnect runs every second](../relay/ifruit-relay.py), and each attempt replaces the [1.5-second polling timer](../relay/ifruit-relay.py). Ten quick WebSocket failures produced zero status requests in 10.3 seconds. Separately, [an image error](../relay/ifruit-relay.py) while the socket stayed open hid the picture and left no retry scheduled. A later status change can rescue it, but a static phone can remain blank.

Run one independent HTTP fallback timer until the socket opens. Give image errors their own bounded retry and cancel it when credentials change. Test a permanently unavailable WebSocket with functioning HTTP, then a broken MJPEG connection with unchanged status.

## Other original findings

| Finding and evidence | Recommended fix and regression check |
| --- | --- |
| **Camera controls cover standby.** With camera status true and no frames for 2.5 seconds, Photo and Exit overlapped the reconnect message and covered Setup. [Standby](../android/src/com/gta6/ifruit/MainActivity.java) hides the handle but leaves the camera bar above it. | Derive control visibility and sensor activity from both camera status and live video. Confirm Setup remains reachable during a stall and controls return on the next fresh frame even if camera status never changes. |
| **HTTP polling doubles after a slow response.** Four taps with 380 ms status latency left two repeating poll schedules after latency returned to normal. [Quick poll](../android/src/com/gta6/ifruit/MainActivity.java) removes pending callbacks, but an in-flight request schedules another on completion. | Track one outstanding request and one pending refresh. After a burst, assert a single 500 ms idle cadence in HTTP mode and a single two-second heartbeat in WebSocket mode. |
| **Web gesture cancellation can act like a tap.** In the JavaScript harness, cancelling a left-edge contact sent down and up. Cancelling a two-finger gesture sent Back. The [second touch](../relay/ifruit-relay.py) also lifted the first at the second finger’s coordinates. | Separate [cancel from pointer-up](../relay/ifruit-relay.py). Clear pending moves, release an existing press at its own last point, and never synthesize Back or a new press on cancellation. Test both finger orders. |
| **The control sheet promises unavailable gestures.** A 650 ms hold with positional touch enabled sent coordinates only. The same hold with it disabled sent X. [Raw touch bypasses the gesture recognizer](../android/src/com/gta6/ifruit/MainActivity.java), including its vertical inversion preference. | Show mode-specific hints. In positional mode, point users to the X button and explain which gestures the game handles. Test both modes when a backend changes. |

## Original code review and coverage gaps

- **Pairing needs one confirmation path.** [The exported activity](../android/AndroidManifest.xml) asks for confirmation on a pairing link, while [explicit extras](../android/src/com/gta6/ifruit/MainActivity.java) save a replacement host and credentials immediately. Reserve automatic configuration for a separate debug build or require confirmation. Check that dismissing a proposed pairing preserves the previous host.
- **Header authentication is incomplete.** [The client](../android/src/com/gta6/ifruit/CompanionClient.java) still puts credentials in URLs for status, streaming and most HTTP commands. It parses the server’s header capability without using it to switch those paths. Prefer headers on supporting servers, keep legacy compatibility explicit and assert that request targets omit credentials. The Android README at review time described this split.
- **Rejected WebSocket commands are silent.** [The command handler](../pengvin/ifruit-companion/src/ws.rs) discards results including queue rejection and camera errors. Add lightweight error replies for discrete actions, display the reason and avoid retrying a state-changing command automatically. Test focus loss and an unavailable camera device.
- **Release checks miss device and browser behavior.** [The check script](../scripts/check.sh) omits the three Python helper tests, live Android rendering, web behavior and the optional Vodka build unless a checkout is supplied. Add an emulator fixture with controllable latency, frame pauses and camera status. Add web timer and pointer tests alongside the relay tests.

## Initial verification

The signed APK ran on Android 16 using local MJPEG playback of repository screenshots and recorded control requests. I checked 1080×2520 and 1080×2400 portrait screens, 1080×2160 exact fit and 1650×1800 wide layout. The center tap mapped to (0.5, 0.5). The handle opened the sheet. A swipe above the picture generated no camera movement, while the same swipe inside did. The host emulator crashed in earlier graphics modes. The camera and stall checks completed using ANGLE with SwiftShader.

The standard checks passed with 42 Rust tests, 27 relay tests and six Android JVM suites. The optional encoder timing test and three Python helper tests passed separately. The fault probes ran in isolation from the normal suite.

A physical foldable and live gameplay remain unverified. Test cover-to-inner transitions during a drag, display cutouts and gesture navigation, screen lock during camera use, and stow followed by immediate unlock on both ports. Confirm one action per tap in WhatUp reply prompts and incoming calls. Check clipped pages on stock and patched PengVIn separately. The initial review did not include a cross-build or live Wi-Fi latency measurement.


## Follow-up verification

The release checks passed on 24 December with 48 shared and PengVIn Rust tests, six Vodka wake tests, 27 Python relay tests, nine web tests, three Python helper tests and six Android JVM suites. The optional JPEG timing test passed separately. A headless Chromium smoke test recovered after an initial HTTP 503 on the image stream while the WebSocket remained unavailable.

The signed APK was exercised with a fresh Android 16 emulator, repository JPEGs and recorded requests. Checks cover top and bottom fill, touch mapping on tall and wide screens, exact-fit resume, a paused drag, camera recovery, stow during a press and re-pairing. The PengVIn release library built and the Vodka patch and Windows cross-compilation check passed in an isolated checkout. This emulator pass used a fixture. Physical fold transitions, real sensors and handset network conditions still need a device.

The initial strict Clippy run found six baseline warnings. The follow-up uses typed RGBA fills, a named scroll target and combined conditions for gallery and credential handling. The check script now runs Clippy with warnings denied on all companion targets.

## Desktop deployment and live verification

The updated native library, standalone Windows executable, bundled relay copy and active relay were installed locally. The existing service unit, network binding and pairing were retained. The desktop components still report their respective package versions. Verify by comparing installed files with build outputs and by checking the command rejection response on a live socket.

Both games ran separately in a headless Gamescope session with disposable saves. Vodka used a cloned Proton prefix and the installed launcher command file. The checks used reduced display resolution and limited pipeline preloading for Vodka. These test settings apply only to those runs.

- For each port, the direct backend and relay accepted the existing credentials, rejected invalid credentials through the relay, and handled an explicit touch cancellation.
- A deliberately invalid WebSocket button returned an error. A partial ping survived a settings push and produced a pong. A second ping worked on the same connection. The test restored the original JPEG quality.
- Both ports delivered real 512×1024 JPEGs through the relay. The first Vodka test exposed an early wake during the transition into gameplay. A successful command response alone did not confirm that the game had opened the phone.
- After the scene loaded, both ports passed a press, explicit cancellation and stow check. The phone stayed open after cancellation, then closed and cleared the stow flag. The shared save files matched their pre-test hashes after both games exited.

## Vodka wake during loading

The initial fix used two seconds of normal gameplay or twelve seconds under a scripted camera. A long scene could outlast either delay. A diagnostic build showed that the opening sequence and the idle spawn can both report gameplay, a rendered world and the same camera type. The active D-pad Up mapping changed from `INPUT_SCRIPT_PAD_UP` to `INPUT_PHONE` at the handoff.

The [input patch](../vodka/vodka-phone-input.patch) now samples enabled mappings under the existing game input lock. [Wake readiness](../vodka/standalone/wake.rs) rejects script ownership even when both bindings appear, missing data, chords and other buttons. The tests replay 100,000 script-owned updates and then grant phone control on the next sample. The [queue test](../pengvin/ifruit-companion/src/server.rs) covers a cut while Up is queued or held, including ten simulated minutes without a replay.

An early unlock returns HTTP 503 with `loading` and leaves the queue empty. The Android app waits for a fresh ready status before trying again. A visible phone stays controllable, including in its own camera view. The shared queue retains its focus, viewer and stow protections.

During the earlier timed-build verification, the live relay rejected unlock during loading and again in the pause menu. The first unlock sent at readiness opened the phone without any movement key. The client decoded eight 512×1024 JPEGs, stowed, reopened, decoded eight more and stowed again. After pause and resume it decoded six more frames and stowed successfully. The test used an isolated Proton prefix. All 50 shared save files matched their original hashes.

The [Android emulator fixture](../android/tests/emulator.py) also interrupted a wake between the status response and the command. The signed APK waited through loading, handled the 503 and issued exactly one more unlock when the fixture reported ready.

### Verification with the control mapping

A standalone Windows release ran under Proton with a cloned prefix and disposable saves. With the viewer connected, unlock returned HTTP 503 during the opening cinematic. The first request after readiness opened the phone without a movement key. The client decoded ten 512×1024 JPEGs, stowed, reopened and decoded ten more. A separate pause rejected wake, and resume produced another ten frames before stow.

A second check used the story introduction in the disposable profile. Status stayed unready through loading and the longer cinematic. Two wake requests during that sequence, thirteen seconds apart, both returned `503 loading`. The test stopped during the introduction. The return to phone control was verified on the saved-game sequence. All 50 shared save files matched their pre-test hashes.
