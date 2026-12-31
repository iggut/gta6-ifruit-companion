# Stop Android sharing from Quick Settings

Add **iFruit privacy** to your Android Quick Settings before starting a share. Open Quick Settings, choose the edit control and move **iFruit privacy** into the visible tiles. Keep it on the first page for quick access.

1. Start **Share to game** in Companion and select the app or screen in Android’s consent dialog.
2. To end the share from any app, open Quick Settings and tap **iFruit privacy · Stop sharing**. You can also use **Stop** on the ongoing sharing notification or return to Companion and use **Stop sharing**.
3. The tile becomes unavailable when sharing ends. A new session requires **Share to game** and a fresh Android consent prompt.

This control ends the current screen share. Your pairing stays saved. It cannot start or resume a share, dismiss the lock screen or hide content already delivered to the PC. If you share your entire screen, the game may show the notification shade before you tap Stop. Choose a single app in the Android prompt when available and keep private material off the shared surface.

## Checks

Run `bash android/tests/privacy/run.sh` from the project root to verify the stop-only state transitions, listener replacement and [Android tile binding](https://developer.android.com/develop/ui/views/quicksettings-tiles). The tile accepts binds only from callers holding Android’s system tile permission.

To test a stalled game connection, run `go test -race -run '^TestAndroidStopDuringUpload$' .` from `pengvin/ifruit-companion/native`. The relay cancels the current share’s upload when it receives Stop from the owning device. The test holds back the game’s reply, queues a second picture, and checks that Stop reaches the game over a fresh connection. A delayed request for the previous share or a request from another phone must leave the replacement share running.

Run `python3 android/tests/share_emulator.py` on a machine with the Android 36 emulator image and a built relay. It creates a disposable emulator, pairs the signed APK and shares a synthetic moving grid. It taps the tile in Quick Settings, checks that the projection and notification disappear, then taps the idle tile and checks that the relay receives no more frames.

The [live checks on PengVIn and stock Vodka](live-110.md#android-privacy-controls-in-both-games) confirmed that both in-game tiles returned to **Ready to share**. On Vodka, the last frame was briefly visible after Android stopped capture.

To check on a phone, use a test screen with no private content. Verify that pressing the idle tile never opens consent. During a share, press the tile and confirm that the Android projection indicator and sharing notification disappear. Confirm that the game stops receiving pictures. Start a new session and repeat with the notification’s Stop button, the in-app control and screen lock. Each new share should ask for consent again.

### Stock Vodka draw scheduling

Stopping a share leaves the Android tile open. Previously, the direct D3D12 renderer could defer the replacement screen until its 80 ms refresh interval when two uploads were pending or in flight. The first draw of a new idle revision now bypasses that scheduling check. The renderer still requires a free upload slot with a completed fence. This cannot recall a picture already submitted to the GPU.

Run `bash vodka/asi/tests/run.sh` after building the plugin. The draw test covers a stop one millisecond after a video draw with two occupied uploads, repeated idle draws, replacement video and revocation. The Rust reverse display tests check that Stop and lease expiry advance to a distinct idle revision while retaining the open tile.

We used the signed Android build 84 on a disposable Android 36 emulator, sharing only the moving grid to stock Vodka with VISE under Proton. The game log confirmed direct D3D12 presentation. Times below measure from issuing the Quick Settings tap to completion of each observation. The Android query and in-game sampling ran independently.

| Run | Android projection and notification gone by | Last grid sample | First idle sample | Final sample, still idle |
| --- | ---: | ---: | ---: | ---: |
| 1 | 170 ms | 638 ms | 706 ms | 3.567 s |
| 2 | 459 ms | 759 ms | 825 ms | 3.851 s |
| 3 | 255 ms | 210 ms | 272 ms | 3.638 s |

No grid reappeared after the first idle sample. Two runs were slower than the [earlier 289 ms observation](live-110.md#stop-during-an-upload). The test did not timestamp receipt of Stop inside the plugin or establish how much time each stage took. The scheduling test establishes priority under load. End-to-end latency remains variable and physical Quick Settings behaviour is unverified.
