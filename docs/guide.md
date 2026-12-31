# Set up and use iFruit Companion

Install the desktop package for [PengVIn](#pengvin) or [Vodka](#vodka), then [pair your phone](#pairing). Both packages include the signed app for **Android 10 or newer** and a web companion for browsers. The relay starts and stops with the game. Run one game at a time.

Use a trusted private network or Tailscale. Android secure pairing uses encrypted connections. Web setup uses unencrypted HTTP by default. Keep the QR, pairing links, token and PIN private, and never forward the relay ports to the internet.

[Controls](#controls) · [Wake during cutscenes](#wake-during-cutscenes) · [Troubleshooting](#troubleshooting) · [Screenshots](#screenshots)

See [interactive GPS](interactive-gps.md), [phone-kit setup](phone-kit.md) and the [in-game checks](live-110.md) for version 1.1.0.

## PengVIn

1. In the Linux launcher, open **Mods → Browse**, search for **iFruit Companion** and check the version. Install and enable the mod. A version listed in the community catalog needs no custom source URL.
2. Allow network access for the bundled relay. PengVIn can keep the game itself isolated.
3. If you want the [optional renderer features](#optional-renderer-helper), install the helper now. Start the game and [pair your phone](#pairing).

For a manual install, close PengVIn and extract the [Linux x86-64 package](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) outside the mods folder. In the extracted `ifruit-companion` folder, run `python3 install.py` and follow the prompts. Enable the mod in the launcher and allow the relay to use the network. The [guided installer](../pengvin/ifruit-companion/README.md#guided-installation-from-a-linux-archive) requires Python 3.11 or newer and supports verified upgrades, rollback, removal and repair. If you copied the previous mod folder by hand, run the newer helper with `python3 install.py --previous "/path/to/previous.tar.gz"` and use the original archive. If you used the helper before, run it without `--previous`. For a launcher-managed mod, use **Mods** in PengVIn.

The native phone requires PengVIn's Screens and programs APIs, mod ABI 1.4 or newer. Directly attached VISE pages require ABI 1.6 and game version 1.0.2.1. Apps drawn through PengVIn's phone API require ABI 1.7 or newer and a compatible renderer. See [supported apps and versions](../pengvin/ifruit-companion/README.md#third-party-phone-apps).

### Optional renderer helper

Use this for complete BuckMe, News and Snapmatic pages, apps that paint through PengVIn's phone API, third-person pickup and [Camera Pro buffer reuse](camera-readback.md) on compatible builds. Supported VISE menus such as ViceGarage and The Contractor work without it.

Enable the mod, then close the launcher. For the standard Linux layout, run the following as your normal user. You need Python 3.11+, Git, GNU coreutils, systemd user services and PengVIn's Rust build tools.

```sh
helper="${XDG_DATA_HOME:-$HOME/.local/share}/PengVIn/mods/ifruit-companion/renderer.py"
python3 "$helper" install
```

The first build can take several minutes. The helper builds a separate copy and checks for compatible patches after launcher updates. **Restart the launcher after activation.** A running game keeps its original executable. Check the build log with `journalctl --user -u ifruit-pengvin-renderer.service -n 30`. See the [renderer instructions](../pengvin/ifruit-companion/README.md#pengvin-renderer-patch) for compatible revisions, manual builds and recovery.

**Check Camera performance after an upgrade.** Run `python3 "$helper" status` to check the installed patch and the next launch without changing anything. If your installed helper predates this command, run `python3 renderer.py status` inside the newly extracted mod. A missing patch calls for a desktop mod update. If the patch is present but the markers are missing, check the build log for compatibility and restart PengVIn after activation. See the [REDMAGIC exit comparison](pengvin-exit.md) for the measured effect.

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
   "$mod/pengvin-phone-view.patch" "$mod/pengvin-camera-readback.patch" "$MODS/ifruit-companion/"
```

Enable the mod and start the game once to create its pairing file.

</details>

## Vodka

See the [runner matrix](compatibility.md) and [checked installer](../vodka/asi/INSTALL.md#checked-install-upgrade-and-removal).

Use stock Windows x64 `vodka.exe` on Windows or Proton. The tested runner is **Vodka v0.9.0-rc.2** with **retail Series X 1.0.2.1**, VISE 0.9.8 or 1.2.1, the matching native map and SDL3 gamepad support. [VISE 1.2.1 support](phone-mods.md#phone-wallpaper-on-stock-vodka) requires the local preview package. Check its included installer guide before upgrading.

1. Close the game. If upgrading, back up manual installs outside the active plugin directory. Disable FruitBowl's companion, Phone2D, older phone camera plugins, `ifruit-thirdperson.asi` and `ifruit_companion_helper.luau`. Stop any old companion relay. FruitBowl uses the same ASI filename.
2. Install the [Vodka VISE ZIP](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) with your mod manager or use [guided setup](../vodka/asi/INSTALL.md#checked-install-upgrade-and-removal) from the extracted ZIP. If you copied 0.8.0, 0.9.0 or the 1.0.0-rc.1 prerelease yourself, run **status** from the newer ZIP. Only choose [upgrade-manual](../vodka/asi/INSTALL.md#which-upgrade-should-i-use) when it identifies your original plugin. This keeps a verified rollback copy. The RC1 download predates support for upgrading from RC1.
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

If you cannot scan a QR code, [use a private link](#pair-android-without-a-camera).

### Scan the QR

1. **On your PC**, open [desktop setup](http://127.0.0.1:18767/) while the game is running. It usually opens automatically the first time. Under **Network and web security**, pick a private LAN or Tailscale IPv4 address your phone can reach.
2. **To install the app**, scan the initial **Install Android app** QR. Tap **Download Android APK**. The PC serves the signed app even without internet access. If the phone cannot open the install page, choose **Save the APK on this PC** in desktop setup and transfer the file to your phone. Allow installation from your browser if prompted. Install updates over the existing app to keep your pairing. If you prefer a browser, choose **Pair a browser** on the PC, scan its QR, tap **Use the web companion** and skip to step 4.
3. **To pair Android securely**, click **Pair Android securely** on the PC. Alternatively, open the in-game **Android** tile on a [supported runner](../android/README.md#share-android-with-the-in-game-phone) and press **Select** again. Leave the tile open. Scan the new QR. If the scanner only displays an `ifruit://` link, copy it into **PC address or pairing link** under **Setup** and tap **Review pairing link**. Check the PC address in iFruit Companion and tap **Pair this phone**.
4. Bring the game back into focus. On later launches, open the paired app or browser. See [driving and navigation](driving.md) for the standby dashboard.

| Code | Expires after | What it does |
| --- | --- | --- |
| Pair Android securely or in-game Android tile | 60 seconds | Binds the app to the relay certificate. Required for **Share to game**. Closing the tile cancels its pending code. |
| Install Android app | While the relay is available at this address | Opens the APK download page without issuing a pairing code. |
| Pair a browser | 5 minutes | Pairs a browser. Under **Android compatibility mode**, **Open in Android via web** uses the web connection and cannot start screen sharing. |

Each pairing code pairs one client. Scanning and downloading the APK leave the code unused. Issuing a new code of the same type replaces the previous one. Android keeps its last working pairing until a new connection succeeds. To keep separate PengVIn and Vodka connections, use [Setup → Saved PCs](device-management.md). On the PC, **Paired devices** lets you rename or revoke one pairing at a time.

### Pair Android without a camera

1. On the PC, open [desktop setup](http://127.0.0.1:18767/) while the game runs. If you need the app, choose **Save the APK on this PC**, transfer it to your phone and install it first.
2. Open **Setup** in the app. On the PC choose **Pair Android securely**, then **Show private link**. The field selects the link for you. Choose **Copy link** or copy the selection with your keyboard.
3. Transfer the link privately to your own phone. Paste it into **PC address or pairing link** and tap **Review pairing link**. Match the address and port to **Android app** on the PC before tapping **Pair this phone**.
4. Clear the link from your clipboard and any clipboard history on both devices. Avoid public chats, screenshots and shared documents. Anyone with the unused link who can reach the PC can pair.

The link and QR share a single 60-second timer. Copying the link leaves the timer running. Hiding the link clears the field and leaves the QR valid. If time runs out or another tab or the game replaces your code, choose **Pair Android securely** again. If you were using the private link controls, focus returns to that button. Press **Enter** for a fresh code. For a second phone, finish pairing the first one before requesting the next code.

### If Android pairing times out

Build 44 shows the port when Android cannot open a TCP connection in time during secure pairing. A timeout alone cannot tell you whether the PC is offline, the address is wrong or the network is blocking the port. Keep secure pairing enabled. If you see a different error, start with a fresh QR and check that you selected the right PC.

1. Check that both devices are on the same trusted network and the **Android app** address in [desktop setup](http://127.0.0.1:18767/) belongs to this PC.
2. Open **Android connection help**. Choose a free TCP port your firewall already allows from your phone, between 1024 and 65535 and different from the web port. UDP on that port is optional for video. Keep access limited to trusted devices.
3. Click **Apply** and confirm. This disconnects Android clients. Scan the new secure QR and tap **Pair this phone**. Click **Pair Android securely** for a fresh code for each additional phone.

The game remembers the port. **Use default** restores 9768 for a game-managed relay, even after you change the browser port. Changing ports leaves firewall rules, web setup and credentials alone. Use [Paired devices](device-management.md#remove-one-phone-or-browser-from-the-pc) to revoke individual pairings or **Unpair all devices** for shared credentials. If the launcher sets `IFRUIT_ANDROID_PORT`, remove or change that override and restart the game to change the port.

### If the browser or APK download page will not open

1. Check that the phone and PC are on the same trusted network. Open [desktop setup](http://127.0.0.1:18767/) on the PC. If you only need the installer, choose **Save the APK on this PC** and transfer it to the phone.
2. To move the web page, finish any downloads first. If you want to remove saved credentials from a browser, choose **Forget this browser** on the old page before moving. Browser storage is separate for each port.
3. Under **Browser and download connection help**, enter a free TCP port from 1024 to 65535 that your firewall already allows from the phone. Choose a port different from **Android app**. Click **Apply web port** and confirm.
4. Choose **Install Android app** or **Pair a browser** and scan the new QR on the phone. Success on the PC means the relay can listen. Opening the page from the phone checks that the network lets it through.

This disconnects web clients, including Android in web compatibility mode. Encrypted Android keeps its own address. Changing ports leaves firewall rules and credentials unchanged. Use [Paired devices](device-management.md#remove-one-phone-or-browser-from-the-pc) to revoke individual pairings or **Unpair all devices** for shared credentials.

The game remembers the setting. **Use default 8768** restores the original port. If a port is busy, choose another or free it and retry. If the controls are disabled, check the standalone relay or launcher's `--port` setting and restart that relay after changing it.

### Pair manually

Use this option for the web connection. For encrypted Android screen sharing, [scan the secure QR](#scan-the-qr).

Open **Setup** in Android and enter the PC relay URL, for example `http://192.168.1.20:8768`. Copy the `token` and four-digit `pin` from the game's pairing file, including any leading zeroes. Confirm the address and tap **Save and connect**. In a browser, open that same relay URL and enter the credentials.

| Desktop | Pairing file |
| --- | --- |
| PengVIn | `<mods-dir>/.pengvin/data/ifruit-companion/companion.json` |
| Vodka on Windows | `%LOCALAPPDATA%\larp\ifruit_companion.json` |
| Vodka on Proton | `drive_c/users/steamuser/AppData/Local/larp/ifruit_companion.json` inside the active prefix |

Manual sign-ins with these credentials share access and cannot be revoked individually. To switch games on Android, pair each one separately using [Saved PCs](device-management.md).

The browser stores credentials locally and may include them in image and WebSocket URLs. Android normally sends credentials in headers. **Legacy FruitBowl only** puts them in URLs and disables WebSocket. Use it only with an older server that requires query authentication.

<details>
<summary>Network settings and optional manual relay</summary>

| Endpoint | Use |
| --- | --- |
| `127.0.0.1:18767` | Desktop setup on the PC only |
| PC private IPv4 address, TCP `8768` | Web pairing and APK download. Restrict firewall access to trusted devices. |
| PC private IPv4 address, TCP and UDP `9768` | Android pairing and streaming. TCP carries the secure connection and fallback video. UDP is optional. |
| `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock` | Private PengVIn socket |
| `127.0.0.1:8769` | Vodka's local game API. Override with `LARP_PHONE_PORT`. |

The desktop page puts a random 128-bit code in the mobile URL fragment. The phone exchanges it for the token and PIN when you confirm pairing. Set `IFRUIT_NO_BROWSER=1` to suppress automatic browser launch.

The relay looks for an existing compatible service or the default LAN route. Changing the network adapter in desktop setup restarts the helper and invalidates pending codes. Set `IFRUIT_ADDRESS` before launch to pin a private IPv4 address. The helper rejects wildcard and public addresses.

[Android connection help](#if-android-pairing-times-out) saves a custom port beside the game's pairing file with the suffix `.android-port`. A launcher or standalone relay can override this with `IFRUIT_ANDROID_PORT` at startup.

[Browser and download connection help](#if-the-browser-or-apk-download-page-will-not-open) saves the game's web port beside the pairing file with the suffix `.web-port`. A manual relay with `--port` uses that port and defaults to the launch port plus 1000 for Android.

If a compatible relay already owns the requested web port, the game leaves it running. QR setup uses another available port and Android saves the normal relay port. If the firewall blocks the temporary port, pair manually or stop the old service before launching. The game leaves unrelated services alone.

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

### Remove a pairing

Open **Setup** from standby or the bottom controls. On Android, check the PC address in the confirmation dialog. It shows the saved PC even if you just opened a different QR link.

- **Paired devices → Revoke** in desktop setup disconnects one pairing made through the 1.1 native relay. [Check the device reference](device-management.md#remove-one-phone-or-browser-from-the-pc) before confirming. Revoke each entry the lost device used.
- **Forget this PC** on Android or **Forget this browser** on the web removes the local pairing. You can do this offline. Other devices keep their access. Close any other open companion tabs.
- **Unpair all devices** changes the credentials on the PC and disconnects everyone. Keep the game running. Use this option if you lose a phone that had a shared pairing from an older release or signed in manually. Confirm the action, then reopen setup after the relay restarts. Generate and redeem one new code at a time for each device you still trust.

If another device or the PC removes your access during viewing, Android shows **Pairing rejected** and stops the video. Open **Setup** to check the saved PC. Scan a fresh code from the PC you trust. If setup is restarting, wait a few seconds and reopen it. A rejected sign-in alone does not tell you who changed access.

On the web, **The PC rejected this pairing** opens Setup and stops automatic retries. Check the PC address, then scan a new **Pair a browser** code or enter the current token and PIN. The saved pairing stays in this browser until you replace it or choose **Forget this browser**.

If the app cannot confirm unpairing, **other devices may still have access**. A lost reply can also mean the PC already changed its credentials. Check the game and Wi-Fi. Retry if the saved pairing still works. Otherwise open setup on the PC and unpair there before reconnecting.

## Controls

Open the paired app or tap the standby wallpaper to wake iFruit. Keep the game focused. On Vodka and Bogdy with the VISE plugin, the picture can appear while the phone is still opening. Wait for controls to become available. If you touched the screen early, lift your finger and check which page opened. If a conversation appears, return to the home grid before tapping Camera. **Tap or swipe up on the bottom handle** to open the controls sheet. It shows the actions available on the current page, stream presets and **Setup**.

With the [optional Garage Lens build](../pengvin/ifruit-companion/sdk/README.md#garage-lens), open **Scooter Bros → My Vehicles**. Tap **Preview** on the bottom handle to expand the vehicle card. Tap **Previous** or **Next** below the picture to move the highlight without choosing a vehicle. Dimmed buttons mark unavailable directions. If only the picture appears, use the original controls. Close the sheet to return to the full list.

| Action | Gesture or button |
| --- | --- |
| Open an app | Tap its icon. On the upright PengVIn home screen, swipe up for the next row, swipe down to return or use the arrows below the grid. |
| Browse VISE apps on PengVIn | Open **Apps** and tap a page dot to jump to that page. Tap an icon or its name to open the app. You can also swipe left or right between pages. Start away from the left edge to avoid Back. |
| Direct touch | Tap a visible item or drag to scroll. Gestures starting outside the picture send no input. |
| [Apps and Palmshift on Vodka](phone-mods.md#apps-and-palmshift-on-stock-vodka) | Tap **Apps**. By default, swipe to move the highlight and tap to select it. With [optional Apps touch](../vodka/asi/INSTALL.md#tap-icons-in-vise-apps), tap the icon or label you want, even if another app is highlighted. Inside Palmshift, the default controls are directional. With [Palmshift touch](../vodka/asi/INSTALL.md#tap-cars-in-palmshift-rt), tap cars, filters, letters or the garage directly. A tap on a purchase confirmation acts immediately. Use Android **Back** to return home. Use **Enter** and **Backspace** on the desktop. In Apps, the mapped Back key closes the folder. Press it again from home to stow the phone. |
| [TRAP on stock Vodka](phone-mods.md#trap-and-palmshift-on-stock-vodka) | Select **TRAP** in Apps. With [optional TRAP touch](../vodka/asi/INSTALL.md#trap-in-vicehustling), tap a tab to switch pages, swipe to move the highlight and use **Back** to exit. **Tapping a row acts immediately.** The default remote view is read-only. Use **I** or **K** on the desktop to move and **O** to close. |
| Directional app | Swipe to move the highlight. Tap anywhere to select the highlighted item. Check the highlight first. |
| Controller mode | Drag to move and hold for **X**. You can invert vertical swipes in **Setup**. |
| Back | Tap with two fingers, swipe right from the left edge, use Android Back or tap **Back** in the sheet. |
| Extra buttons | Use **Select**, **X**, **Y**, **LB** and **RB** when offered. Some PengVIn apps also offer **Wheel up**, **Wheel down** and **Rotate**. |
| Camera | Drag or turn on gyro to aim. Pinch or tap **+** and **−** to zoom. Use **Photo**, **Selfie**, **Light** or **Exit**. Let the photo finish saving before going back. Tap **Exit** once. If Camera stays open, wait half a second and try again. [Repeated presses](camera-exit.md) can be combined while the game is closing Camera. On Android, tap **Record** to start a [silent video](camera-pro.md). If you [exit while recording](camera-exit-recording.md), check **Movies/iFruit**. [PC copy](camera-pro.md#save-a-second-video-from-the-pc) can fill Wi-Fi gaps in short recordings. |
| Stow | Tap **Stow** when available. If you close iFruit in the game, it stays closed until you wake it. |

**Loading…** means the next page is still opening. **Loading… · Back** means Back is already available. Early taps are discarded. Lift your finger and tap again when the label disappears. If **View only** or **Use the in-game phone** appears, use the desktop controls for that page. Closing the page restores normal touch.

In PengVIn **Gallery**, open **My Photos** and tap a thumbnail. Swipe left across the picture for the next photo or right for the previous one. Start away from the left edge to avoid the Back gesture. The game wraps around at the ends. Tap **…** for the game’s photo options or use **Back** to return to the grid.

On older builds that show only a photo card, tap the card for a full-screen view. Tap again or use **Back** to return to the card. You can swipe in either view. This browser stops at the first and last photos.

On PengVIn, swipe left for the next page or right for the previous one. This works in **Apps**, **TRAP**, the **Palmshift** catalog and **ViceGarage** lists with several tabs. Lift your finger to switch one page. Slide back to your starting point before lifting to cancel. You can also tap the bottom handle and choose **Previous** or **Next**. Those labels disappear when you leave the paged list.

In **ViceGarage**, drag left or right on a price slider or a setting with arrows and lift to change it by one step. The row where you start the drag wins, even when a different button is highlighted. To switch tabs, swipe across the tab bar, a lot or an empty area. Dragging across a purchase button leaves the value alone.

In **ViceGarage 0.5**, tap **Cars** and choose a garage. Inside a garage, swipe left to jump forward eight spaces or right to go back eight. Tap a car to choose its destination garage, then tap the space you want. **An empty destination moves the car immediately.** For an occupied space, review the swap and choose Yes or No. The arrow in the upper left goes back one page. Wait for the garage to update after each choice.

In **Palmshift** on PengVIn, swipe across the car photos to change pages. Drag across the category name at the top to change categories. In **Filters**, drag left or right on Category, Make, Sort, Favorites, Budget or Language to adjust that row. Palmshift 2.0.0-pengvin.1 also has a **Prices** row. Drag right to raise catalog prices by 10 percentage points or left to lower them. The setting ranges from 10% to 500%. Swipe up or down to move the highlight in the catalog or filters. Tap a car to inspect it.

On PengVIn, in **Palmshift → Filters → Search**, tap the search box above the letter grid to type on Android. Enter up to 20 letters (A–Z), digits, spaces or hyphens. **Search** replaces the filter. **Clear** removes it. **Cancel** keeps your previous search. Incoming messages can chime and appear above the keyboard while you type. If desktop input changes the page or filter, Android drops the unsent draft and closes the keyboard. Tap **OK** in Palmshift to return to Filters. You can still use the letter grid or desktop keyboard. Use only vehicle keywords because other VISE scripts can see the submitted text.

On Android, the 512×1024 picture keeps its proportions. Tall screens extend the page colours into the top and bottom margins. Unfolded displays can have space at the sides. For a sideways PengVIn app, turn the handset to landscape. The handle moves into the right margin when it fits. With portrait lock, hold the handset with its top edge pointing left. See [Android display and rotation](../android/README.md#live-display).

In ViceGarage, The Contractor, TRAP, Boat Hoes and Trailer Hoes, swipe up to move down the list or down to move back. Lift to move up to five rows. The highlight stops at the first or last row. Slide back to the start before lifting to cancel. Wait until you see the new highlight before pressing **Select**.

In The Contractor, open **More → Controls** and tap a binding to change it with your keyboard or controller. If you tapped by mistake, press **Back** when Android shows **Back to cancel**. You’ll stay on Controls and keep the old binding. Once you start entering a key or button combination, finish it on that device.

### Reading messages while playing

When a supported mod sends a notification, look above or beside the live iFruit picture. If there’s no room, a short preview appears in the controls handle. **Tap the handle** to read more above the controls. The preview leaves game controls in place and stays off the camera and view-only pages.

The Contractor’s job texts appear when the game displays them. With **Phone sounds** enabled, each new job text can chime on Android. Ordinary help tips stay silent. With Real Garages VI 0.20.0-pengvin.1 or 0.17.2-pengvin.1, look for Marv’s texts when iFruit is put away. Reloading a save restores the conversation silently. The SMS bubble plays the message sound. Fallback cards and tips stay quiet. A text can arrive even while Android says **Waiting for the game…**. Reading a preview leaves the message unread in the game. General gameplay tips stay on the PC.

### Taking calls from standby

**Vodka and experimental Bogdy** show [PhoneComms banners](phone-mods.md#vodka-phonecomms-banners) in the paired Android app. Put iFruit away to see the incoming caller. Answer or decline in the game by default. For supported mods you can [enable Android call controls](../vodka/asi/INSTALL.md#optional-android-call-controls) after a checked install. The banner clears after ten seconds or when the matching call ends. If a call is ringing before iFruit first opens, leave Android connected on **Waiting for the game…**. It can [wake automatically after the call](phone-mods.md#first-wake-on-stock-vodka-and-bogdy).

**PengVIn** supports call controls. Leave the paired Android app open after you put iFruit away. For incoming calls from supported VISE PhoneComms mods, tap **Answer** or **Decline**. Once connected, tap **End call**. Keep the game focused. The buttons work without waking iFruit or starting a video stream. Dialogue still plays in the game.

When a mod places a standard PhoneComms call, tap **Cancel** while Android shows **Calling…**. A fast connection can go straight to **End call**. Tap that button to hang up. A press started while dialing cannot end a connected call. Updated builds show the game’s call timer next to **Connected** for calls in either direction.

**On stock Vodka**, check that the call timer stops after tapping **End call**. We saw a [missed tap on REDMAGIC](phone-mods.md#live-call-handoff-after-upgrading). If the same call stays connected, use the in-game controls to hang up.

If a call interrupts the native iFruit screen on one device, Android pauses the picture and shows the call controls. On PengVIn this also works during [Palmshift Search](phone-mods.md#redmagic-search-and-call-interruptions). A call closes the search editor and discards unsubmitted text. Your applied filter stays in the game. Tap the search field again to type. With both ends updated, the picture returns automatically when the call ends if iFruit is still open in the game. A call taken from standby leaves you on standby. If you see the wallpaper, tap it to open iFruit.

Texts can still chime while the phone rings. When there’s room, you’ll see the message below the call buttons. Tapping it dismisses the preview and leaves the call alone. An undismissed text can stay visible for the rest of its original time when the picture returns.

On standby, tap a message or call preview without buttons to dismiss it locally. This leaves the message or call untouched in the game. After stowing iFruit or reconnecting, an active preview can return silently for the remainder of its original time. Dismissed previews stay hidden.

**ViceNet texts** can appear on standby or above another app without taking control of that app. On PengVIn, the standard ViceNet 2.2.40-pengvin.1 and 2.3.2-pengvin.1 notification scripts work with the updated companion mod. Android plays one chime when the game accepts the phone notification. If ViceNet falls back to a card, the preview stays silent. See the [VISE compatibility notes](../pengvin/ifruit-companion/sdk/README.md#vicenet) before testing either version.

### Replying to timed requests

On PengVIn, leave the paired Android app open with iFruit put away. When a supported mod sends a request, the card shows the app, sender, message and time left. Scroll to read longer messages. Tap **Accept**, **Later** or **Decline** to send your choice to the mod. In TRAP, **Later** uses VICEHUSTLING’s configured delay.

If a TRAP request arrives while you’re typing in **Palmshift → Filters → Search** on PengVIn, the timer keeps running. With the [supported mod versions](phone-mods.md#typing-during-live-trap-requests), desktop **N**, **H** and **Y** type letters in Search. To answer on Android, leave Search and put iFruit away. The request will appear on standby if there’s still time. The desktop shortcuts work again outside Search.

For a [supported TRAP delivery on PengVIn](phone-mods.md#trap-delivery-navigation), get in a vehicle and put iFruit away to see directions on Android. Your map pin takes priority. Clear it in the game to follow the active delivery again. If the game has no matching road route, **Direct to pin** shows the direction and straight-line distance. Walk-ups and future bookings don’t set a destination.

**Arrived** means you’re within 35 m. Wait for the in-game handover prompt before completing the delivery. If you’re using the car, give the customer time to get in. The dashboard clears the delivery route when the job ends.

Incoming calls take priority. If the request is still open after the call, you can reply then. The mod’s timer keeps running during the call. You can also tap the wallpaper to open iFruit and use the normal menus.

### Phone sounds

Android plays short local effects for navigation, messages, ringing and hanging up. Leave the companion open to hear alerts with iFruit stowed. Use media volume to adjust them or turn off **Phone sounds** in **Setup** and tap **Save and connect**. Vibration has its own switch. Silent and vibrate modes also mute the sounds.

With a live PengVIn connection, use the desktop arrow keys to browse a native list such as Messages or My Vehicles. Android plays a tick when the game moves the highlight. Pressing against the end of the list stays quiet. Desktop movement never triggers the handset’s touch vibration.

In **Apps**, ViceGarage, The Contractor, TRAP, Boat Hoes, Trailer Hoes, Palmshift, VI-Stance and the FruitBridge launcher, listen for a click when the menu accepts a tap and a tick when a swipe changes the selection. Tapping an empty area or swiping past the end of a list stays silent. With the updated Android app and host, you see your touch immediately and feel a short vibration when the menu accepts it. A click confirms the button press. Check the app for the result of a booking or delivery.

Keyboard and controller navigation also plays on Android in those menus. In VI-Stance, release a preset to apply it or hold to save. Listen for the click when the command is accepted. The separate F6 panel stays silent. In FruitBridge, the sounds follow the launcher and microphone picker. They stop while you use the Android device inside FruitBridge.

With the latest PengVIn renderer helper and companion mod, other registered phone apps can play navigation sounds too. Keep the game in focus and the app visible on Android. Try the arrow keys or D-pad, Select and Back. In directional apps like **PengTube**, Android also waits for the app to handle a swipe or tap before playing the sound. You can still feel the gesture immediately if vibration is enabled. An app that reports its layout can stay quiet at the end of a list. In older apps, you may hear a tick whenever the app accepts a direction.

PengVIn recognises selected game phone sounds and standard VISE PhoneComms alerts on supported versions. A game ringtone with a matching phone state can also show **iFruit · Ringing…** on standby for up to ten seconds. The caller’s name can appear a moment later if the game supplies it. Answer in the game. Dismissing the preview leaves the call alone.

When a PhoneComms call connects or is declined, the Android ringtone stops even if a text chime is still playing. ViceHustling’s standard game ringtone also stops when the mod releases it. This requires both the updated companion mod and Android app.

With iFruit open, compatible mods can also play a short tone when an outgoing call rings, connects or ends. With the updated PengVIn and Android builds, opening the in-game **911** tile in Help Me plays the pickup effect and the operator’s greeting on Android. The phone also plays the mod’s prerecorded service responses, goodbye and tow-truck prompts. Adjust **Voice & phone volume** in Help Me to change the voice level. Outgoing audio stops when you put iFruit away.

Mods with their own alerts can signal the companion through [PengVIn](../pengvin/ifruit-companion/sdk/README.md#phone-sounds) or [VISE](../pengvin/ifruit-companion/VISE.md#phone-sounds). Android plays built-in effects. Custom ringtones, live conversations and the PC audio mix stay on the PC.

## Wake during cutscenes

Leave Android open on **Waiting for the game…**. It waits for the game and video connection before requesting a wake. Keep the same pairing.

- **PengVIn** waits for loading, fades and previous phone tasks to finish. If a save starts in a scripted idle pose, resume play to leave the pose. The phone can also wake in the driver's seat when the game gives it D-pad Up.
- **Vodka** checks [which action owns D-pad Up](../vodka/README.md#waking-during-a-cutscene). A script can still own the button after the character appears. Once the game returns it to the phone, iFruit can wake while the character stands still.

## Troubleshooting

| What you see | What to try |
| --- | --- |
| Blank game window before the menu on Vodka or Bogdy | Run the [read-only startup check](vise-startup.md) from the extracted VISE ZIP. If the log stops at map sprite setup, keep a private copy. Once the game closes, retry with the same settings. Keep your pairing and saves. |
| No QR on the PC | After pairing, the browser usually stays closed. Open [desktop setup](http://127.0.0.1:18767/) while the game runs. Check port 18767, PengVIn's network permission and any old Python relay. |
| Expired, replaced or used code | Choose **Pair Android securely** for the installed app or **Pair a browser** for a browser. Scan the fresh QR. |
| Phone cannot connect | Check the selected PC address, firewall and port shown on the PC. See [Android connection help](#if-android-pairing-times-out). The defaults are TCP 8768 for web and TCP 9768 for secure Android, with optional UDP 9768 for video. On the handset, `127.0.0.1` points to the phone itself unless you set up forwarding. |
| Browser opens but the game is offline | Run only one game. Check that its integration is enabled and its socket or local game port is available. |
| HTTP 401 | Verify the token and all four PIN digits against the running game's pairing file. |
| HTTP 503 with `loading` or `unfocused` | Return focus to the game, dismiss desktop overlays and check whether the mission allows phone use. A rejected wake queues no input. |
| Browser shows **Reconnecting video…** | Wait for the picture to return before using the controls. If the game has resumed and the image stays frozen, reload the tab. See [video recovery](browser-video.md). |
| Camera shows a lock and **Unavailable** in a vehicle | Park, put the game phone away, get out and open Camera on foot. |
| Reconnecting or frozen picture | Wait through loading and check the network. A stall cancels active gestures and suspends camera input. Check the game before repeating an action after a lost reply. A 60 FPS capture limit can exceed the game's phone redraw rate. |
| Blank BuckMe, News or Snapmatic page | Check the [renderer log](#optional-renderer-helper) and restart the launcher after activation. A failed patch can leave the stock renderer in use. |
| The viewfinder or saved video pauses during a pan | Stop any second viewer and repeat the turn. If pauses continue, try [Early pacing](camera-pro.md#early-pacing-for-one-phone) on this phone. In **Last clip**, tap **Details** and check the longest interval. For a take you want to keep, enable [Also save a copy from the PC](camera-pro.md#save-a-second-video-from-the-pc) before recording. Compare the two clips before deleting either one. |
| PengVIn camera cannot aim, zoom or take photos | Keep the game focused and the in-game camera open. Check that no other mod is controlling the phone. Aim uses native look controls. Zoom and shutter use the game input queue. No extra Linux input permissions are needed. |
| Duplicate or missing Vodka controls | Use stock `vodka.exe` with only one companion. Enable SDL3 and check `vise.log` for positional touch and virtual gamepad readiness. |

Some mission-specific WhatUp replies still need testing. When reporting a problem, say whether you use PengVIn or Vodka. Include game and app versions, the screen or mission state and steps to reproduce. Remove addresses, pairing links, tokens and PINs from screenshots and logs.

## Screenshots

These are live captures on a REDMAGIC 9 with PengVIn.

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

In **VI-Stance**, tap a preset to apply it or hold for at least 0.8 seconds and release to save it. The center badge changes which controls appear. If a vehicle command stays quiet, check that you have a vehicle selected and the app is ready.

In **FruitBridge**, tap a row to review the prompt. For **Virtual Android**, wait at least 0.6 seconds and tap the same row again. Use Enter in the game to confirm **Physical Android** over USB. Back cancels a prompt or returns from the external display to the launcher. Use the provider’s controls for the external display.

Stock Sunshine selects the highlighted action wherever you tap. Swipe to move the highlight first. If the screen refreshes during a press, check the current selection before trying again.

The [optional touch build](../pengvin/ifruit-companion/sdk/README.md#sunshine) lets you tap a row directly. Tap a partly visible card to bring it into view, then tap again to open it. On a [confirmation screen](images/phone-sunshine-confirm.png), tap **Cancel** to leave or use **Select** in the controls sheet to approve. GPS and delivery also require Select.

| The Contractor | Sunshine | TRAP |
| :---: | :---: | :---: |
| ![Back is available as The Contractor draws its menu](images/phone-loading.png) | ![Sunshine explains how to move and select the highlight](images/phone-sunshine.png) | ![Stash tab selected in TRAP](images/phone-trap.png) |

### Calls, alerts, camera and typing

Incoming PhoneComms calls, live and standby notifications, timed **TRAP** requests, the live camera viewfinder and Android keyboard typing in **PengTube**:

| Incoming call and text | Connected call | Timed request (TRAP) |
| :---: | :---: | :---: |
| ![Harbor Dispatch incoming call with Decline and Answer buttons and a Marina text underneath](images/phone-call-incoming.png) | ![Connected call with End call button and a Marina message below](images/phone-call-connected.png) | ![TRAP timed offer from Carmen with 40s countdown and Decline, Later, Accept buttons](images/phone-offer.png) |

| Standby text | Live notification banner | Expanded alert and controls |
| :---: | :---: | :---: |
| ![Marv Tolliver message from Real Garages VI on the standby screen](images/phone-notification-standby.png) | ![Marina message banner floating above the Kelly County Weather screen](images/phone-notification.png) | ![Contractor notification expanded above the Android controls sheet](images/phone-notification-expanded.png) |

| Live camera viewfinder | Android keyboard typing |
| :---: | :---: |
| ![Live iFruit camera viewfinder with Photo, Selfie, Light, zoom and gyro controls](images/phone-camera.png) | ![Native Android keyboard inserting text into PengTube search](images/phone-typing.png) |

<details>
<summary>Earlier examples from Android, PengVIn and Vodka</summary>

The Android emulator examples use recorded frames and test credentials. For [pairing](images/android-setup.png), use your own PC's private address. See the [tall layout](images/android-home.png) and [earlier controls sheet](images/android-controls.png).

- **Android** · [Waiting for the game](images/android-waiting.png) · [Wide display](images/android-wide.png) · [Earlier controls](images/screenshot-android-controls.png)
- **PengVIn** · [Third person](images/screenshot-pengvin-3p.png) · [Home](images/screenshot-pengvin-home.jpg) · [BuckMe](images/screenshot-pengvin-buckme.jpg) · [News story](images/screenshot-pengvin-news-story.jpg) · [Snapmatic](images/screenshot-pengvin-snapmatic.jpg) · [Comments](images/screenshot-pengvin-snapmatic-comments.jpg) · [Gallery card](images/screenshot-pengvin-gallery-card.jpg) · [Full photo](images/screenshot-pengvin-gallery-full.jpg)
- **Vodka** · [Third person](images/screenshot-vodka-3p.png) · [Legacy standalone desktop](images/vodka-standalone.png) and [the matching phone stream](images/vodka-stream.jpg)

</details>

[Back to the project](../README.md)
