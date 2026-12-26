# iFruit Companion 0.5.4 for stock Vodka

Use the in-game phone on Android or in a browser. The game stays in third person while you use the phone. Camera opens its own viewfinder.

## Setup

1. Close the game. Use the stock Windows x64 `vodka.exe` with SDL3 gamepad support, retail Series X 1.0.2.1 and VISE 0.9.8 or newer. The tested runner is Vodka 0.9.0-rc.2. Keep the normal runner and saves.
2. If upgrading, disable FruitBowl's companion, Phone2D and other phone camera plugins, including the old `ifruit-thirdperson.asi` and `ifruit_companion_helper.luau`. FruitBowl uses the same ASI filename. Back up manual installations outside the active plugin folder first. Stop old companion relays. Set `VODKA_IFRUIT=0` in the old launcher or select the stock runner in place of any old launch wrapper.
3. Install the VISE ZIP with the manager or copy only `plugins/ifruit-companion.asi` to VISE's plugins directory. Start Vodka. The ASI runs its own relay in the game process.
4. Open [desktop setup](http://127.0.0.1:18767/) on your PC if it does not open automatically. Select a trusted private address. Scan the QR to pair in your browser or download the included signed Android 0.5.4 app. Install the signed update over the previous app to retain your pairing. Confirm the address. Return focus to the game.
5. In Story Mode, wait until the game allows phone use. Tap to wake, drag to scroll, swipe from the edge to go back and use the bottom handle for controls. Use Camera for aiming, zoom, light, selfie and shutter. Wait for the photo to finish saving before you press Back.

Pairing codes expire after five minutes and work once. The desktop setup listener uses loopback port 18767, the game API uses loopback 8769 and the phone connects on TCP 8768. HTTP is unencrypted. Only use trusted networks. Do not forward those ports or share the QR or credentials. The optional settings `IFRUIT_ADDRESS`, `IFRUIT_NO_BROWSER=1`, `IFRUIT_AUTO_RELAY=0`, `LARP_PHONE_PORT` and `LARP_PHONE_FPS` are supported.

## Troubleshooting and removal

Check `vise.log` for “Positional touch ready”, “iFruit 0.5.4 ready” and “iFruit virtual gamepad ready”. If no gamepad is available, enable SDL3 in Vodka. If the game cannot open the phone, check focus, menu and cutscene state. Check for another app using those ports if pairing is unavailable. Restart the game after changing plugins. Hot reload is unsupported.

Exit the game before disabling or removing this plugin in the manager. For a manual install remove just the ASI. Saved pairing data remains under `%LOCALAPPDATA%\larp\ifruit_companion.json` and its `.paired` and `.address` files. Keep these for upgrades. Removing them resets pairing for every Vodka companion using that configuration.

[Project and source](https://github.com/iggut/gta6-ifruit-companion) · [Build instructions](https://github.com/iggut/gta6-ifruit-companion/tree/main/vodka/asi)
