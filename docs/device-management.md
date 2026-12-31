# Manage PCs and paired devices

**Switch between PengVIn and Vodka on Android.** Pair each game once, then use **Setup → Saved PCs**. You can keep separate entries even when both games use the same PC address and port. Start the game you want to use before switching.

1. Pair the first game using the [secure Android code](guide.md#scan-the-qr). In **Saved PCs**, open the current entry and choose a name such as **PengVIn**. Tap **Rename**.
2. Start the other game. Choose **Add PC** and use that game's new code or [private link](guide.md#pair-android-without-a-camera). Name the new entry **Vodka**.
3. To switch back, select the saved entry and tap **Connect**. Android checks the connection before making it current. A failed switch leaves your previous pairing saved.
4. **Forget** removes just the selected entry from Android. Use the PC to withdraw access to that game.

**Switch on iPhone.** In [Settings → Saved PCs](ios.md#switch-between-games), rename each pairing and connect to the game you started. Selecting a different profile closes the current stream. A failed check leaves the previous profile selected for reconnection.

## Remove one phone or browser from the PC

With the game running, open [desktop setup](http://127.0.0.1:18767/) and expand **Paired devices**. Select **Refresh list** for a new snapshot. **In use** means a request or connection was open when you refreshed. Idle clients can reconnect until you revoke access.

- Each code redeemed through the 1.1 native relay creates a separate entry. Pairing the same phone twice creates two entries. The Android app sends the model name during secure pairing when available. Android compatibility mode appears as **Web**.
- Match the six-character reference with **Setup → Saved PCs** on Android or **Setup** in a paired browser. The reference identifies the pairing. It cannot sign in. You can **Rename** a phone or browser on the PC without changing the name you gave the game on Android.
- Choose **Revoke** and confirm the reference. The selected pairing loses access, including its live viewer, control socket and Android screen sharing. Other pairings keep working. If a response is lost, refresh the list before trying again.
- To use the revoked phone again, [pair with a fresh code](guide.md#scan-the-qr). Its previously saved credentials no longer work.

**If a device is lost**, revoke every entry it used on each game. **Unpair all devices** is the reliable choice for a missing older phone or an unknown pairing. Codes redeemed before 1.1 and manual sign-ins with the game's token and PIN share access and do not appear individually. To migrate those connections, use **Unpair all devices** once in each game, then pair each trusted client with its own code. An app update alone cannot separate copies of a shared credential.

## Storage and recovery

The native relay stores the device list next to the [game pairing file](guide.md#pair-manually), with the suffix `.devices.json`. This private file contains device labels, references, pairing times and credential verifiers. Keep it with the corresponding game profile. Do not post it or copy it between games. Restoring an older list with matching game credentials can restore an old pairing.

The relay saves changes before confirming them. If it cannot save the list, check free space and write access to the game settings directory. At 256 pairings, revoke unused entries before adding another. **Unpair all devices** changes the game's credentials, invalidating all individual and shared pairings for that game.

## Verification

Run `python3 scripts/test-native.py` for two disposable secure pairings against an isolated game fixture. It checks distinct credentials, status on both, independent rename, selective rejection, peer access and persistence across a managed relay restart. The packaged Chromium test in `scripts/test-setup.py` compares references, renames a browser, cancels and confirms revocation, and checks that reconnection fails. The Go suite also tests an open stream, an upgraded WebSocket, UDP sharing, browser query authentication, legacy sign-in, rotation and failed saves. The web tests cover cancellation, missing confirmation and clearing the reference.

For a live game, wait until the game accepts status requests. Finish any pending Android pairing first. Run `python3 scripts/check_devices.py --sockets --desktop-port 18767` with the actual desktop setup port. This replaces the pending Android code, creates two test entries on the running relay and removes those entries after checking access. With `--sockets`, the check also verifies that revoking one active WebSocket disconnects it while the other still answers a ping. Repeat on the other game. This probe does not exercise the Android UI, physical QR scanning, rendering or controller input.
