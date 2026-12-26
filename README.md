<h1 align="center"><img src="docs/images/banner.png" alt="iFruit Companion" width="100%" /></h1>

<p align="center">
  <strong>Put the in-game iFruit in your hand.</strong><br/>
  Read messages, browse phone apps and use your Android phone as a live camera viewfinder.
</p>

<p align="center">
  <a href="https://github.com/iggut/gta6-ifruit-companion/releases/latest"><b>Download the latest release</b></a> ·
  <a href="docs/guide.md">Setup guide</a> ·
  <a href="#phone-mods">Phone mods</a> ·
  <a href="docs/guide.md#troubleshooting">Troubleshooting</a>
</p>

## Get started

Choose your PC build. Both packages include the signed Android app and start the relay with the game.

| Platform | Install |
| --- | --- |
| [PengVIn · Linux](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) | Find **iFruit Companion** in the mod browser or [install the archive](docs/guide.md#pengvin). Allow network access. |
| [Vodka · Windows or Proton](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) | Install the VISE plugin with your mod manager. [Switching from another phone plugin?](vodka/asi/INSTALL.md) |

1. **Start the game.** Put both devices on the same trusted network. If setup doesn't open, visit [desktop setup](http://127.0.0.1:18767/) on your PC.
2. **Scan the QR code.** Install the app on Android 10 or later, then return to the same browser tab. You can also choose **Use the web companion**.
3. **Tap Open & pair.** Check the PC address, tap **Pair this phone** and bring the game back into focus. Next time, just open the app.

Keep the QR private. Each code works once for five minutes. [Pairing help](docs/guide.md#pairing) · [Android APK](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/iFruitCompanion.apk)

## On your phone

| Home | ViceGarage | The Contractor |
| :---: | :---: | :---: |
| [![iFruit home screen on Android](docs/images/phone-home.png)](docs/images/phone-home.png) | [![The Y Parking Lot highlighted in ViceGarage](docs/images/phone-vicegarage.png)](docs/images/phone-vicegarage.png) | [![At Sea files in The Contractor](docs/images/phone-contractor.png)](docs/images/phone-contractor.png) |
| Swipe up for more apps. | Tap a lot for details. | Review a contract. |

Use **Android Back** or tap with two fingers to go back. Tap the bottom handle for extra buttons and **Stow**. In Camera, drag to aim and pinch to zoom.

[All controls](docs/guide.md#controls) · [More screenshots](docs/guide.md#screenshots) · [Keep the desktop in third person](docs/guide.md#optional-renderer-helper)

## Phone mods

On PengVIn, open **Apps** to use supported VISE menus. ViceGarage and The Contractor keep their own confirmations. When you see **Loading… · Back**, you can leave the page while it finishes drawing.

- **PandaMart and Pandakea** show their shop pages with the [renderer helper](pengvin/ifruit-companion/README.md#pengvin-renderer-patch). Direct touch needs the [separate shop build](pengvin/ifruit-companion/sdk/README.md#pandamart-and-pandakea).
- **Palmshift, VI-Stance and TRAP** support direct taps on [compatible versions](pengvin/ifruit-companion/README.md#third-party-phone-apps). **Sunshine** uses swipe and Select by default. A [separate build](pengvin/ifruit-companion/sdk/README.md#sunshine) adds direct taps.
- **ViceNet** has an [optional PengVIn build](pengvin/ifruit-companion/sdk/README.md#vicenet) for opening conversations and scrolling messages. Compose and send with the game's usual controls.
- **View only** means the companion can display a page but can't safely send it input. Use the game controls for that page. The screen underneath stays protected.

These screenshots show the development build on a REDMAGIC 9. Check the [release notes](https://github.com/iggut/gta6-ifruit-companion/releases) for features in the published packages.

---

[Developer guide](docs/development.md) · [Add a phone app](pengvin/ifruit-companion/sdk/REGISTERED.md) · [VISE integration](pengvin/ifruit-companion/VISE.md) · [Credits and licenses](docs/development.md#credits-and-license)

The original companion code is [GPL-3.0-or-later](LICENSE). The legacy Vodka capture bridge builds on [lethaltoast’s FruitBowl](https://github.com/lethaltoast/FruitBowl), which has no published license for that bridge.
