# Set up and use iFruit Companion

Install the desktop package for [PengVIn](#pengvin) or [Vodka](#vodka), then [pair your phone](#pairing). Both packages include the signed app for **Android 10 or newer** and a web companion for browsers. The relay starts and stops with the game. Run one game at a time.

Use a trusted private network or Tailscale. The companion uses unencrypted HTTP. Keep the QR, pairing links, token and PIN private, and never forward the relay ports to the internet.

[Controls](#controls) · [Wake during cutscenes](#wake-during-cutscenes) · [Troubleshooting](#troubleshooting) · [Screenshots](#screenshots)

## PengVIn

1. In the Linux launcher, open **Mods → Browse**, search for **iFruit Companion** and check the version. Install and enable the mod. A version listed in the community catalog needs no custom source URL.
2. Allow network access for the bundled relay. PengVIn can keep the game itself isolated.
3. If you want the [optional renderer features](#optional-renderer-helper), install the helper now. Start the game and [pair your phone](#pairing).

For a manual install, close the game and extract the [Linux x86-64 package](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) into the launcher's mods directory. Replace the packaged `mod.toml` as well as the library. It declares `network = true`. Enable the mod in the launcher.

The native phone requires PengVIn's Screens and programs APIs, mod ABI 1.4 or newer. Directly attached VISE pages require ABI 1.6 and game version 1.0.2.1. Apps drawn through PengVIn's phone API require ABI 1.7 or newer and a compatible renderer. See [supported apps and versions](../pengvin/ifruit-companion/README.md#third-party-phone-apps).

### Optional renderer helper

Use this for complete BuckMe, News and Snapmatic pages, apps that paint through PengVIn's phone API, and third-person pickup on compatible builds. Supported VISE menus such as ViceGarage and The Contractor work without it.

Enable the mod, then close the launcher. For the standard Linux layout, run the following as your normal user. You need Python 3.11+, Git, GNU coreutils, systemd user services and PengVIn's Rust build tools.

```sh
helper="${XDG_DATA_HOME:-$HOME/.local/share}/PengVIn/mods/ifruit-companion/renderer.py"
python3 "$helper" install
```

The first build can take several minutes. The helper builds a separate copy and checks for compatible patches after launcher updates. **Restart the launcher after activation.** A running game keeps its original executable. Check the build log with `journalctl --user -u ifruit-pengvin-renderer.service -n 30`. See the [renderer instructions](../pengvin/ifruit-companion/README.md#pengvin-renderer-patch) for compatible revisions, manual builds and recovery.

To stay in third person, leave **Keep 3rd-person camera on phone** enabled and connect before taking out the in-game phone. If it's already open, stow it and wake it from Android. The helper leaves an existing first-person view alone.

**Before removing the mod**, run `python3 renderer.py uninstall` from the installed mod directory while the script is still there. If the launcher already removed the matching stock build, the current renderer stays in place until the next launcher update.

<details>
<summary>Build the PengVIn mod from source</summary>

Close the game. Use Rust and Go 1.23 or newer. The first build fetches the pinned Go dependency. From the repository root, replace the example `MODS` path with the directory your launcher uses.

```sh
MODS="/path/to/pengvin/mods"
mod=pengvin/ifruit-companion
cargo build --release --locked --manifest-path "$mod/Cargo.toml"
mkdir -p "$MODS/ifruit-companion"
cp "$mod/target/release/libpengvin_ifruit_companion.so" "$mod/mod.toml" \
   "$mod/README.md" "$mod/icon.svg" "$mod/renderer.py" \
   "$mod/pengvin-0.3.1-phone.patch" "$mod/pengvin-post-paint.patch" \
   "$mod/pengvin-phone-view.patch" "$MODS/ifruit-companion/"
```

Enable the mod and start the game once to create its pairing file.

</details>

## Vodka

Use stock Windows x64 `vodka.exe` on Windows or Proton. The tested runner is **Vodka v0.9.0-rc.2** with **retail Series X 1.0.2.1**, VISE 0.9.8 or newer, the matching native map and SDL3 gamepad support.

1. Close the game. If upgrading, back up manual installs outside the active plugin directory. Disable FruitBowl's companion, Phone2D, older phone camera plugins, `ifruit-thirdperson.asi` and `ifruit_companion_helper.luau`. Stop any old companion relay. FruitBowl uses the same ASI filename.
2. Install the [Vodka VISE ZIP](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) with your mod manager, or copy just `plugins/ifruit-companion.asi` into VISE's plugins directory.
3. Start stock `vodka.exe`. With the older launcher wrapper, set `VODKA_IFRUIT=0` to select it. The plugin runs its own relay inside the game. [Pair your phone](#pairing) and return to Story Mode.

Restart Vodka after changing plugins. For removal and migration, see the [ASI installation guide](../vodka/asi/INSTALL.md).

<details>
<summary>Legacy standalone Vodka source kit</summary>

This option builds a separate executable. Use a dedicated Vodka checkout at `1066fa2b1815` with Rust, `cargo-xwin` and Go 1.23+. The build script modifies that checkout and prints the path to the executable. Run it from the companion repository root.

```sh
./vodka/build.sh /path/to/vodka
```

1. Close the game. Copy the output to `app/vodka-ifruit.exe` beside `vodka.exe`. Disable any companion and third-person ASIs.
2. Back up the launcher batch file. Use [run-vicelauncher.cmd](../vodka/launch/run-vicelauncher.cmd) or the [Linux wrapper example](../vodka/launch/Play-Vodka.sh). The wrapper sets `LARP_IFRUIT=1`.
3. Launch once to create the pairing file. The standalone executable starts a Windows helper for the relay. Use `VODKA_IFRUIT=0` to return to stock Vodka.

See the [standalone guide](../vodka/README.md) for build and frame-rate options.

</details>

## Pairing

### Scan the QR

1. **On your PC**, open [desktop setup](http://127.0.0.1:18767/) while the game is running. It usually opens automatically the first time. Pick a private LAN or Tailscale IPv4 address your phone can reach.
2. **On your phone**, scan the QR with the camera. For Android, tap **Download Android APK** if needed. Your PC serves the signed app even without internet access. Allow installation from your browser if prompted. Install updates over the existing app to keep your pairing.
3. Return to the same browser tab and tap **Open & pair**. Check the PC address in the app, then tap **Pair this phone**. If you prefer a browser, choose **Use the web companion** on the scanned page.
4. Bring the desktop game back into focus. On later launches, open the paired app or browser.

Each code works once and expires after five minutes. Scanning or downloading the APK leaves it available. **New pairing code** revokes the previous code. Use a fresh one for each phone or browser. The Android app keeps its last working pairing until a new connection succeeds.

### Pair manually

Open **Setup** in Android and enter the PC relay URL, for example `http://192.168.1.20:8768`. Copy the `token` and four-digit `pin` from the game's pairing file, including any leading zeroes. Confirm the address and tap **Save and connect**. In a browser, open that same relay URL and enter the credentials.

| Desktop | Pairing file |
| --- | --- |
| PengVIn | `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` |
| Vodka on Windows | `%LOCALAPPDATA%\larp\ifruit_companion.json` |
| Vodka on Proton | `drive_c/users/steamuser/AppData/Local/larp/ifruit_companion.json` inside the active prefix |

To share one pairing between games, close both games, back up both files and copy just the `token` and `pin` values from one file to the other. Use the same PC address and relay port for both.

The browser stores credentials locally and may include them in image and WebSocket URLs. Android normally sends credentials in headers. **Legacy FruitBowl only** puts them in URLs and disables WebSocket. Use it only with an older server that requires query authentication.

<details>
<summary>Network settings and optional manual relay</summary>

| Endpoint | Use |
| --- | --- |
| `127.0.0.1:18767` | Desktop setup on the PC only |
| PC private IPv4 address, TCP `8768` | Phone connection. Restrict firewall access to trusted devices. |
| `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock` | Private PengVIn socket |
| `127.0.0.1:8769` | Vodka's local game API. Override with `LARP_PHONE_PORT`. |

The desktop page puts a random 128-bit code in the mobile URL fragment. The phone exchanges it for the token and PIN when you confirm pairing. Set `IFRUIT_NO_BROWSER=1` to suppress automatic browser launch.

The relay looks for an existing compatible service or the default LAN route. Changing the network adapter in desktop setup restarts the helper and invalidates pending codes. Set `IFRUIT_ADDRESS` before launch to pin a private IPv4 address. The helper rejects wildcard and public addresses.

If a compatible relay already owns port 8768, the game leaves it running. QR setup uses another available port and Android saves the normal relay port. If the firewall blocks the temporary port, pair manually or stop the old service before launching. The game leaves unrelated services alone.

If you are upgrading from v0.3.0, an old Python service can block the QR page. To switch to the bundled relay, close the game and run the following on Linux.

```sh
systemctl --user disable --now ifruit-companion.service
```

To manage your own relay, set `IFRUIT_AUTO_RELAY=0` before launching the game. From the repository root, replace the example IP with the PC's private address and install the optional Linux user service.

```sh
PC_IP=192.168.1.20
./relay/install-relay.sh --address "$PC_IP"
systemctl --user status ifruit-companion
```

Update this service separately when upgrading. For a foreground session, including on Windows, run the Python relay directly. Match `--vodka-port` to any custom `LARP_PHONE_PORT`.

```sh
python3 relay/ifruit-relay.py --address 192.168.1.20 --port 8768 --vodka-port 8769
```

The Python relay's terminal QR contains reusable credentials. Keep it private. See [relay setup](../relay/README.md) for socket overrides and other options.

</details>

<details>
<summary>Install the Android APK directly or build from source</summary>

For the latest desktop release, download the [matching signed APK](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/iFruitCompanion.apk). This checkout also includes a [bundled APK](../pengvin/ifruit-companion/native/assets/iFruitCompanion.apk).

For your own build, install JDK 17+, Android SDK platform 35 and build-tools 35.0.0. Set `ANDROID_HOME` if the SDK lives outside `~/Android/sdk`. An in-place update needs the same signing key as the installed APK. Run these commands from the repository root with your Android device connected.

```sh
./android/build.sh
adb install -r android/iFruitCompanion.apk
```

Pairing links and [ADB extras](../android/README.md#install-and-prefill-via-adb) can prefill the form. Confirm the address on the device.

</details>

## Controls

Open the paired app or tap the standby wallpaper to wake iFruit. Keep the game focused. **Tap or swipe up on the bottom handle** to open the controls sheet. It shows the actions available on the current page, stream presets and **Setup**.

| Action | Gesture or button |
| --- | --- |
| Open an app | Tap its icon. On the upright PengVIn home screen, swipe up for the next row, swipe down to return or use the arrows below the grid. |
| Browse VISE apps | Open **Apps** and tap a page dot to jump to that page. Tap an icon or its name to open the app. You can also swipe left or right between pages. Start away from the left edge to avoid Back. |
| Direct touch | Tap a visible item or drag to scroll. Gestures starting outside the picture send no input. |
| Directional app | Swipe to move the highlight. Tap anywhere to select the highlighted item. Check the highlight first. |
| Controller mode | Drag to move and hold for **X**. You can invert vertical swipes in **Setup**. |
| Back | Tap with two fingers, swipe right from the left edge, use Android Back or tap **Back** in the sheet. |
| Extra buttons | Use **Select**, **X**, **Y**, **LB** and **RB** when offered. Some PengVIn apps also offer **Wheel up**, **Wheel down** and **Rotate**. |
| Camera | Drag or turn on gyro to aim. Pinch or tap **+** and **−** to zoom. Use **Photo**, **Selfie**, **Light** or **Exit**. Let the photo finish saving before going back. |
| Stow | Tap **Stow** when available. If you close iFruit in the game, it stays closed until you wake it. |

**Loading…** means the next page is still opening. **Loading… · Back** means Back is already available. Early taps are discarded. Lift your finger and tap again when the label disappears. If **View only** or **Use the in-game phone** appears, use the desktop controls for that page. Closing the page restores normal touch.

In **Apps**, **TRAP**, the **Palmshift** catalog and a **ViceGarage** list with several tabs, swipe left for the next page or right for the previous one. Lift your finger to switch one page. Slide back to your starting point before lifting to cancel. You can also tap the bottom handle and choose **Previous** or **Next**. Those labels disappear when you leave the paged list.

In **ViceGarage**, drag left or right on a price slider or a setting with arrows and lift to change it by one step. The row where you start the drag wins, even when a different button is highlighted. To switch tabs, swipe across the tab bar, a lot or an empty area. Dragging across a purchase button leaves the value alone.

In **Palmshift**, swipe across the car photos to change pages. Drag across the category name at the top to change categories. In **Filters**, drag left or right on Category, Make, Sort, Favorites or Budget to adjust that row. Swipe up or down to move the highlight in the catalog or filters. Tap a car to inspect it.

On Android, the 512×1024 picture keeps its proportions. Tall screens extend the page colours into the top and bottom margins. Unfolded displays can have space at the sides. For a sideways PengVIn app, turn the handset to landscape. The handle moves into the right margin when it fits. With portrait lock, hold the handset with its top edge pointing left. See [Android display and rotation](../android/README.md#live-display).

In ViceGarage, The Contractor, TRAP, Boat Hoes and Trailer Hoes, swipe up to move down the list or down to move back. Lift to move up to five rows. The highlight stops at the first or last row. Slide back to the start before lifting to cancel. Wait until you see the new highlight before pressing **Select**.

In The Contractor, open **More → Controls** and tap a binding to change it with your keyboard or controller. If you tapped by mistake, press **Back** when Android shows **Back to cancel**. You’ll stay on Controls and keep the old binding. Once you start entering a key or button combination, finish it on that device.

### Reading messages while playing

When a supported mod sends a notification, look above or beside the live iFruit picture. If there’s no room, a short preview appears in the controls handle. **Tap the handle** to read more above the controls. The preview leaves game controls in place and stays off the camera and view-only pages.

The Contractor’s job texts appear when the game displays them. With supported versions of Real Garages VI, look for Marv’s texts when iFruit is put away. The SMS bubble plays the message sound. Fallback cards and tips stay quiet. A text can arrive even while Android says **Waiting for the game…**. Reading a preview leaves the message unread in the game. General gameplay tips stay on the PC.

### Taking calls from standby

Leave the paired Android app open after you put iFruit away. For incoming calls from supported VISE PhoneComms mods, tap **Answer** or **Decline**. Once connected, tap **End call**. Keep the game focused. The buttons work without waking iFruit or starting a video stream. Dialogue still plays in the game.

If a call interrupts the native iFruit screen on one device, Android pauses the picture and shows the call controls. With both ends updated, the picture returns automatically when the call ends if iFruit is still open in the game. A call taken from standby leaves you on standby. If you see the wallpaper, tap it to open iFruit.

Texts can still chime while the phone rings. When there’s room, you’ll see the message below the call buttons. Tapping it dismisses the preview and leaves the call alone. An undismissed text can stay visible for the rest of its original time when the picture returns.

On standby, tap a message or call preview without buttons to dismiss it locally. This leaves the message or call untouched in the game. After stowing iFruit or reconnecting, an active preview can return silently for the remainder of its original time. Dismissed previews stay hidden.

### Replying to timed requests

On PengVIn, leave the paired Android app open with iFruit put away. When a supported mod sends a request, the card shows the app, sender, message and time left. Scroll to read longer messages. Tap **Accept**, **Later** or **Decline** to send your choice to the mod. In TRAP, **Later** uses VICEHUSTLING’s configured delay.

Incoming calls take priority. If the request is still open after the call, you can reply then. The mod’s timer keeps running during the call. You can also tap the wallpaper to open iFruit and use the normal menus.

### Phone sounds

Android plays short local effects for navigation, messages, ringing and hanging up. Leave the companion open to hear alerts with iFruit stowed. Use media volume to adjust them or turn off **Phone sounds** in **Setup** and tap **Save and connect**. Vibration has its own switch. Silent and vibrate modes also mute the sounds.

PengVIn recognises selected game phone sounds and standard VISE PhoneComms alerts on supported versions. A game ringtone with a matching phone state can also show **iFruit · Ringing…** on standby for up to ten seconds. Check the game for caller details. Dismissing the preview leaves the call alone.

When a PhoneComms call connects or is declined, the Android ringtone stops even if a text chime is still playing. ViceHustling’s standard game ringtone also stops when the mod releases it. This requires both the updated companion mod and Android app.

With iFruit open, compatible mods can also play a short tone when an outgoing call rings, connects or ends. For example, opening the in-game **911** tile in Help Me plays a pickup effect on Android. The operator’s voice stays in the game. Outgoing tones stop when you put iFruit away.

Mods with their own alerts can signal the companion through [PengVIn](../pengvin/ifruit-companion/sdk/README.md#phone-sounds) or [VISE](../pengvin/ifruit-companion/VISE.md#phone-sounds). Android plays built-in effects. Custom ringtones, voice calls and the PC audio mix stay on the PC.

## Wake during cutscenes

Leave Android open on **Waiting for the game…**. It waits for the game and video connection before requesting a wake. Keep the same pairing.

- **PengVIn** waits for loading, fades and previous phone tasks to finish. If a save starts in a scripted idle pose, resume play to leave the pose. The phone can also wake in the driver's seat when the game gives it D-pad Up.
- **Vodka** checks [which action owns D-pad Up](../vodka/README.md#waking-during-a-cutscene). A script can still own the button after the character appears. Once the game returns it to the phone, iFruit can wake while the character stands still.

## Troubleshooting

| What you see | What to try |
| --- | --- |
| No QR on the PC | After pairing, the browser usually stays closed. Open [desktop setup](http://127.0.0.1:18767/) while the game runs. Check port 18767, PengVIn's network permission and any old Python relay. |
| Expired or used code | Choose **New pairing code** on the PC and rescan. If Android opened without pairing, return to the scanned tab and tap **Open & pair**. |
| Phone cannot connect | Check the selected PC address, firewall and TCP port 8768. On the handset, `127.0.0.1` points to the phone itself unless you set up forwarding. |
| Browser opens but the game is offline | Run only one game. Check that its integration is enabled and its socket or local game port is available. |
| HTTP 401 | Verify the token and all four PIN digits against the running game's pairing file. |
| HTTP 503 with `loading` or `unfocused` | Return focus to the game, dismiss desktop overlays and check whether the mission allows phone use. A rejected wake queues no input. |
| Reconnecting or frozen picture | Wait through loading and check the network. A stall cancels active gestures and suspends camera input. Check the game before repeating an action after a lost reply. A 60 FPS capture limit can exceed the game's phone redraw rate. |
| Blank BuckMe, News or Snapmatic page | Check the [renderer log](#optional-renderer-helper) and restart the launcher after activation. A failed patch can leave the stock renderer in use. |
| PengVIn camera cannot aim, zoom or take photos | Check write access to `/dev/uinput`. Paired devices can drive the virtual mouse while the phone camera is active and the game has focus. Keep credentials private. |
| Duplicate or missing Vodka controls | Use stock `vodka.exe` with only one companion. Enable SDL3 and check `vise.log` for positional touch and virtual gamepad readiness. |

Some mission-specific WhatUp replies still need testing. When reporting a problem, say whether you use PengVIn or Vodka. Include game and app versions, the screen or mission state and steps to reproduce. Remove addresses, pairing links, tokens and PINs from screenshots and logs.

## Screenshots

These are live captures from the development build on a REDMAGIC 9 with PengVIn.

| WhatUp | Apps | Controls |
| :---: | :---: | :---: |
| ![WhatUp conversations](images/phone-messages.png) | ![Eight installed apps in the VISE folder](images/phone-apps.png) | ![The bottom handle opens buttons, presets and Stow](images/phone-controls.png) |

### Browsing and buying

In Palmshift, tap a card to inspect the car. In the [touch-enabled shop build](../pengvin/ifruit-companion/sdk/README.md#pandamart-and-pandakea), tap a department or item to browse. Check the price and the highlighted action before pressing **Select** to confirm.

| Palmshift | PandaMart | Pandakea |
| :---: | :---: | :---: |
| ![Car cards and filters in Palmshift](images/phone-palmshift.png) | ![PandaMart vehicle categories](images/phone-pandamart.png) | ![Pandakea furniture departments](images/phone-pandakea.png) |

### Reading the controls

The Contractor shows **Loading… · Back** as soon as you can leave the page. In TRAP, tap a tab once the labels appear.

Stock Sunshine selects the highlighted action wherever you tap. Swipe to move the highlight first. If the screen refreshes during a press, check the current selection before trying again.

The [optional touch build](../pengvin/ifruit-companion/sdk/README.md#sunshine) lets you tap a row directly. Tap a partly visible card to bring it into view, then tap again to open it. On a [confirmation screen](images/phone-sunshine-confirm.png), tap **Cancel** to leave or use **Select** in the controls sheet to approve. GPS and delivery also require Select.

| The Contractor | Sunshine | TRAP |
| :---: | :---: | :---: |
| ![Back is available as The Contractor draws its menu](images/phone-loading.png) | ![Sunshine explains how to move and select the highlight](images/phone-sunshine.png) | ![Stash tab selected in TRAP](images/phone-trap.png) |

<details>
<summary>Earlier examples from Android, PengVIn and Vodka</summary>

The Android emulator examples use recorded frames and test credentials. For [pairing](images/android-setup.png), use your own PC's private address. See the [tall layout](images/android-home.png) and [earlier controls sheet](images/android-controls.png).

- **Android** · [Waiting for the game](images/android-waiting.png) · [Wide display](images/android-wide.png) · [Earlier controls](images/screenshot-android-controls.png)
- **PengVIn** · [Third person](images/screenshot-pengvin-3p.png) · [Home](images/screenshot-pengvin-home.jpg) · [BuckMe](images/screenshot-pengvin-buckme.jpg) · [News story](images/screenshot-pengvin-news-story.jpg) · [Snapmatic](images/screenshot-pengvin-snapmatic.jpg) · [Comments](images/screenshot-pengvin-snapmatic-comments.jpg) · [Gallery card](images/screenshot-pengvin-gallery-card.jpg) · [Full photo](images/screenshot-pengvin-gallery-full.jpg)
- **Vodka** · [Third person](images/screenshot-vodka-3p.png) · [Legacy standalone desktop](images/vodka-standalone.png) and [the matching phone stream](images/vodka-stream.jpg)

</details>

[Back to the project](../README.md)
