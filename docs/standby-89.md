# Android build 89

## Standby and directions

Leave iFruit on standby while playing. The new clock, translucent dock and lock slider sit over the included twilight illustration or your own wallpaper. Slide the padlock right to wake the phone. A short drag returns to the start. A tap or accessibility click also works.

Tap **Navigation** without waking the in-game phone. Select a place or tap the map, then confirm **Set pin**. The expanded view follows your heading once the game accepts the waypoint. It shows the next turn, the following instruction when available and your speed. Open the overview for a north-up route, or drag to browse. Tap the recenter button to follow again.

Close the map with **×**, Back or a swipe from the left edge. On a tall display with the driving dashboard visible, the compact map keeps following the route. Tap the speed to change units. Tap the map or **View route** to expand it again. When the display is short or text is enlarged, the turn and route shortcut take priority over the preview.

See [Interactive game GPS](interactive-gps.md) for road coverage, position data, voice guidance and clearing a pin.

## Camera Pro

Choose **Photo** or **Video** to put the white shutter or red record button in the centre. The small camera button beside zoom gives quick access to the other mode. During recording the main video control becomes a stop square. You can take a still while recording.

Use the framing grid, camera light and gyro controls above the square viewfinder. The sliders button opens sensitivity settings. Drag in the picture to aim and pinch or use the zoom controls. The camera uses the game feed and records silent game video.

## Reproduce the Android checks

Use the signed relay APK and a disposable Android 16 emulator with the dependencies in the [Android test instructions](../android/README.md). Run these from the repository root. The examples select host graphics. Omit that variable for the default software renderer.

```sh
export IFRUIT_TEST_BUNDLED_APK=1 IFRUIT_EMULATOR_GPU=host
python3 android/tests/standby_flow_emulator.py
python3 android/tests/camera_emulator.py --finder
```

The standby fixture supplies synthetic streets, places, vehicle speed and turns through the local relay. The camera test uses a sample image. These tests check UI behaviour and commands without a running game. Set `IFRUIT_SCREENSHOTS` to a local directory to save captures.

## Wallpaper source

The [twilight wallpaper](../android/res/drawable-nodpi/vice_twilight.webp) was generated with the built-in image generation tool and encoded as WebP. The dock, route, navigation controls and camera controls are Android views and vector artwork.

<details>
<summary>Image generation prompt</summary>

Create one exquisite vertical tropical dusk smartphone wallpaper, edge to edge, very tall 9:19 composition. Original coastal American art deco city at twilight across a bay, observed from a little beach; subtle luminous apartment windows and tiny glints in a low skyline, slender swaying palm silhouettes framing the far left and right, ocean reflections, a glowing apricot sun low in the sky near the center just over the horizon. Horizon around 63% down. Upper 40 percent is gorgeous uncluttered deep midnight indigo fading through soft periwinkle sky to warm coral pink peach and tangerine at the horizon. Bottom 25 percent dark ink navy foreground beach fading into deep marine blue. Premium graphic illustration like a finely crafted modern silk-screened travel poster, crisp botanical silhouettes, rich atmospheric perspective, elegant smooth painterly gradient color, very fine grain. Lush, atmospheric, inviting, calm. Keep important detail in middle 65 percent of width so sides can crop lightly. Full bleed. Only the artwork. No letters, no typography, no logo, no frames, no phone UI, no people, no inset, no clock.

</details>
