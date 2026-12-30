# Camera-free pairing and replaced codes · 1.0.0 preview

For instructions, see [Pair Android without a camera](guide.md#pair-android-without-a-camera).

## Keyboard recovery

When a code expires, is replaced or is accepted, the private link controls disappear. If one of them had focus, the desktop page returns focus to **Pair Android securely**. The page leaves focus alone if you moved to another control. Switching away hides the link. On return you can choose **Show private link** again while the code is valid.

In the December 29 build 67 package check, Chromium lost focus on replacement before the fix. With the rebuilt Linux relay, pressing Enter after replacement and again after a real 61-second wait issued a fresh QR each time. The old codes were refused. The browser unit tests also cover switching tabs and moving focus while a link request is pending. These are keyboard and document focus checks. Screen reader announcements, native Windows and the in-game tile need separate checks.

## What changed

Previously, desktop setup checked the last Android or browser code issued by the relay. A second tab could replace a code while the first tab still showed its old QR image. Pairing on the second tab could then show a success message on both.

Each desktop QR response now carries an independent identifier. Setup sends it back in a header on each status poll. If the code has been replaced, the page removes the old QR and link and explains how to start again. The same check works when the Android tile replaces a desktop code. Web and Android timers stay independent.

**Show private link** requests the current Android link from the PC's loopback setup listener. The request must match the active desktop code. The relay checks that the saved pairing is current and refuses links issued by the game tile. Showing a link does not issue or redeem a code. The relay sends the link in a non-cacheable response body. The page keeps it out of navigation URLs and browser storage. Switching tabs clears the field. Only an explicit copy action writes to the clipboard. The page cannot erase clipboard history or copies you transfer elsewhere.

## Reproducible checks

- `scripts/check.sh` covers replacement and redemption, a competing in-game code, access restrictions, clipboard denial, delayed responses, and switching away while a request is in flight.
- `python3 scripts/test-native.py --packaged` checks the Linux package, including replacement, APK download, certificate matching, live port changes, and missed credential rotation.
- `python3 scripts/test-setup.py --expiry` uses a temporary Chromium profile. Keyboard navigation reached the private link and selected its contents. The text matched the decoded QR image. Copy succeeded. At 320 CSS pixels wide, both link buttons were at least 44 pixels high and the page fit without horizontal scrolling. A second issuance cleared both the field and QR, and the old code failed. A separate 61-second wait verified expiry. The browser ticket remained usable. Browser setup also worked with Android disabled.
- `python3 android/tests/share_emulator.py` used a disposable Android 16 emulator, the signed build 51 APK and a source-built relay with a simulated game. The test compared the link with the QR pixels, rejected malformed input and checked that the relay waited for confirmation before accepting a pasted link. This loopback fixture uses ADB reverse.

The emulator check now uses Android's Paste action. Typing the link one character at a time can lose input under load. The test compares the full field with the original before tapping **Review pairing link**. Only the grid built with `--emulator-paste` includes the clipboard fixture. That grid is marked test-only and runs on a disposable emulator. The default and loopback builds omit the fixture.

## Packaged game checks

On December 28, 2026 the local build produced the same nine release files in UTC and Pacific/Honolulu. These checks identify the tested packages by SHA-256.

| Artifact | SHA-256 |
| --- | --- |
| PengVIn Linux x86-64 archive | `6c82ff99effeba2248012236b81de9fbcd102e718e42b5f73febfb9210470980` |
| Managed Linux relay | `bbcf3ae7b95f6a7bdac81df3a531bd0e4ed4d6e6ad9334b41901841254275fb4` |
| Vodka VISE archive | `5aa0f97e39d02b243a8465b8d86070fe13785b4905ff21730aad3ae4d32ced38` |
| Android build 51 | `ba26e79f1c5b5414e8cf46da176722a72beb58089638302895f36b5c67403c02` |

For a live check, use [an isolated profile and disposable Android 16 emulator](camera-signed.md). Start the game with the viewfinder open. Use a fresh desktop browser profile and install the APK served by that game's setup page. Follow [the private link instructions](guide.md#pair-android-without-a-camera). Check that the app displays the expected HTTPS address before confirmation, that the PC clears the private link after confirmation and that the game viewfinder returns after force-stopping and reopening the app.

We ran this check in isolated profiles with the in-game camera open. The PengVIn 0.3.3 process used the packaged Linux helper. Stock Vodka under Proton used the packaged VISE plugin with its embedded relay. We compared the running helper and loaded plugin with the builds above. Each game served the same signed APK to a fresh emulator. The emulator connected to the PC's LAN address over its virtual network without ADB forwarding.

| Game | How the test entered the link | Result |
| --- | --- | --- |
| PengVIn | Sent the desktop link as simulated keyboard input | The proposed address matched. The PC reported acceptance and cleared the link only after confirmation. The viewfinder returned after app restart. |
| Vodka | Tried simulated typing twice, then used Android Paste | The first attempt failed the review assertion. On the second the field contained 156 of 161 characters before review. Paste delivered all 161 characters and the app showed the expected address. Confirmation, desktop clearing and reconnection to the live viewfinder passed. |

The first Vodka failure did not record input length, so its cause is unresolved. For the successful Vodka run a temporary app placed the desktop text on the emulator clipboard. The automation checked the text twice before tapping **Review pairing link**. The desktop link never appeared in the test report. The emulator and clipboard fixture were discarded after the run. Both isolated game installations were restored, and all 108 live save hashes matched.

## Fold7 over router Wi-Fi

The Fold7 paired and reconnected in both games on December 28, 2026. Each run started with an empty preview installation and a new Chromium profile. The PC showed the private link on the packaged relay's setup page. We sent the text to the phone through wireless ADB and checked all 161 characters against the original before tapping **Review pairing link**. The PC still showed an unused code while Android displayed the correct HTTPS address. **Pair this phone** cleared the desktop link and opened the live game viewfinder.

| Runner | First connection | After force-stop and normal launch |
| --- | --- | --- |
| PengVIn 0.3.3 on Linux | Live viewfinder over Wi-Fi | Reconnected without another code |
| Stock Vodka under Proton with VISE 0.9.8 | Live viewfinder over Wi-Fi | Reconnected without another code |

For each connection the phone's route to the PC used `wlan0`, and the PC had an established connection on the Android listener from that Wi-Fi address. ADB forward and reverse lists were empty. We compared the running PengVIn helper and Vodka plugin to the packaged files and checked the plugin was loaded. The two temporary installations were removed after their runs. Package inventories and iFruit movie lists matched afterward. We restored both isolated game profiles and verified the 108 live save hashes.

The [side-by-side preview](development.md#side-by-side-android-checks) used package `com.gta6.ifruit.preview` with its own signing key. The code, resource table and other app assets matched the pinned build 51 byte for byte. The compiled manifest differed only in package name and explicit qualification of relative component names. The APK used on the Fold7 had SHA-256 `4477ebaa3e0c701590863387b52a59694bf77fdef561a01e68b5412415ce0802`. Rebuilding with a fresh test key changes the APK hash.

These are functional checks with one successful pairing per runner on the Fold7. They do not measure latency or reliability over time. The physical runs used simulated text input and left the phone clipboard alone. Android Paste was checked in emulation. The release-signed identity, cross-device clipboard services, other browsers and screen-reader announcements still need physical checks. REDMAGIC was locked during this session. Neither REDMAGIC nor Bogdy has been qualified for this new setup path.
