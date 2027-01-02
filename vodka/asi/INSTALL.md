# iFruit Companion 1.2.0 for VISE

Use the in-game phone on Android or in a browser. The game stays in third person while you use the phone. Camera opens its own viewfinder.

## Setup

The same Windows x64 DLL (`plugins/ifruit-companion.asi` inside the release ZIP) runs in two automatic modes:

- **Full VISE mode** (`plugins/ifruit-companion.asi`): Used when VISE is installed. Enables PhoneComms banners/calls, Apps folder, Palmshift, TRAP, Wallpaper, phone-kit, the in-game Android reverse-mirroring tile, and the native Pause Menu entry.
- **Standalone hook mode** (`version.dll` beside `vodka.exe` or `victory-amd.exe`, or in `native\version.dll` for Suspect Native 3.3.1+ where the game runs from `<root>\native\suspect-native.exe` — `install.py` chooses this automatically): Used when VISE is absent. Runs core mirroring, touch, 3rd-person camera suppression, story call audio, H.264/IFV1 video, and `ifruit-cards/` directly via retail 1.0.2.1 hooks with no runner patches. On Wine/Proton, set `WINEDLLOVERRIDES="version=n,b"`. If `vise_core.dll` is present (beside the game EXE or in its parent folder) or loaded, standalone mode yields immediately without installing hooks so it never interferes with VISE.

