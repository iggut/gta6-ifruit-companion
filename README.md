<h1 align="center"><img src="docs/images/banner.png" alt="iFruit Companion" width="100%" /></h1>

<p align="center">
  <strong>Put the in-game iFruit in your hand.</strong><br/>
  Answer incoming calls, read live notifications, reply to timed mod requests, browse phone apps and aim the live camera viewfinder from your Android phone — or any browser.
</p>

<p align="center">
  <a href="https://github.com/iggut/gta6-ifruit-companion/releases/latest"><img src="https://img.shields.io/github/v/release/iggut/gta6-ifruit-companion?label=Release&color=ff5c8a&style=flat-square" alt="Latest release" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/PengVIn-Linux%20x86--64-2dd4bf?style=flat-square" alt="PengVIn on Linux x86-64" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/Vodka-Windows%20%2F%20Proton-ff9e64?style=flat-square" alt="Vodka on Windows or Proton" /></a>
  <a href="#get-started"><img src="https://img.shields.io/badge/Client-Android%2010%2B%20%26%20Web-a78bfa?style=flat-square" alt="Android 10+ and Web companion" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-38bdf8?style=flat-square" alt="License: GPL-3.0-or-later" /></a>
</p>

<p align="center">
  <a href="https://github.com/iggut/gta6-ifruit-companion/releases/latest"><b>Download latest release</b></a> ·
  <a href="#features">Features</a> ·
  <a href="#calls-notifications-and-timed-requests">Calls &amp; notifications</a> ·
  <a href="#apps-camera-and-typing">Apps &amp; camera</a> ·
  <a href="#phone-mods">Phone mods</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="docs/guide.md">Setup guide</a>
</p>

## Features

Follow the [five development goals](docs/companion-goals.md) and [in-game checks](docs/live-110.md) for this branch. The [native iPhone client](docs/ios.md) and [ARCore preview](android/arcore/README.md) are experimental source builds.

