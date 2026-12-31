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