1. Close the game. Use the stock Windows x64 `vodka.exe` with SDL3 gamepad support, retail Series X 1.0.2.1 and (for VISE mode) VISE 0.9.8, 1.2.1 or 1.2.2. The tested runner is Vodka 0.9.0-rc.2. Keep the normal runner and saves.
2. If upgrading, disable FruitBowl's companion, Phone2D and other phone camera plugins, including the old `ifruit-thirdperson.asi` and `ifruit_companion_helper.luau`. FruitBowl uses the same ASI filename. Back up manual installations outside the active plugin folder first. Stop old companion relays. Set `VODKA_IFRUIT=0` in the old launcher or select the stock runner in place of any old launch wrapper.
3. Choose one method. Use the guided checks below, install with your manager, or copy only `plugins/ifruit-companion.asi` to VISE's plugins directory. Start the game. The ASI runs its own relay in the game process.
4. Open [desktop setup](http://127.0.0.1:18767/) on your PC if it does not open automatically. Select a trusted private address. Choose **Pair a browser** and scan to use the web companion. For Android, scan **Install Android app** to download the included signed Android 1.2.0 app. Install the signed update over the previous app to retain your pairing. To pair the installed app, click **Pair Android securely** on the PC, scan the new QR within 60 seconds, confirm the address in the app and tap **Pair this phone**. Return focus to the game.
5. In Story Mode, wait until the game allows phone use. Tap to wake, drag to scroll, swipe from the edge to go back and use the bottom handle for controls. Use Camera for aiming, zoom, light, selfie and shutter. Wait for the photo to finish saving before you press Back.

Each pairing code works once. Web pairing codes expire after five minutes. The desktop setup listener uses loopback port 18767, the game API uses loopback 8769 and web setup uses TCP 8768 with unencrypted HTTP by default. Secure Android pairing uses TCP 9768 by default with optional UDP on the same port for video. Only use trusted networks. Do not forward those ports or share the QR or credentials. The optional settings `IFRUIT_ADDRESS`, `IFRUIT_ANDROID_PORT`, `IFRUIT_NO_BROWSER=1`, `IFRUIT_AUTO_RELAY=0`, `LARP_PHONE_PORT` and `LARP_PHONE_FPS` are supported.

**Camera sensitivity after upgrading.** Slow turns now move the viewfinder more readily. If you increased sensitivity to make small turns register, try the default in the camera gear menu. Tap **Gyro** to pause motion input for a fixed shot. The desktop change also applies when you turn off **Stabilize gyro camera** on Android.

## Runner compatibility

**Stock Vodka** is the recommended VISE host. The following additional runners were tested in separate Proton profiles with copies of the game saves. Do not change a working runner's graphics libraries or overwrite a launcher's mod profile.

- **Bogdy VIctory AMD** (`victory-amd.exe`, fac3da1a) is experimental. With VISE 0.9.8, the live phone, camera on foot, saved photos, reconnect and Android setup screen worked. The embedded relay started automatically. Both handset previews paired, streamed a single Android app over Wi-Fi, recorded the game camera and displayed live guidance. These checks used a warm shader cache and a custom Android port. Wait for gameplay to settle before opening the tile. Recording pauses and a missed tap just after loading remain under investigation. Use a separate profile with the correct VISE version. Leave older VISE 0.7.1 profiles intact.
- **VIvidia** (`victory.exe`) is unsupported. The tested build hit a GPU queue timeout and device removal on an RX 7900 XTX before free roam. The checked installer refuses this filename. Do not rename the runner to get past this check.

### Suspect Native

Suspect Native 3.3.1 on Proton has experimental support starting with iFruit Companion 1.1.1. Use the Windows x64 VISE 1.2.6 bundle and retail Series X 1.0.2.1 with this package.

1. In Suspect Launcher, select Native and find its engine folder. The default is `~/.local/share/Suspect/native` on Linux and `%LOCALAPPDATA%\Suspect\native` on Windows.
2. With the game closed, install the VISE 1.2.6 XInput bundle there. On Proton, configure `xinput1_4` as native first for `suspect-native.exe` in Suspect's Wine prefix. Put Windows x64 `SDL3.dll` beside the VISE bundle so Suspect can detect the virtual controller.
3. Run the checked installer against that folder. Start through Suspect Launcher. Look for `iFruit host: suspect-native.exe` and `iFruit virtual gamepad ready (SDL3 virtual)` in `vise.log`.
4. Open [desktop setup](http://127.0.0.1:18767/) to pair. Return focus to the game and wait for free roam before waking the phone.

See the [Suspect test coverage](../../docs/compatibility.md#suspect-native) for the exact build and scope.

## Checked install, upgrade and removal

Use Python 3.9 or later. Close the game and extract this ZIP **outside** the runner directory. Open a terminal in the extracted folder. On Windows use `py -3` in place of `python3`.

**Guided setup** works with the keyboard. Run `python3 install.py` on Linux or `py -3 install.py` on Windows. Paste the folder containing the runner EXE, `vise-bundle.json`, `vise_core.dll`, `SDL3.dll`, `xinput1_4.dll` and `plugins`. Quoted paths are accepted. Check the detected runner and folder, type one of the actions shown, then type `yes` to confirm. Press Enter at any prompt to exit without changes. Keep the game closed throughout setup.

**Folder names on Linux and Proton.** The installer recognizes Windows files regardless of capitalization. A single `Plugins` folder works. If it reports an ambiguous name, look for two entries such as `Plugins` and `plugins`. Close the game, back up both outside the runner and check which one the launcher uses before moving the extra entry out of the way. Keep the managed plugin with its matching receipt and backups. Run **status** again before applying changes.

If redirected Windows output shows sequences like `\u0418`, the terminal encoding could not display that character. The path on disk stays unchanged. For readable UTF-8 logs run `py -3 -X utf8 install.py status "C:\Games\Your runner"` and open the output as UTF-8.

**Command line** users can run these commands directly. Replace the quoted path with the same folder. Install, upgrade-manual, rollback and remove take effect without another prompt.

```sh
python3 install.py status "/path/to/runner"
python3 install.py install "/path/to/runner"
```

**Status** checks the x64 files, VISE manifest and retail profiles, package checksum, plugin ownership, the available rollback backup and common phone mod conflicts. It makes no changes. Check that the runner and version match the profile you will launch. The manifest cannot confirm what the game actually loads. After launch check `vise.log` for the host name and startup messages listed below. Under Proton the launcher must load the native XInput proxy.

### Which upgrade should I use?

**Plugin matches this package. No installer receipt.** Your plugin already matches the one in this ZIP. Guided setup and **status** check the installation and the latest VISE log without changing any files. Keep using the original mod manager or manual method for updates and removal. Matching files alone cannot tell you which tool installed the plugin.

- **Mod manager** — Update through the same manager. If a VIper store is present, the manual upgrade option is disabled. Leave the store in place.
- **Previous checked install** — Run the new package's **install** command. It keeps the last managed plugin for rollback.
- **I copied 0.8.0, 0.9.0 or the 1.0.0-rc.1 prerelease myself** — Keep your original ZIP. Run **status** with the new package. If it identifies the unmanaged plugin as an exact match for your original release, use guided setup, type `upgrade-manual`, check the folder and confirm with `yes`. The command-line equivalent is `python3 install.py upgrade-manual "/path/to/runner"`. Use this only for an installation you manage by hand. A checksum cannot tell who installed a file.
- **Another unmanaged file** — Stop and check its origin. FruitBowl uses the same filename. For a manual installation, back it up and move the original outside the active plugins folder before a fresh install. Do not move files owned by a manager.

**Upgrading from RC1** — Run the helper from the newer ZIP. The RC1 startup log also says `1.0.0`. The helper checks the whole plugin and identifies the original RC1 file as `1.0.0-rc.1 (prerelease)`. After upgrading, **status** identifies RC1 as the rollback copy. Restoring it brings back the prerelease plugin and its bundled Android download. The app installed on your phone stays in place.

The manual upgrade checks the entire plugin against the published builds listed above. It saves and verifies the original before replacing it. **Rollback** restores your original file byte for byte. The installer continues to manage that copy, so use **install** for later upgrades. If interrupted, check **status**. A recorded upgrade appears as an interrupted **install**. Repeating `upgrade-manual` with the same package can also finish a pending upgrade. If setup now reports a VIper store, keep the receipt and backups and check the installation through your manager. Leave the store file in place.

### Tap icons in VISE Apps

By default, **Apps** works like a controller. Swipe toward an icon, then tap to open the highlighted app. For direct taps on stock Vodka, install VISE Apps 0.2.0 and use the checked Companion installer. Close the game before changing the integration. Use `py -3` in place of `python3` on Windows.

1. Run `python3 install.py enable-apps "/path/to/runner"` from the same extracted ZIP. The installer backs up the original `scripts/lib/vise_phone_folder_app.luau` and checks the exact version. It leaves custom versions alone.
2. Run `python3 install.py status "/path/to/runner"` and check for **Apps touch enabled**. Start the game, connect the phone and open **Apps**.
3. Tap an unlocked icon or its label to open that app. You can still swipe to move the highlight or use Back to leave. Blank space does nothing. Each app has its own controls. Enable Palmshift or TRAP separately below if you want direct taps inside it too.
4. Before updating VISE Apps, close the game and run `python3 install.py disable-apps "/path/to/runner"`. Removing or rolling back Companion also restores the original library. If the library changed, back up your edits before restoring it.

### Tap cars in Palmshift RT

By default on stock Vodka, swipe to move and tap to select the highlighted item. For direct taps inside Palmshift RT 2.0.0, use the checked Companion installer. You can enable this independently of Apps touch. Close the game and run these commands from the same extracted ZIP. Use `py -3` instead of `python3` on Windows.

1. Run `python3 install.py enable-palmshift "/path/to/runner"`. This backs up the recognized `scripts/palmshift_rt.luau` before adding touch. The installer leaves customized scripts alone.
2. Run `python3 install.py status "/path/to/runner"` and look for **Palmshift touch enabled**.
3. Start the game. Tap a car to open its details. Tap **Filters → Search**, tap letters on the game keyboard, then **OK → Results**. Back deletes one character at a time in Search. Use **Garage** to view your vehicles. In Search, use the gamepad X button or tap a letter. The adapter skips the desktop `[` shortcut because polling it can leave VICEHUSTLING blocking game controls.
4. Read the price and destination before tapping a confirmation. **A tap on Confirm acts immediately.** If the account or selection changes, wait for the screen to refresh before trying again.
5. Before updating Palmshift, close the game and run `python3 install.py disable-palmshift "/path/to/runner"`. Removal and rollback also restore the original script. If the file changed, preserve your edits before restoring it.

### TRAP in VICEHUSTLING

TRAP opens in view-only mode by default on stock Vodka. Use **I** and **K** to move, **J** and **L** to switch pages and **O** to close on the desktop. To add direct touch, install VICEHUSTLING 1.7.1 and the matching Companion plugin with the checked installer. Close the game and use the same extracted ZIP. Substitute `py -3` for `python3` on Windows.

1. Run `python3 install.py enable-trap "/path/to/runner"`. This backs up the original `scripts/drug_menu.luau` and adds controls to its phone menu. Customized scripts and other versions are left alone.
2. Run `python3 install.py status "/path/to/runner"` and look for **TRAP touch enabled**. Start the game, connect Companion and open **Apps → TRAP**.
3. Tap a tab to switch pages. Swipe up or down to move the highlight. **A row tap performs that action immediately.** Use Back to return home. Release desktop buttons before using the touchscreen.
4. Before updating VICEHUSTLING, close the game and run `python3 install.py disable-trap "/path/to/runner"`. Removing or rolling back Companion also restores the original script. If the file changed, preserve your edits before restoring it.

### Phone Wallpaper

With Phone Wallpaper 1.0.0 installed on stock Vodka, Companion points **Select from Camera Roll** at the active game data folder for this process. It looks for the title’s storage under `LARP_DATA_DIR`, portable `data` or `%LOCALAPPDATA%\larp\data`, in that order. It leaves an existing `PHONE_ROLL_DIR` alone. To set that variable yourself, choose the absolute folder **containing** `7952987A`. Use a path shorter than 260 characters. The mod looks for GA8 photos, so a GA411 photo can appear in Companion only.

**Optional direct touch** requires the checked installer and the original Phone Wallpaper 1.0.0 script. Close the game. From the extracted ZIP run `python3 install.py enable-wallpaper "/path/to/runner"`. On Windows use `py -3` in place of `python3`. Keep `wallpaper_controls.txt` beside the installer.

This option backs up and adapts `scripts/phone_background.luau`. The standard install leaves it unchanged. In **Settings → Wallpaper**, tap **Select from Camera Roll** and tap a thumbnail. In the editor, drag the picture to position it. Tap **+** or **−** for small zoom adjustments, or move the slider from 1× to 8×. Tap the picture to hide the controls and check the whole crop. Tap again to bring them back. Choose **Save** or **Back**. A two-finger tap still goes back. The PC keyboard and controller still work. Without the adapter, swipe to highlight an item and tap to confirm it.

If **status** reports older wallpaper controls after a Companion upgrade, run **enable-wallpaper** again. The installer checks the previously adapted file and keeps its original backup.

Before updating Phone Wallpaper, close the game and run `python3 install.py disable-wallpaper "/path/to/runner"`. Removal and rollback also restore the original script. If the script changed externally, keep the backup and review the changes before retrying.

### Optional Android call controls

A standard install leaves PhoneComms unchanged. To control calls made by mods that use the shared library, close the game. Use the same extracted ZIP you used for the checked install. On Windows replace `python3` with `py -3`.

1. Run `python3 install.py enable-calls "/path/to/runner"`. This updates **scripts/lib/phone_comms.luau** for every script that imports it. It requires the matching managed plugin and the original VISE 0.9.8, 1.2.1 or 1.2.2 library. Before upgrading VISE, run **disable-calls** with your existing package, then re-enable controls after the upgrade. Custom versions and separate copies stay untouched. If **status** reports older controls after a plugin upgrade, run **enable-calls** again to update the adapter. It keeps the original backup.
2. Restart the game and pair Android. Put iFruit away and leave Companion open with the game focused. Tap **Answer** or **Decline** while ringing, **Cancel** while dialing, or **End call** once connected. A call can connect before you see Cancel. If the controls disappear, use the game. A late press cannot act on a new call phase. Check that the timer stops. We saw one missed End call tap on REDMAGIC after switching from live video.
3. To undo this change, close the game and run `python3 install.py disable-calls "/path/to/runner"` before updating VISE. The installer restores the exact original from `.ifruit-companion/phone-comms-original.bin` and retires that backup after verification. Removal and rollback also restore the original. If either file changed, keep both copies and resolve the difference before retrying.

This option covers standard PhoneComms calls. Story calls and mods with their own calling system still use the game. A manual or mod-manager plugin install stays read-only. Keep the extracted `phone_controls.txt` beside the installer.

### Undo or recover a change

**If you enabled several touch controls**, removal and rollback check all managed scripts and their backups before restoring any of them. If setup reports a changed script, keep a copy of your edits and the entire `.ifruit-companion` folder. Restore the matching script from your own backup or the original mod version, then retry with the same Companion ZIP. Reapply custom edits only after setup finishes.

- **Undo the last upgrade or removal** with `python3 install.py rollback "/path/to/runner"`. The installer verifies the previous managed plugin before restoring it. Rollback uses that undo step once and leaves backups on disk. To switch back to the newer build, install it again from its ZIP. For the very first install, use **remove**.
- **Remove** with `python3 install.py remove "/path/to/runner"`. The installer keeps its receipt and checksum-named backups under `.ifruit-companion` next to the EXE. Keep this directory for recovery. Pairing and game data stay in place.
- **Recover** from an interrupted install by running **status** and repeating the interrupted action with the same extracted package. If the plugin file already changed, setup finishes the receipt without swapping the plugin again. Older interrupted receipts do not name the action. If the destination matches the backup, setup treats it as a restore to avoid reversing it. If a plugin or backup was changed externally, preserve both files and reconcile the installation manually. Never combine a manager update with an installer update.

## Share Android with the in-game phone

1. Install the Android app included with your desktop build. Open **Android** on the in-game phone. The tile needs PengVIn's phone app API (ABI 1.7 or later) or stock Vodka with the VISE GameUI plugin. The legacy Vodka source kit and browser client can still view the game phone.
2. Press **Select** again on the controller or keyboard. Scan the QR with a scanner that can open `ifruit://` links. Check the PC address and tap **Pair this phone**. The QR works once for 60 seconds. Alternatively use **Pair Android securely** on the PC setup page. Existing web pairings use a separate code.
3. Keep **Android** open in-game. Tap **Share to game** in the app. Allow notifications for the Stop action. Choose one app in Android's sharing prompt when available. Earlier Android versions may offer only the entire display, including notifications. The in-game display is visible to anyone watching or recording the game.
4. Control the app on Android. Press **Back** in the game or tap **Stop** in Android's notification to end sharing. On stock Vodka, **Backspace** and **Escape** close the Android tile. Release the key before pressing Back again to put away the game phone. Locking the phone, hiding a shared app, or losing the connection also ends it. A dropped connection can leave the last frame on the tile for up to three seconds. Each session requires fresh Android consent and ends after 30 minutes.

The game-managed relay uses **9768** for encrypted Android by default. TCP carries pairing and streaming. UDP is optional for video. Allow access only on a trusted network. In [desktop setup](http://127.0.0.1:18767/), open **Android connection help** to change the secure port or **Browser and download connection help** to move the web page and APK download. Use different free ports from 1024 through 65535. Changing the web port disconnects web clients and leaves secure Android on its own port. Firewall rules stay unchanged.

A manual relay defaults to its launch port plus 1000 for Android. Set `IFRUIT_ANDROID_PORT` before launch to override the secure port. Check the Android address in desktop setup and pair again after changing it. The QR binds the connection to the relay certificate. If the certificate or address changes, request a fresh QR. The legacy web installation page and HTTP relay remain available for compatibility. They cannot start screen sharing.

## Saved photos

Open **Gallery** from standby on the paired phone. On Vodka, the plugin looks under `7952987A/storage` in the game data directory. It follows `LARP_DATA_DIR` first, then an existing portable `data` directory beside the executable, then `%LOCALAPPDATA%/larp/data`. A selected profile with no photos stays empty. Legacy save folders are used only when no data directory is present. Set `IFRUIT_SAVES_DIR` to override discovery with a specific photo folder. Restart the game after changing paths.

### Gallery Exporter 1 on Proton

Use this only if you installed [Gallery Exporter 1](https://github.com/kzolka/GalleryExporter/releases/tag/v1) separately and want its automatic PC exports. The Companion viewer works independently. The exporter searches Roaming AppData. Default Vodka stores photos under Local AppData, so the exporter can load successfully and still miss them.

Close Vodka. In the extracted Companion ZIP, replace the example path with the **pfx** folder containing `user.reg` and `drive_c`. This option is for a standard Proton profile with the default Vodka data location. Skip it with a portable or custom data directory, another runner or native Windows.

```sh
python3 gallery_exporter.py status "/path/to/vodka/compatdata/pfx"
python3 gallery_exporter.py enable "/path/to/vodka/compatdata/pfx"
```

This creates a relative link named `storage` under `AppData/Roaming/iFruitCompanionGallery/data/7952987A/`. Programs following it can read or change the originals in the linked folder. The helper leaves your records and saves in place. No mod or installer enables this link automatically.

Start the game. Look in the prefix’s `drive_c/users/steamuser/Pictures/GTA 6 Gallery` folder for JPEGs from GA811 and GA812 records. Version 1 skips GA411 records and existing JPEG filenames. Other profiles that share this prefix can write to the same output folder.

To undo the link, close the game and run `python3 gallery_exporter.py disable "/path/to/vodka/compatdata/pfx"`. This is independent of removing the Companion plugin. Previously exported JPEGs stay in Pictures. If the helper reports a conflict, leave the existing folder intact.

## Optional presentation limit on Proton

Leave the default in place for normal play. To try a shorter queue, close Vodka and set `LARP_PRESENT_MAX_INFLIGHT=1` and `VKD3D_SWAPCHAIN_LATENCY_FRAMES=2` for a single launch. In a Steam shortcut that starts the game directly, use `LARP_PRESENT_MAX_INFLIGHT=1 VKD3D_SWAPCHAIN_LATENCY_FRAMES=2 %command%`. If using the project's Linux reference wrapper, run `Play-Vodka.sh --stock --one-present` instead. The wrapper is separate from the plugin.

These settings affect the whole game and may reduce performance. The runner must support the presentation limit. The Proton setting requires compatible vkd3d-proton support. The plugin leaves both settings alone. Remove the options and restart to restore your previous behavior.

## Troubleshooting and removal

**Blank window or missing controls.** From the extracted ZIP, run the read-only check below. It also works with a manual install and while the game starts. Use the folder with the runner EXE and `vise.log`.

- Windows users can run `py -3 install.py diagnose "C:\Games\Your runner"`.
- On Linux or Proton run `python3 install.py diagnose "/path/to/runner"`.

**If desktop setup does not open**, use the extracted ZIP for your version. Leave the game running and add `--check-setup` to either command above. For example, on Linux or Proton run `python3 install.py diagnose "/path/to/runner" --check-setup`.

This optional check requests the Android app from the desktop setup port on this PC. It waits up to three seconds, compares the download in memory with this package and discards it. It does not change your pairing, follow redirects or contact a phone. The normal log check stays offline.

- **Matching APK** means the local setup service answered. Open [desktop setup](http://127.0.0.1:18767/) on the PC. A match cannot identify the running game or tell you whether the phone can reach it.
- **Different APK or unexpected response** means you should check which runner or application is using port 18767 before installing anything.
- **No listener, timeout or incomplete response** means setup could not be verified. If loading is progressing, wait and try again. If both the game and setup stay unresponsive, keep a private copy of `vise.log`, close the game and retry once with the same settings. Keep your saves, pairing and cache.

**Check the folder before trusting a ready message.** If the plugin is missing from the local plugins folder or the log predates the plugin, the report warns you before showing the recorded results. Check the folder your launcher uses. A copied log alone can only show what happened in a past session. If the helper cannot check the plugin, look for duplicate filenames, links or folder access problems. Close the game before using **status** to check the actual plugin against this package.

Check the UTC log time against your launch. For this build, look for `iFruit 1.2.0 ready` alongside the load confirmation. The report uses the latest startup header in the last 4 MiB and prints only known results. It cannot confirm a live connection. Missing, incomplete or changing logs can leave the result uncertain. Check again after loading. Guided setup and **status** include this check after the installation checks pass. Keep the game closed for those commands.

- If the log ends at **pause menu row setup**, **phone home and grid setup**, **phone flow setup**, **phone UI readiness** or **map sprite setup**, VISE has reached a step that also occurs on successful launches. Let loading continue if you see progress. If startup stays blank and the log stops changing, keep a private copy of the log. Once the game closes, retry once with the same settings. Keep your saves, pairing and cache. The last message alone cannot identify the cause.
- If the scan finished without confirming iFruit, check which plugins folder your launcher uses and whether the manager enabled the plugin.
- **Gamepad readiness unconfirmed** can be normal during loading. The plugin can load minutes before the game accepts phone input. If shader progress looks stuck, compare the number of pipelines ready. The percentage can stay the same while the count rises. Let the game finish loading, enter Story Mode and run the check again. Keep your cache, saves and pairing.
- If gamepad injection is unavailable, enable SDL3 in Vodka and restart. If positional touch is unavailable, try the navigation buttons.
- **Android tile registered** means the game accepted the tile. Open the in-game phone to check it. Pairing and screen sharing are separate steps. If the report specifically asks you to update VISE GameUI, close the game and check the VISE version for your runner.

If the game cannot open the phone, check focus, menu and cutscene state. Check for another app using those ports if pairing is unavailable. Restart the game after changing plugins. Hot reload is unsupported.

Exit the game before disabling or removing this plugin in the manager. For a manual install remove just the ASI. Saved pairing data remains under `%LOCALAPPDATA%\larp\ifruit_companion.json` and its `.paired` and `.address` files. Keep these for upgrades. Removing them resets pairing for every Vodka companion using that configuration.

[Project and source](https://github.com/iggut/gta6-ifruit-companion) · [Build instructions](https://github.com/iggut/gta6-ifruit-companion/tree/main/vodka/asi)

## Optional Android handset mode

Open **Setup**, enable **Lock screen calls, texts and driving directions**, save the pairing and allow notifications. Use the current header-authenticated pairing. Legacy query mode keeps its existing foreground controls. The connected-device notification keeps a status connection open while you switch apps or lock the screen. It never opens the in-game phone or requests a video stream. Tap **Stop** to turn off background alerts. Removing the task also stops the service until you reopen the app.

**Incoming calls can light the display and show the in-game caller and picture over the lock screen.** The phone stays locked. If Setup shows **Allow full-screen game calls**, tap it and enable full-screen alerts for iFruit in Android. Leave that access off to use notification cards only. Do Not Disturb, channel importance and device settings can suppress interruptions. When you are already using your phone, Android can show a heads-up card instead.

The call screen closes when the call ends, times out or disconnects. **Silence** stops a game ringtone on this device. For a supported incoming PhoneComms call, use **Answer** or **Decline**. These controls only affect the game. Message cards are private Android notifications and follow the device’s lock-screen privacy settings.

- **Game calls** use the call screen, the caller's texture ID and the player's observed ringtone. Use the game to answer a story call. Missing media falls back to a text card and the companion's built-in effect.
- **PhoneComms on Vodka** shows visible messages and incoming caller names in the paired app when VISE provides all four event subscriptions. Silent texts stay silent. The caller banner clears on the matching end event or after ten seconds. If a call is already ringing before iFruit first opens, leave the app connected. The first automatic wake waits for that same end event or timeout. Use the game to answer or decline unless you enabled [Android call controls](#optional-android-call-controls). Timed replies remain unavailable.
- **PhoneComms on PengVIn** offers Answer, Decline, Hang up or Cancel while the host confirms a supported call. Scripts can supply a hexadecimal game texture ID in the contact avatar field. A standard incoming script call uses game ringtone 1. Arbitrary script audio paths stay on the PC.
- **Messages** appear while the app is in the background. The native reader skips existing unread history and only forwards supported text labels. The in-app previews and timed responses remain available.
- **Driving** shows a prompt to set a waypoint, then an arrow and straight-line distance relative to the player heading. Set the waypoint on the game map. The card clears on exit or loss of status.
- **Camera** uses adaptive gyro smoothing by default. Tap the camera gear to adjust sensitivity. In Setup, enable volume buttons for photos or use Volume Down to start and stop a silent video. Review clips on Android. Clear **Stabilize gyro camera** in Setup for the original response. Touch panning remains available.

The plugin reads the player's installed game assets on demand. It supports the retail 1.0.2.1 layouts. If automatic discovery fails, set the launcher environment variable `IFRUIT_GAME_DIR` to the directory containing `audio.rpf` and `data/ttdb/ui/ttdb_ui.ttpf` before starting the game. Only the authenticated current call can request its image or tone. Game art and audio stay out of the packages.
