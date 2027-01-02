<h1 align="center"><img src="docs/images/portwatch/ifruit-portwatch-v1.1.1.webp" alt="iFruit Companion with standby, live GPS and Camera Pro screens" width="100%" /></h1>

<p align="center">
  <strong>Put the in-game iFruit in your hand.</strong><br/>
  Plan a route while the phone stays in your pocket. Slide to unlock, answer a call or frame a shot with your handset.
</p>

<p align="center">
  <a href="https://github.com/iggut/gta6-ifruit-companion/releases/latest"><img src="https://img.shields.io/github/v/release/iggut/gta6-ifruit-companion?label=Release&color=ff5c8a&style=flat-square" alt="Latest release" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/PengVIn-Linux%20x86--64-2dd4bf?style=flat-square" alt="PengVIn on Linux x86-64" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/Vodka-Windows%20%2F%20Proton-ff9e64?style=flat-square" alt="Vodka on Windows or Proton" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/Client-Android%2010%2B%20%26%20Web-a78bfa?style=flat-square" alt="Android 10+ and Web companion" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-38bdf8?style=flat-square" alt="License: GPL-3.0-or-later" /></a>
</p>

[**Download latest release**](https://github.com/iggut/gta6-ifruit-companion/releases/latest) · [Get started](#get-started) · [GPS](#gps-and-driving) · [Camera Pro](#camera-pro-and-gallery) · [Calls](#calls-notifications-and-timed-requests) · [Apps](#apps-camera-and-typing) · [Screen sharing](#mirror-android-in-the-game) · [Phone mods](#phone-mods)

## Features

| Standby dock | Live iFruit | Control Centre |
| :---: | :---: | :---: |
| [![Twilight wallpaper with the unlock slider and GPS in the dock](docs/images/showcase/first-dock.webp)](docs/images/showcase/first-dock.webp) | [![In-game home screen with Reminders and touchable app icons](docs/images/showcase/finalhome.webp)](docs/images/showcase/finalhome.webp) | [![Quick toggles, brightness, theme colours and Game apps](docs/images/showcase/panel.webp)](docs/images/showcase/panel.webp) |

**On Android (v1.2.0, build 105)**, tap a dock shortcut without waking iFruit, or slide the lock to bring the game phone into your hand. Open **Control Centre** to change brightness, sounds, haptics, gyro smoothing, distance units and accent colour. Use a Gallery photo as your standby wallpaper.

**On the web**, pair a browser to use the live screen, touch controls, map and driving dashboard without installing an app. The [native iPhone app](docs/ios.md) and [ARCore preview](android/arcore/README.md) are experimental source builds.

## Android handset mode

With iFruit stowed, standby listens for alerts without streaming video. Open the phone with your controller to bring the live picture back, or use the unlock slider. A short drag springs back. On tall displays, the edges take their colour from the live screen.

Use **Setup** to choose [background alerts](docs/android-phone-alerts.md) and [driving directions](docs/driving.md). You can leave both off and still use the map while the app is open.

## GPS and driving

| Explore the region | Choose a destination | Place a pin |
| :---: | :---: | :---: |
| [![North-up PengVIn map with the mainland and islands visible](docs/images/showcase/full.webp)](docs/images/showcase/full.webp) | [![Garage location selected on the street map before confirmation](docs/images/showcase/lot.webp)](docs/images/showcase/lot.webp) | [![Active waypoint with a Clear pin button](docs/images/showcase/pin.webp)](docs/images/showcase/pin.webp) |

Tap **Navigation** or **GPS** to expand the map. Search for nearby places or missions, or tap a street and confirm the pin. Save Home, Garage, Work and three more favourites for quick return trips. The waypoint appears in the game. GPS uses your character’s position and needs no handset location permission.

With iFruit unlocked on a wide Android display, open GPS to put the map beside the phone. Drag the divider to resize the map or use its swap control to move it to the other side. Tap the driving cockpit heading to collapse it to essential information or expand it again.

On **PengVIn**, [cache the full region](docs/interactive-gps.md#full-map-on-pengvin) by zooming out on the in-game map and panning from north to south once. You can explore it without driving every road. Android can also [download a map screenshot](docs/interactive-gps.md#download-the-game-map-on-android).

| Driving dashboard | Follow the next turn | Review the route |
| :---: | :---: | :---: |
| [![Standby guidance with speed and a compact route map](docs/images/showcase/android-standby-route.webp)](docs/images/showcase/android-standby-route.webp) | [![Heading-up navigation with an upcoming turn](docs/images/showcase/android-gps-route.webp)](docs/images/showcase/android-gps-route.webp) | [![Route overview from player to destination](docs/images/showcase/android-gps-overview.webp)](docs/images/showcase/android-gps-overview.webp) |

The three screens above use a sample route. Close the map to keep directions on standby. Tap the speed to switch units or the mini-map to reopen guidance. Android can speak turns offline. When the game supplies no route, **Direct** points toward the destination.

[Driving dashboard](docs/driving.md) · [Roads, coordinates and voice guidance](docs/interactive-gps.md) · [Optional long-press teleport](docs/interactive-gps.md#opt-in-long-press-teleport)

## Camera Pro and Gallery

| Photo | Video | Gallery editor |
| :---: | :---: | :---: |
| [![Camera Pro with framing controls, zoom and white shutter](docs/images/showcase/finalcam.webp)](docs/images/showcase/finalcam.webp) | [![Video mode with red record button](docs/images/showcase/finalvideo.webp)](docs/images/showcase/finalvideo.webp) | [![Monochrome photo with rotate, crop and save controls](docs/images/showcase/finaledit.webp)](docs/images/showcase/finaledit.webp) |

**Frame a shot.** Drag or tilt to aim, adjust gyro sensitivity and stabilization, pinch to zoom, or toggle the grid, light and selfie camera. Use the shutter or a volume shortcut. The image comes from the game camera.

**Record a clip.** Switch to **Video**, start recording and take stills while filming. Android saves silent 512 × 512 H.264 clips in `Movies/iFruit`. Keep Camera open until saving finishes. A stalled stream can leave gaps. Open **Last clip** to replay or [compare a PC copy](docs/camera-review.md) if enabled.

**Edit a copy.** Browse game and local photos, mark favourites, rotate, crop or apply Mono. Save a copy, share it or set it as wallpaper. Reset the wallpaper to return to the included artwork.

[Camera Pro guide](docs/camera-pro.md) · [Framing and stabilization](docs/camera-framing.md)

## Calls, notifications and timed requests

| Incoming call | Mid-call message | Timed offer |
| :---: | :---: | :---: |
| [![Harbor calling with answer and decline controls](docs/images/showcase/android-ring.webp)](docs/images/showcase/android-ring.webp) | [![Connected call with a separate text preview](docs/images/showcase/android-connected.webp)](docs/images/showcase/android-connected.webp) | [![TRAP request with countdown and three replies](docs/images/showcase/android-request.webp)](docs/images/showcase/android-request.webp) |

- **Story calls.** With matching hosts and clients on the [supported game build](docs/story-calls.md), answer on Android or the experimental iPhone app. Listen through the earpiece or speaker, or send dialogue back to the PC. Other game sounds stay on the PC. No microphone is needed.
- **PhoneComms.** On PengVIn, answer or decline, cancel outgoing calls and hang up. Calls pause live video and return you to the open app when they end. On Vodka, read the banner and answer in game.
- **Timed requests.** On PengVIn, choose **Accept**, **Later** or **Decline** before the countdown ends. A call takes priority. An unexpired offer returns afterward.

| Standby preview | While loading | While typing |
| :---: | :---: | :---: |
| [![Marina message above the unlock slider](docs/images/showcase/android-text.webp)](docs/images/showcase/android-text.webp) | [![Multi-line notification while waiting for the game](docs/images/showcase/android-standby-long-text.webp)](docs/images/showcase/android-standby-long-text.webp) | [![A text preview above a search draft](docs/images/showcase/android-catalog-message.webp)](docs/images/showcase/android-catalog-message.webp) |

Tap a message to dismiss it. Tap the top pill to open Notification Centre and read up to 12 recent previews. The list clears when the app goes into the background. Enable [lock-screen alerts](android/README.md#android-handset-mode) to get calls and texts there too. Local ringtones, chimes and vibration respect the handset’s sound mode.

[Phone sounds](docs/guide.md#phone-sounds) · [Message controls](docs/guide.md#reading-messages-while-playing) · [Timed requests](docs/guide.md#replying-to-timed-requests) · [VISE integration](pengvin/ifruit-companion/VISE.md#standby-previews)

## Apps, camera and typing

The live 512 × 1024 display streams at up to 60 FPS over LAN or Tailscale. Tap an icon, scroll a conversation, swipe through pages or drag a slider. Sideways apps rotate automatically. For [Camera Pro](#camera-pro-and-gallery), open Camera inside iFruit.

| Game apps | Station guide | Wallet |
| :---: | :---: | :---: |
| [![Contractor totals and Real Garages VI parking listings](docs/images/showcase/apps.webp)](docs/images/showcase/apps.webp) | [![ViceDrive stations and genres below the garage list](docs/images/showcase/stations.webp)](docs/images/showcase/stations.webp) | [![Phone-kit Wallet with a withdrawal amount selected](docs/images/110/pg-fixed1.jpg)](docs/images/110/pg-fixed1.jpg) |

**Control Centre → Game apps** reads supported mod data. Check Contractor earnings, preview a Real Garages VI parking bay in GPS or browse ViceDrive stations. A listed price doesn’t imply ownership. The optional [phone-kit renderer](docs/phone-kit.md) adds interactive buttons, tabs, toggles and sliders on Linux, including Vodka under Proton.

**Type** opens the Android keyboard in supported editors such as PengTube. Draft, clear or insert text, check it on the game screen and confirm or back out. Input stays inside the supported app.

Use **Android Back**, swipe right from the left edge, or tap with two fingers to go back. Tap the bottom handle for extra buttons (**Select**, **X**, **Y**, **LB/RB** or **Previous/Next**), stream FPS/quality presets, **Setup** and **Stow**.

[All controls](docs/guide.md#controls) · [More screenshots](docs/guide.md#screenshots) · [Keep the desktop in third person](docs/guide.md#optional-renderer-helper)

## Mirror Android in the game

Open **Android** on the in-game phone and press Select again for a one-time pairing QR. Confirm the address in the Android app, tap **Share to game** and choose the app to display. Control stays on Android. Back closes the tile. Forward capture and remote input pause while the tile owns the display.

The Android tile uses [GPU scaling and hardware H.264](docs/gpu-video.md) for sustained motion on supported handsets. JPEG handles stills and fallback. New installations use [Auto](docs/adaptive-video.md) to try encrypted UDP, switch to TLS over TCP during sustained delivery problems and retry UDP after a cooldown. Earlier transport choices are preserved. In **Share to game** you can also choose **TCP only**, **Prefer encrypted UDP** or turn off **Use hardware H.264 for motion** for JPEG only. [Compare both codecs over Wi-Fi](docs/bidirectional-mirroring.md#direct-wi-fi-tests).

See [encrypted pairing and sharing](android/README.md#share-android-with-the-in-game-phone) and [streaming benchmarks](docs/bidirectional-mirroring.md) for PengVIn and stock Vodka with VISE.

Read the [Android stream report](android/README.md#measure-a-sharing-session) and its [physical device checks](docs/stream-report.md).

Stop sharing with the [iFruit privacy tile](docs/share-privacy.md). For the opposite direction, [keep the PC camera in third person](docs/guide.md#optional-renderer-helper) while you use iFruit. Vodka includes this option. PengVIn uses the optional renderer helper.

## Phone mods

On PengVIn, open **Apps** to use supported VISE menus, or tap icons on the upright PengVIn folder grid for registered phone apps.

| Mod | Companion support |
| --- | --- |
| **VISE Apps folder** | Tap icons or page dots; swipe left/right between pages. |
| **ViceGarage** *(+ Boats & Pics)* | Browse garages, move or swap cars in the Cars tab, tap lots and drag price sliders. Keeps ViceGarage’s confirmations. |
| **The Contractor** | Tap and scroll contracts, back out early on **Loading… · Back**, press **Back to cancel** an untouched binding in Controls, and receive live job texts. |
| **VICEHUSTLING (TRAP)** | Tap or swipe between tabs, scroll lists, and reply to timed **TRAP** requests straight from standby. |
| **Palmshift and VI-Stance** | Tap car cards, filters, search and presets; swipe catalog pages in Palmshift and hold presets in VI-Stance to save. |
| **Boat Hoes, Trailer Hoes, Help Me (911) and FruitBridge** | Direct row taps, list scrolling, outgoing 911 effects, Help Me operator prompts and launcher navigation. |
| **Real Garages VI (Sunshine)** | Swipe and Select by default plus Marv's standby text alerts; an [optional touch build](pengvin/ifruit-companion/sdk/README.md#sunshine) adds direct taps. |
| **PandaMart and Pandakea** | Shows shop pages with the [renderer helper](pengvin/ifruit-companion/README.md#pengvin-renderer-patch); an [optional shop build](pengvin/ifruit-companion/sdk/README.md#pandamart-and-pandakea) adds direct touch and an on-phone catalog index. |
| **ViceNet** | [Optional PengVIn build](pengvin/ifruit-companion/sdk/README.md#vicenet) for opening and scrolling conversations. 2.2.40 and 2.3.2 support text alerts. Both touch builds are experimental. Crash reports on 2.2.40 remain unresolved. Compose and send with game controls. |
| **Registered PengVIn apps** *(e.g. PengTube)* | Direct touch, rotation, app-specific buttons (`X`/`Y`, wheel) and native Android keyboard typing via the [registered app SDK](pengvin/ifruit-companion/sdk/REGISTERED.md). |

> [!NOTE]
> **View only** means the companion can display a page but cannot safely send it input — use your game controls while the screen underneath stays protected. Check [compatible mod versions](pengvin/ifruit-companion/README.md#third-party-phone-apps) for exact tested builds.

## Get started

Check the [runner matrix](docs/compatibility.md) before installing. The [VISE setup guide](vodka/asi/INSTALL.md) covers the optional checked installer, upgrades, rollback and removal.

Choose your PC build. Both packages embed the auto-managed relay and serve the signed Android app straight from your PC.

| Platform | Install |
| --- | --- |
| [PengVIn · Linux](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) | Find **iFruit Companion** in the mod browser or [install the archive](docs/guide.md#pengvin). Allow network access. |
| [Vodka · Windows or Proton](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) | Install the VISE plugin with your mod manager. [Switching from another phone plugin?](vodka/asi/INSTALL.md) |
| [Suspect Native · Proton](https://github.com/DKSus17/Suspect) | Experimental support in the VISE package starting with v1.1.1. See [Suspect setup and test coverage](vodka/asi/INSTALL.md#suspect-native). |

1. **Start the game.** Put both devices on the same trusted LAN or Tailscale network. If setup doesn't open automatically, visit [desktop setup](http://127.0.0.1:18767/) on your PC.
2. **Install or use the browser.** For Android 10 or later, scan **Install Android app** and tap **Download Android APK**. To use the browser instead, choose **Pair a browser** on the PC, scan and tap **Use the web companion**.
3. **Pair the Android app.** After installation, choose **Pair Android securely** on the PC. Scan the new QR. If the scanner only shows a link, paste it into the app and tap **Review pairing link**. Check the PC address and tap **Pair this phone**. Bring the game back into focus. Next time, just open the app.

> [!TIP]
> Keep both codes private. Each works once. The encrypted Android code lasts 60 seconds and enables screen sharing. The browser code lasts five minutes and uses HTTP by default. The install QR only opens the download page. On PengVIn, install the [optional renderer helper](docs/guide.md#optional-renderer-helper) for complete BuckMe, News and Snapmatic pages, PengVIn phone API apps and third-person pickup.

[Pairing help](docs/guide.md#pairing) · [Direct Android APK](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/iFruitCompanion.apk) · [Troubleshooting](docs/guide.md#troubleshooting)

[Save multiple PCs](docs/device-management.md) to switch games without rescanning. In desktop setup, name or revoke individual paired devices.

## Documentation and credits

[Setup and controls guide](docs/guide.md) · [Developer guide](docs/development.md) · [VISE integration](pengvin/ifruit-companion/VISE.md) · [Registered phone apps](pengvin/ifruit-companion/sdk/REGISTERED.md) · [Native phone layers](pengvin/ifruit-companion/sdk/README.md) · [Release notes](https://github.com/iggut/gta6-ifruit-companion/releases) · [Credits and licenses](docs/development.md#credits-and-license)

The dock, home screen, region and street maps, camera, Gallery and apps were captured on a REDMAGIC 9 during v1.1.0 development with PengVIn. See the [in-game checks for both runners](docs/live-110.md). The driving examples, calls, messages and timed offer use the signed Android build 103 in an emulator with sample data. Select any screenshot to see it full size.

The original companion code is licensed under [GPL-3.0-or-later](LICENSE). Positional phone touch on PengVIn adapts `jf-pc-native-controls` by `jfmmm` (GPL-3.0-or-later). The legacy Vodka capture bridge builds on [lethaltoast's FruitBowl](https://github.com/lethaltoast/FruitBowl), which has no published license for that bridge.