| Feature | What you get |
| --- | --- |
| **[Interactive GPS](docs/interactive-gps.md)** | Open GPS on standby, search nearby places or tap a point, then confirm the waypoint in game. Follow the next two turns when available. Android [sketches nearby roads automatically](docs/interactive-gps.md#automatic-nearby-roads-on-android) and offers offline spoken directions. You can also [download a map screenshot](docs/interactive-gps.md#download-the-game-map-on-android). |
| **[Saved PCs and paired devices](docs/device-management.md)** | Name separate games on Android and switch between them without scanning again. In desktop setup, identify and remove individual phones or browsers paired with a new code. |
| **[Phone-kit apps](docs/phone-kit.md)** | Use standard phone-kit buttons, tabs, toggles and sliders with an optional local Chromium renderer on Linux. Supports PengVIn and Vodka through Proton with VISE. |
| **Live iFruit display** | Native 512×1024 screen streamed up to 60 FPS over LAN or Tailscale with direct positional touch, low-latency WebSocket input, dynamic edge-colour fill on tall displays, and automatic landscape rotation for sideways apps. |
| **[Story calls](docs/story-calls.md)** | Answer in the Android app or the experimental iPhone client. Listen through the earpiece, switch to speakerphone or return audio to the PC. Requires matching 1.1.0 development builds. |
| **PhoneComms mod calls** | On Vodka, read the incoming PhoneComms banner and answer in game. On PengVIn, answer or decline incoming VISE PhoneComms calls. Cancel outgoing calls while dialing, follow the call timer and hang up connected calls in either direction on Android. Calls interrupting an open native iFruit pause video for call controls and automatically resume your open screen when the call ends. Native game ringtones also alert on standby. |
| **Live notifications** | Read incoming mod messages on standby (even while the game loads) and in the margin above or beside the live iFruit display — or expanded from the controls handle — without moving touch targets. Texts still arrive and chime during calls. |
| **Timed mod requests** | On PengVIn, reply to timed offers from supported mods (such as VICEHUSTLING's **TRAP**) right from standby with **Accept**, **Later**, or **Decline** and a live countdown. Calls take priority and return to any still-open request afterward. |
| **Phone sounds and haptics** | Original local Android effects for navigation clicks, message chimes, incoming/outgoing ringtones, pickup, and hang-up. Separate playback channels let text chimes finish when a call ends, respecting silent/vibrate modes with independent sound and vibration toggles. Game dialogue stays on the PC. |
| **Camera viewfinder and Gallery** | Opening Camera turns your phone into a live viewfinder with touch-drag or gyro aiming (adjustable sensitivity), pinch or `−`/`+` zoom, shutter, selfie, and light controls. Gallery lets you swipe through full-screen saved photos. |
| **Android keyboard typing** | Tap a focused text field (or **Type**) in supported registered PengVIn apps like **PengTube** to draft on your Android keyboard, **Clear search**, **Insert**, check the text on screen, and **Confirm** or **Back** without sending global desktop keys. |
| **Third-person desktop camera** | Keep the PC camera in crisp third person while using the companion so your character holds and looks at the phone in hand without forced first-person zoom or blur (built-in on Vodka; enabled via the [optional renderer helper](docs/guide.md#optional-renderer-helper) on PengVIn). |
| **Touch-ready phone mods** | Direct touch, list scrolling, page swipes, and slider drags across popular VISE and PengVIn phone mods, with route-scoped input safety and **View only** protection for unsupported overlays. |
| **QR setup and web client** | Install the signed Android app from your PC, then scan a separate encrypted pairing code. Choose **Use the web companion** to play in a browser without installing the app. |

## Mirror Android in the game

Open **Android** on the in-game phone and press Select again for a one-time pairing QR. Confirm the address in the Android app, tap **Share to game** and choose the app to display. Control stays on Android. Back closes the tile. Forward capture and remote input pause while the tile owns the display.

The Android tile uses [GPU scaling and hardware H.264](docs/gpu-video.md) for sustained motion on supported handsets. JPEG handles stills and fallback. New installations use [Auto](docs/adaptive-video.md) to try encrypted UDP, switch to TLS over TCP during sustained delivery problems and retry UDP after a cooldown. Earlier transport choices are preserved. In **Share to game** you can also choose **TCP only**, **Prefer encrypted UDP** or turn off **Use hardware H.264 for motion** for JPEG only. [Compare both codecs over Wi-Fi](docs/bidirectional-mirroring.md#direct-wi-fi-tests).

See [encrypted pairing and sharing](android/README.md#share-android-with-the-in-game-phone) and [streaming benchmarks](docs/bidirectional-mirroring.md) for PengVIn and stock Vodka with VISE.

Read the [Android stream report](android/README.md#measure-a-sharing-session) and its [physical device checks](docs/stream-report.md).

See the [1.1.0 in-game checks](docs/live-110.md) and the [release goals through 1.0.0](docs/roadmap.md).

## Android handset mode

On current PengVIn and Vodka VISE builds, the [driving dashboard](docs/driving.md) shows speed and guidance on standby in Android and the [web companion](docs/driving.md#browser-standby). Neither needs location or notification access.

[Set up Android lock-screen alerts and driving directions](android/README.md#android-handset-mode) to receive calls and texts while the app is in the background. Camera gyro smoothing is enabled by default. Android [Camera Pro](docs/camera-pro.md) records silent game videos and has [stabilization and framing controls](docs/camera-framing.md). The [iFruit privacy tile](docs/share-privacy.md) stops Android screen sharing. With PC copies enabled, **Last clip** lets you [compare both recordings](docs/camera-review.md) and play either one. For supported incoming calls the desktop plugin can read the caller picture and ringtone directly from your installed game.

## Calls, notifications and timed requests

Leave the paired Android app open after you put iFruit away. Standby keeps a lightweight authenticated WebSocket open with no video stream so calls, messages and timed requests arrive in real time without keeping the screen awake.

| Incoming call and text | Connected call | Timed request (TRAP) |
| :---: | :---: | :---: |
| [![Harbor Dispatch incoming call with Decline and Answer buttons and a Marina text underneath](docs/images/phone-call-incoming.png)](docs/images/phone-call-incoming.png) | [![Connected call with End call button and a Marina message below](docs/images/phone-call-connected.png)](docs/images/phone-call-connected.png) | [![TRAP timed offer from Carmen with 40s countdown and Decline, Later, Accept buttons](docs/images/phone-offer.png)](docs/images/phone-offer.png) |
| Answer or decline PhoneComms calls on standby; texts still chime and stack underneath. | Tap **End call** to hang up. Calls over an open iFruit resume your screen afterward. | Reply **Accept**, **Later** or **Decline** to timed VICEHUSTLING deals with a live countdown. |

| Standby text | Live notification banner | Expanded alert and controls |
| :---: | :---: | :---: |
| [![Marv Tolliver message from Real Garages VI on the standby screen](docs/images/phone-notification-standby.png)](docs/images/phone-notification-standby.png) | [![Marina message banner floating above the Kelly County Weather screen](docs/images/phone-notification.png)](docs/images/phone-notification.png) | [![Contractor notification expanded above the Android controls sheet](docs/images/phone-notification-expanded.png)](docs/images/phone-notification-expanded.png) |
| Marv's texts in **Real Garages VI** arrive on standby — even while the game is loading. | Alerts float in the top margin over live screens without shifting any touch targets. | Tap the bottom handle to read a full **Contractor** alert above the controls sheet. |

- **Calls on standby or mid-session:** On PengVIn, supported VISE PhoneComms mods offer **Answer**, **Decline** and **End call** without waking the in-game phone. For native game calls, the standby banner can replace **iFruit** with the caller’s name when the game identifies them. Dialogue stays on the PC. See [taking calls from standby](docs/guide.md#taking-calls-from-standby).
- **Alerts without clutter:** Works out of the box with **The Contractor** job updates, **Real Garages VI** (Marv's messages) and any mod using PhoneComms or standby previews. Tap a preview to dismiss the banner. On Android, tap the top iFruit pill on standby to see up to 12 recent message previews or open navigation when available. Clear All removes the list. Previews stay in memory only and clear on backgrounding. Calls and timed controls cannot be replayed. See [reading messages while playing](docs/guide.md#reading-messages-while-playing) and [timed requests](docs/guide.md#replying-to-timed-requests).
- **Local phone audio:** Built-in navigation clicks, text chimes and call tones respect silent/vibrate modes and have independent switches for sound and vibration in **Setup**. See [phone sounds](docs/guide.md#phone-sounds).
- **For mod authors:** On Vodka, send visible PhoneComms messages or standby previews and handle calls in game. On PengVIn, any [VISE script](pengvin/ifruit-companion/VISE.md#standby-previews) or [native PengVIn mod](pengvin/ifruit-companion/sdk/README.md#standby-previews) can send standby previews, timed requests, incoming call controls and phone sound cues.

## Apps, camera and typing

| Home screen | Live camera viewfinder | Android keyboard typing |
| :---: | :---: | :---: |
| [![iFruit home screen on Android](docs/images/phone-home.png)](docs/images/phone-home.png) | [![Live iFruit camera viewfinder with Photo, Selfie, Light, zoom and gyro controls](docs/images/phone-camera.png)](docs/images/phone-camera.png) | [![Native Android keyboard inserting text into PengTube search](docs/images/phone-typing.png)](docs/images/phone-typing.png) |
| Direct positional touch across native apps; swipe up for more rows. | Drag or tilt with gyro to aim, pinch to zoom, and switch between Photo, Selfie and Light. | Tap a focused editor in apps like **PengTube** to draft, **Insert** and **Confirm**. |

| WhatUp | ViceGarage | The Contractor |
| :---: | :---: | :---: |
| [![WhatUp conversations on Android](docs/images/phone-messages.png)](docs/images/phone-messages.png) | [![The Y Parking Lot highlighted in ViceGarage](docs/images/phone-vicegarage.png)](docs/images/phone-vicegarage.png) | [![At Sea files in The Contractor](docs/images/phone-contractor.png)](docs/images/phone-contractor.png) |
| Read chats, scroll threads and pick replies natively from your handset. | Tap lots, drag sliders and swipe between Garage, Boats and Pics. | Browse contract files, scroll lists and back out early while menus draw. |

Use **Android Back**, swipe right from the left edge, or tap with two fingers to go back. Tap the bottom handle for extra buttons (**Select**, **X**, **Y**, **LB/RB** or **Previous/Next**), stream FPS/quality presets, **Setup** and **Stow**.

[All controls](docs/guide.md#controls) · [More screenshots](docs/guide.md#screenshots) · [Keep the desktop in third person](docs/guide.md#optional-renderer-helper)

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

For preview builds, check the [runner matrix](docs/compatibility.md) before installing. The [VISE setup guide](vodka/asi/INSTALL.md) covers the optional checked installer, upgrades, rollback and removal.

Choose your PC build. Both packages embed the auto-managed relay and serve the signed Android app straight from your PC.

| Platform | Install |
| --- | --- |
| [PengVIn · Linux](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-pengvin-linux-x86_64.tar.gz) | Find **iFruit Companion** in the mod browser or [install the archive](docs/guide.md#pengvin). Allow network access. |
| [Vodka · Windows or Proton](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/ifruit-companion-vodka-vise.zip) | Install the VISE plugin with your mod manager. [Switching from another phone plugin?](vodka/asi/INSTALL.md) |

1. **Start the game.** Put both devices on the same trusted LAN or Tailscale network. If setup doesn't open automatically, visit [desktop setup](http://127.0.0.1:18767/) on your PC.
2. **Install or use the browser.** For Android 10 or later, scan **Install Android app** and tap **Download Android APK**. To use the browser instead, choose **Pair a browser** on the PC, scan and tap **Use the web companion**.
3. **Pair the Android app.** After installation, choose **Pair Android securely** on the PC. Scan the new QR. If the scanner only shows a link, paste it into the app and tap **Review pairing link**. Check the PC address and tap **Pair this phone**. Bring the game back into focus. Next time, just open the app.

> [!TIP]
> Keep both codes private. Each works once. The encrypted Android code lasts 60 seconds and enables screen sharing. The browser code lasts five minutes and uses HTTP by default. The install QR only opens the download page. On PengVIn, install the [optional renderer helper](docs/guide.md#optional-renderer-helper) for complete BuckMe, News and Snapmatic pages, PengVIn phone API apps and third-person pickup.

[Pairing help](docs/guide.md#pairing) · [Direct Android APK](https://github.com/iggut/gta6-ifruit-companion/releases/latest/download/iFruitCompanion.apk) · [Troubleshooting](docs/guide.md#troubleshooting)

## Documentation and credits

[Setup and controls guide](docs/guide.md) · [Developer guide](docs/development.md) · [VISE integration](pengvin/ifruit-companion/VISE.md) · [Registered phone apps](pengvin/ifruit-companion/sdk/REGISTERED.md) · [Native phone layers](pengvin/ifruit-companion/sdk/README.md) · [Release notes](https://github.com/iggut/gta6-ifruit-companion/releases) · [Credits and licenses](docs/development.md#credits-and-license)

Screenshots captured live on a REDMAGIC 9 running PengVIn.

The original companion code is licensed under [GPL-3.0-or-later](LICENSE). Positional phone touch on PengVIn adapts `jf-pc-native-controls` by `jfmmm` (GPL-3.0-or-later). The legacy Vodka capture bridge builds on [lethaltoast's FruitBowl](https://github.com/lethaltoast/FruitBowl), which has no published license for that bridge.
