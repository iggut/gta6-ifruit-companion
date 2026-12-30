# Checking a blank startup on Vodka and Bogdy

If the window stays blank, run the following from the extracted VISE ZIP. Use the folder that contains the runner EXE and `vise.log`. A manually installed plugin is fine. The game can keep running during this check.

- On Windows run `py -3 install.py diagnose "C:\Games\Your runner"`.
- On Linux or Proton run `python3 install.py diagnose "/path/to/runner"`.

To also check whether the local service responds, see [the optional setup check](#fresh-proton-profiles-with-build-69).

Compare the displayed UTC modification time with your launch. Keep the raw log private. The command prints selected results without copying game paths or arbitrary log lines into the report. Its exit code only tells you whether the command ran. **A report cannot confirm a live game, connection or pairing.**

| What the last recorded launch shows | What you can do |
| --- | --- |
| The log ends at pause menu row setup, phone home and grid setup, phone flow setup, phone UI readiness, map sprite setup or vehicle native setup | Let loading continue while you see progress. If the screen stays blank and the log stops changing, save the log locally before another launch replaces it. Close the game and retry once with the same settings. Keep your pairing and saves. |
| VISE finished scanning plugins without confirming iFruit | Check the launcher profile, active plugins folder and whether the manager enabled iFruit. |
| iFruit initialization failed | Check the reported stage, runner version and conflicting plugins in the [installation guide](../vodka/asi/INSTALL.md#troubleshooting-and-removal). |
| VISE loaded iFruit, gamepad readiness unconfirmed | If the shader percentage looks stuck, watch the number of pipelines ready. Let a rising count continue. Check again in Story Mode. |
| Virtual gamepad ready, Android tile registration unconfirmed | Open the in-game phone when play allows it. Check the log again. A missing entry alone cannot identify a GameUI problem. |
| Android tile unavailable, update VISE GameUI | Close the game and check the VISE version and GameUI support for the active runner. |
| Android tile registered | The game accepted the tile. Open the in-game phone to find it. Check pairing and sharing separately. |
| No usable log or incomplete startup | Check the folder and log level, then retry after loading finishes. A missing marker alone does not establish a failure. |

Only the last startup header within the final 4 MiB of a regular log file is used. A newer iFruit host entry supersedes earlier readiness messages. A changing file, missing header, incomplete line, duplicate name or link can prevent diagnosis. The installer also shows the report during **status** and guided setup after the installation checks succeed. Close the game for those commands. When a plugins folder is present, **diagnose** also checks for a missing plugin or a log older than the plugin. A copied log without a plugins folder still works for historical review. File times alone cannot identify which build ran. Close the game and use **status** to check the installed file against the ZIP.

## Stock Vodka with VISE 1.2.2

We upgraded an isolated Vodka 0.9.0-rc.2 profile from 1.2.1 to the [VISE 1.2.2 Windows x64 runner bundle](https://github.com/letilav0/VISE/releases/tag/v1.2.2) on Proton with retail 1.0.2.1. The archive matched the GitHub release digest and the published SHA256SUMS. We verified the unpacked file list against the bundle’s checksums. The PhoneComms library matched 1.2.1 byte for byte.

Upstream describes a Wine hang during hook installation. Our earlier 1.2.1 log stopped at pause menu row setup, before a confirmed Companion load. The same marker occurs on successful starts. We could not establish that the upstream fix addresses that particular stall.

The packaged **diagnose** command identified the pause step in the stalled log and Android tile registration in both later 1.2.1 logs. The installer recognized only a complete final marker. It left a log with additional text on that line, or later activity, unclassified at that step.

**December 30 live runs.** We started stock Vodka four times with the same warmed profile and separate copies of the same save. Phone Wallpaper 1.0.0 and both optional script adapters were enabled. Each run reached gameplay, registered the Android tile and virtual gamepad, served the packaged Android app on the local setup port and showed the phone grid. The last three launches restored the wallpaper saved on the Fold7 during the [first run](phone-mods.md#vise-122-on-stock-vodka). The readiness monitor polled every 250 ms starting after the game service launched. It reported 51.34, 51.06, 51.57 and 50.81 seconds to the first ready response. These are loading measurements. They do not establish a change in frame latency or a startup failure rate.

**Android tile exit.** On the same profile we opened the Android tile from a local viewer. With ASI `6110364042c7`, Backspace closed the tile and also stowed the phone. Escape opened the pause menu. This happened even when the viewer stayed connected. A first test with an eight-second read timeout had disconnected during the private display interval. We repeated it with a 35-second read timeout and checked that the viewer was still connected.

The corrected tile consumes phone cancel and pause while open, and keeps those controls disabled through key release. It checks for single-letter aliases on the stock Vodka **B** line in `bindings.ini` when the tile opens. It leaves that file unchanged. The setup QR appeared after a separate Enter press. During setup the game API rejected a touch with HTTP 409, and the local viewer received no additional video frames between the two settled samples. Back returned to the grid on the same viewer, and another Backspace stowed the phone.

The first two launches used ASI `6110364042c7`. The third (`8180fd5ecee0`) handled Backspace and Escape but missed R. The final build (`ac126df1f5c0`) passed all six checks below. We changed the letter in the disposable profile while the game was running and restored the original file byte for byte.

| Exit input | Duration | VISE 1.2.2 |
| --- | --- | --- |
| Backspace | 42, 165 and 750 ms | Returned to grid all three times |
| Escape | 165 ms | Returned to grid without pausing |
| Default R and remapped K | 165 ms each | Returned to grid with each binding |

**Older bundle.** We installed the same final ASI on VISE 0.9.8 in the isolated stock runner without the optional script adapters. Backspace, Escape and R each passed the same setup, privacy, grid return and subsequent stow checks at 165 ms. We captured the grid reference before closing the phone to avoid comparing against its closing animation.

These checks used a virtual keyboard with the game focused. They did not exercise a physical controller, non-letter remaps, Android video upload or every mod combination. The Fold7 wallpaper and call checks used the first ASI. We tested REDMAGIC on the final binary in a fifth launch from a separate profile. It reached readiness in 55.08 seconds. We did not repeat the Fold7 run on this binary.

## When startup stops during phone setup

During [the call-control checks](phone-mods.md#android-call-controls-on-vise) a stock Vodka process showed only the initial Americas window. Four samples between 22 and 59 seconds showed the same CPU time, no ASI mapped, no Companion listener and no change in the log after map sprite setup. A retry reached gameplay with the same files. Keep the log before retrying.

On two separate stock Vodka starts under Proton Experimental, the game window did not appear within 90 seconds. One log ended at phone flow setup. The other ended one step earlier, at phone home and grid setup. These were new Proton profiles with populated game caches. The same profiles reached gameplay on retry.

On the launch that stopped at phone home and grid setup, two checks of the game process about 95 seconds apart found VISE loaded without any ASI mapped. A second profile with the same copied save and cache reached gameplay on its first attempt. These observations leave the cause unresolved. The stage describes the last line in the log. It does not identify a faulty component or tell you whether the game is still running.

A later stock Vodka launch stopped after VISE reported `game ui phone: ready`. The game window was still absent after 90 seconds and the log had no iFruit load entry. The same isolated profile reached gameplay on retry. **Phone UI readiness** refers to VISE finishing that setup step. Look for the separate Android tile result before testing the phone connection.

The **v1.0.0-rc.1** ZIP reports only that the iFruit load is unconfirmed at these phone stages. The updated helper names the stage only when the matching line is the final complete line in the latest startup and there is no later plugin result. Run **diagnose** again after loading to check for the plugin, controls and Android tile.

## Fresh Proton profiles with build 69

**A loaded plugin can still leave desktop setup unresponsive.** With the revised local VISE ZIP you can check the service separately. On Windows use `py -3 install.py diagnose "C:\Games\Your runner" --check-setup`. On Linux or Proton use `python3 install.py diagnose "/path/to/runner" --check-setup`.

The optional check requests the APK from `127.0.0.1:18767`, compares its SHA-256 with the APK in the package and discards the download. It waits up to three seconds. It never follows a redirect or requests a pairing code. The local endpoint is independent of the chosen runner folder. A matching result confirms a responsive setup service serving the expected APK. It cannot identify the game process, verify a pairing or prove that the phone can reach the PC. Without the option, diagnosis stays offline.

If the check times out, look at the game and the pipeline count. Let a rising count continue. If setup and loading both stop responding, save the log privately, close the game and retry once with the same settings. Leave the saves, caches and pairing files in place.

### Results on six profiles

Stock Vodka reached gameplay on all three first attempts. Experimental Bogdy reached gameplay on one first attempt and on both retries. All six profiles showed a moving Camera preview. Each row below follows one profile. Times for a retry start at its own launch.

| Profile | First attempt | Time to gameplay on successful launch | Camera frames during the check |
| --- | --- | ---: | ---: |
| Stock 1 | Reached gameplay | 51.8 s | 148 |
| Bogdy 1 | No window, before ASI load | 36.7 s on retry | 162 |
| Stock 2 | Reached gameplay | 52.1 s | 123 |
| Bogdy 2 | No setup response after ASI load | 41.1 s on retry | 91 |
| Stock 3 | Reached gameplay | 115.0 s | 57 |
| Bogdy 3 | Reached gameplay | 84.0 s | 91 |

The APK check passed on both third profiles while the virtual gamepad was ready and Android tile registration was still unconfirmed. Both later registered the tile and reached gameplay. The local setup check can succeed before the phone is usable in the game.

After closing the games, we used the updated installer on each played copy. Status, repeat install, removal, rollback and removal again left the checked files unchanged, including the copied saves, pairing and other plugins. We compared hashes for 286 files per stock profile and 548 per Bogdy profile, excluding caches, the iFruit plugin and the installer’s own files. We separately verified plugin removal and byte-for-byte restoration. The original installs stayed intact. After removing the test profiles, all 108 tracked save files still matched their starting hashes.

### What happened on Bogdy

- **Before plugin load**, the first profile stopped after `game ui phone: ready`. Four snapshots from 31.9 to 82.7 seconds showed VISE mapped, no ASI mapped and an unchanged log. No game window appeared. A monitoring script edit caused a shell error at the end of the wait. The last independent snapshot sets the lower bound. The retry reached gameplay at 36.7 seconds.
- **After plugin load**, the second profile opened a window and reported all six plugins loaded. The desktop setup listener was present but returned no APK bytes in three-second requests starting at 53.9, 91.6 and 229.6 seconds. The game, graphics and VISE log sizes stayed unchanged across those checks. The new command reported the plugin load and the setup timeout separately. On retry, the same command confirmed the APK and gameplay was available at 41.1 seconds.

Neither observation identifies a cause. We saw the same phone UI message during successful startup. A retry can also reuse cached work. Keep Bogdy experimental.

In a later [PhoneComms test](phone-mods.md#first-wake-on-stock-vodka-and-bogdy), a Bogdy launch ended its log at vehicle native setup. Five samples from 27 to 65 seconds showed the same process with VISE core mapped, no Companion or Luau plugin mapped, no game window and no listener. The log stopped at exactly 2,048 bytes, so later messages may have been buffered. The installer now recognizes this exact final line. The same isolated profile reached gameplay on retry and the report confirmed tile registration. This observation does not establish where startup stopped or why.

### How we measured startup

The [individual attempts](vise-fresh-69.csv) use milliseconds from the request to launch the game. We created a separate Proton Experimental 11.0-20261209 prefix for each profile and checked the packaged installer on isolated copies of stock Vodka 0.9.0-rc.2 and Bogdy VIctory AMD fac3da1a. Each had VISE 0.9.8, retail 1.0.2.1, a copied save and an existing game cache. Profile creation and installation time are excluded. Each retry kept the same prefix, caches, plugins and settings.

We sampled the VISE log and authenticated HTTPS status roughly every 200 ms when responsive. Window detection polled about once a second. Times are first observations, so detection can lag the underlying event. A blank cell means the event was not observed. For unsuccessful attempts the wait column records the last independent process snapshot.

On reaching gameplay we checked the mapped ASI against the ZIP, verified all six plugins loaded, compared the desktop APK byte for byte, left the vehicle and opened the phone. We checked the home screen and the Camera icon before tapping it. The local subscriber counted timestamped Camera frames through the end of a two-way pan. The final column is the peak mean absolute difference from the initial picture on a 64 × 64 grayscale grid. The test required a difference above 3 on a 0–255 scale.

The desktop ran a private 1920 × 1080 Sway display with frame generation off. VKD3D used `single_queue` on stock and `pipeline_library_app_cache` on Bogdy. The local model was paused for the first two pairs of launches. It restarted after gameplay began on the second Bogdy retry, before the pan. That run supplies functional evidence only. The launcher wrapper ended during cleanup after the pan, so we completed cleanup separately and checked the original files. For the last pair the model remained online, other desktop work was active and the game service memory limit was 13 GiB instead of 20 GiB. These are startup checks on one host. They cannot establish runner speed rankings, failure rates, physical handset performance or native Windows compatibility.

### Checking the revised ZIP

The packaged ASI remained byte-for-byte identical to the one used in the games (SHA-256 prefix `c97cb2c5c73fa6e3`). The revised ZIP includes the new installer and instructions. With the packaged Linux relay stopped, the extracted installer reported no listener on both Linux and Windows Python under Wine. When the relay started on loopback, both verified the matching APK. The relay configuration stayed unchanged.

The installer suite passed all 50 tests on Linux. Under Wine, Windows Python passed 47 and skipped three tests for case aliases and POSIX links. Tests cover a different APK, a short download, unexpected response lengths, a redirect, server errors, an unresponsive service and keeping the default diagnosis offline. Native Windows still needs a separate check.

## Bogdy controls with and without iFruit

**Neither earlier stall recurred in four fresh launches.** The two launches with iFruit returned the expected APK and reported gamepad readiness. Both controls got through the same rendering checkpoint with iFruit removed. This small sample leaves the cause open. Bogdy remains experimental.

| Launch order | iFruit | Plugins loaded | Swapchain presentation message | First present timing summary | Render phases built |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | Removed | 5 | 3.66 s | 8.99 s | 18.94 s |
| 2 | Installed | 6 | 3.85 s | 9.60 s | 19.73 s |
| 3 | Installed | 6 | 4.49 s | 10.20 s | 19.58 s |
| 4 | Removed | 5 | 3.85 s | 9.03 s | 19.54 s |

The [startup observations](vise-bogdy-69.csv) use separate Proton Experimental 11.0-20261209 prefixes for Bogdy VIctory AMD fac3da1a, VISE 0.9.8 and retail 1.0.2.1. Each had the same copied save and populated Bogdy cache, a private 1920 × 1080 display, frame generation off and the same five other plugins. We used the build 69 ZIP, removed iFruit with its installer for the controls and confirmed the mapped plugin count twice per process. The local model stayed online and the game memory limit was 13 GiB. The game services reported zero peak swap use.

Times start at the launch request and mark observations of log messages, sampled about every 190 ms. The measured swapchain message announces presentation to a window. The later timing summary covers multiple presents. Neither measures when pixels first became visible. We sent Enter to the private game window about 10 and 20 seconds after detecting it. We checked desktop setup after the render checkpoint, with no startup video subscriber or continuous status requests. These short runs ended before testing gameplay or connecting phones.

### Comparing the two stalls

In the earlier failed attempts, neither engine log reached the swapchain presentation message. Linux process snapshots showed the following differences.

- Before the plugin scan, 33 of 53 threads were waiting in `anon_pipe_read` in all four snapshots between 31.9 and 82.7 seconds.
- After all six plugins loaded, 89 of 109 threads were in that wait in all eight snapshots between 19.6 and 229.6 seconds. They included the main thread and the iFruit HTTP, JPEG and frame workers.
- In the four new launches, zero to two threads out of 168–191 were in that wait at each snapshot. We sampled around 14 seconds and again around 24 seconds. The CSV gives the first snapshot per run.

A single pipe wait also occurred in a working HTTP worker. The counts describe a widespread wait across game threads during the stalls. They cannot identify which operation held up the process or prove a deadlock. The trials also differ in startup monitoring and background load. On a recurrence, capture the Wine server and game process together before retrying.

### Detecting an old log after removal

After removing iFruit from the second test profile, the previous standalone **diagnose** still showed the earlier load and gamepad readiness. Only **status** warned that the file was gone. The revised helper checks plugin metadata before showing those log results. It leaves the log usable when a plugin path is ambiguous or inaccessible and skips the file comparison for a standalone log copy.

We reproduced the missing-file and older-log warnings with the extracted ZIP on Linux and Windows Python under Wine. The installer suite passed 53 tests on Linux and 49 under Wine with four filesystem-specific skips. Installation, removal, rollback and a final removal preserved all 545 checked files in each control and all 547 in each enabled profile, excluding caches, installer state and the plugin itself. The ASI matched the one used in the game launches byte for byte. Native Windows remains untested.

The [packaged upgrade tests](releasing.md#check-an-upgrade-from-a-manual-copy) also passed on 12 disposable Linux profiles using the build 69 PengVIn archive and revised VISE ZIP. For each of PengVIn, stock Vodka and Bogdy, we upgraded three manual installs (0.8.0, 0.9.0 and RC1) and one installer-managed RC1. Each test included rollback, reinstallation, removal and restoration. These checks used installer fixtures without gameplay.

## Starting with empty caches

**If the pipeline count is rising, let the game finish.** On stock Vodka the counter went from 4,231 to 4,995 while the display still read 5%. Both runners loaded iFruit within five seconds and took nearly seven minutes to reach gameplay with empty caches. A blank background and an unconfirmed gamepad during this time were compatible with a successful launch.

| Runner and cache | Plugin loaded | Gamepad ready | Tile registered | Game ready |
| --- | ---: | ---: | ---: | ---: |
| Stock Vodka 0.9.0-rc.2, empty | 4.2 s | 389.8 s | 400.3 s | 410.7 s |
| Stock Vodka, repeat | 4.6 s | 67.3 s | 78.3 s | 88.0 s |
| Bogdy VIctory AMD fac3da1a, empty | 3.2 s | 394.6 s | 402.5 s | 411.8 s |
| Bogdy, repeat | 3.8 s | 20.8 s | 27.7 s | 37.1 s |

Each row represents **one launch**. These are observations on one machine. They cannot predict wait times or rank the runners. The repeat launches retained about 7.7 GiB of game cache on stock and 4.7 GiB on Bogdy, plus the graphics caches. Stock still showed missing shaders on its second launch. At Bogdy’s render phases checkpoint the first run logged 19,042 shader misses and zero hits. The repeat logged 3,840 hits and zero misses. Those counts cover different amounts of work.

### Opening the phone and Camera

| Runner and cache | Unlock to checked home screen | Tap to first tagged picture | Tap to first picture on final route |
| --- | ---: | ---: | ---: |
| Stock Vodka, empty | 764 ms | 386 ms | 897 ms |
| Stock Vodka, repeat | 746 ms | 358 ms | 358 ms |
| Bogdy, empty | 754 ms | 345 ms | 860 ms |
| Bogdy, repeat | 746 ms | 342 ms | 342 ms |

**The first picture could give a misleading impression of readiness.** On each empty-cache launch the first Camera route carried just three pictures before a second route took over. Both repeats stayed on one route. On the first stock run the test sent a pan using the previous route and received HTTP 409. It refreshed status and used the current route for further input. Keep the route check in place to prevent stale input from reaching the wrong screen. Four runs cannot establish whether cache state caused the changes.

The [measurements in milliseconds](vise-cache.csv) include all four launches. All four reached a moving Camera preview. The first stock run also included a test environment fix before unlock, a rejected pan and a small pan below the movement threshold. Every run then used the same larger pan. The last column of the CSV gives the peak mean absolute change from the starting picture during that larger pan, measured on a 64 × 64 grayscale image from 0 to 255. All exceeded three levels. Picture counts run through the end of that pan. The recording windows differ.

The [follow-up recording tests](camera-render-gap.md) reproduced an unwanted Camera close during a game stall. The updated plugin preserved the screen ID in all four interrupted runs. The measurements above describe the earlier plugin.

### How to repeat the check

Use separate runner and Proton profile copies. Keep the originals and their caches intact. Start with empty runner and XDG graphics cache directories in each copy. Keep the same game files, settings, copied save, VISE files and packaged ASI for both starts. After the first run, replace any changed **private** save files with that same seed. Keep the cache created during the run. This tests a return launch after one session. The OS file cache and existing Proton setup can still help either launch.

These runs used Series X retail 1.0.2.1 under Proton Experimental on an RX 7900 XTX with a private 1920 × 1080 Sway display, frame generation off, VISE 0.9.8 and the local build 58 ASI. The test requested three frames of swapchain latency. The local model was paused. Package builds and installer tests overlapped part of the first stock launch. Each runner used its own launch settings. The stock VKD3D log included `single_queue,pipeline_library_app_cache`. Bogdy used `pipeline_library_app_cache` and its own preload settings. Neither series isolates the cost of any one setting.

1. Start the monotonic clock just before requesting the game process, after preparing the profile and private display. Subscribe locally to the timed preview from startup. Sample the log and authenticated status about every 200 ms. Keep the log in RAM. Verify the installed ASI hash and the loaded module path in the game process. Check the VISE scan for zero failures.
2. Capture a complete copy of the log during loading and a second copy in play. Run the extracted installer’s **diagnose** on each copy. Check the gamepad and tile lines separately. Use the first positive `game_hooked` status as the game-ready timestamp. Wait for free roam and exit the vehicle before testing the phone.
3. Request unlock. Check touch availability, absence of view-only and waiting states, and the Camera icon against a reference portrait before tapping. Record the first tagged Camera picture after the tap and the first picture on the last Camera route. Confirm movement by panning both ways and comparing grayscale pictures.

The log times are first observations, rounded for readability. Input checks include polling and game transitions. The delays before wake and tap include manual checks and vary between launches. The local subscriber measures picture arrival on the PC. It cannot establish handset display latency, Wi-Fi performance or the time a player would have seen the first usable frame.

The 1.0.0 preview ASI in the revised ZIP matched the tested plugin byte for byte (SHA-256 prefix `4fa3bcf4cc88bdc0`). The ZIP changes the installer messages and setup guide. All four processes mapped the expected ASI and scanned six plugins without failure. The revised installer produced identical Linux and Windows Python reports under Wine for the eight loading and gameplay snapshots and the 20 earlier logs below. Each loading snapshot showed the wait guidance. Each gameplay snapshot confirmed the virtual gamepad and Android tile. Registration alone cannot confirm a working stream.

## Earlier launches

**A later stock Vodka launch stalled at map sprite setup and succeeded on retry.** During the [REDMAGIC control study](control-redmagic.md), the private Proton game process still had VISE mapped after a minute. The iFruit ASI was absent from its mappings. The packaged diagnosis of the saved RAM log reported map sprite setup with no confirmed iFruit load. The next launch with the same settings loaded the plugin and reached gameplay. This locates the interruption before iFruit loaded in that process. It does not identify the cause.

### Earlier startup comparison

Two earlier [launches during the input tests](selection-wake.md#setup-and-controls) ended their logs at `game ui map sprites: ready`, one per runner. **Neither stall recurred in 16 follow-up launches.** The last message identifies where logging stopped. It cannot identify the cause or rule out another stall.

| Runner | Plugin present, scans completed | Plugin absent, scans completed | First observed scan completion with plugin | Without plugin |
| --- | ---: | ---: | ---: | ---: |
| Stock Vodka 0.9.0-rc.2 | 2/2 | 6/6 | 3.4–4.0 s | 3.4–6.2 s |
| Bogdy VIctory AMD fac3da1a | 2/2 | 6/6 | 4.0–4.4 s | 3.6–5.2 s |

The [observations in launch order](vise-startup.csv) time the first appearance of each message, sampled about every 200 ms starting just after requesting game startup. Multiple events can fall in one sample. These times exclude profile preparation and cannot measure the plugin's own execution time. The groups are small and uneven. Packaging and other host work overlapped later controls, so comparing their speed would be misleading.

1. Use isolated copies of each runner, a warm cache, a separate Proton prefix and copied saves. These runs used retail 1.0.2.1, VISE 0.9.8, Proton Experimental, an RX 7900 XTX and a headless 1920 × 1080 Sway session. Frame generation was off. Stock used `single_queue` and Bogdy used `pipeline_library_app_cache` for VKD3D. The local model was paused during each batch.
2. For each runner reverse the order of the enabled and disabled launches in the second pair. Follow with four more disabled starts per runner. Keep the same five other ASIs in each runner. Use the packaged plugin with SHA-256 prefix `0555e27c99a468ce` in enabled copies. Keep it outside the plugin directory in controls. Disable automatic relay startup and browser opening. No handset or Wi-Fi traffic is needed.
3. Watch a fresh log in RAM for the startup header, sprite setup, filter hooks, iFruit load and plugin directory completion. Stop observing six seconds after that last message or at 75 seconds. Check the mapped files of the process containing `vise_core.dll` before closing the private session. The ASI was mapped in all four enabled runs and absent from all 12 controls. An empty load time means no iFruit load entry.
4. Verify the original runner files and saves after the batch. All 108 tracked save files and both sets of plugin, proxy and VISE core hashes matched. The local model responded to its health check after restoration.

The 16-launch comparison stopped before normal play. It did not exercise cold caches, automatic relay startup, free roam, gamepad input or phone performance.

## Checking the extracted package

Linux Python and Windows CPython 3.12.15 under Wine produced identical reports for all 20 game logs. The two original stalls stopped at sprite setup. Both successful retries showed gamepad readiness. The four short enabled starts showed a loaded plugin and positional touch with gamepad readiness still unconfirmed. All 12 controls showed a completed scan without a confirmed iFruit load.

On each platform we tested copied managed profiles for both runners. A conflicting script blocked **status** while **diagnose** still worked. After moving the fixture aside we cancelled guided setup, installed the packaged build, verified the old-log warning and rolled back. All four previous plugins matched byte for byte. Each copy retained all 158 checked game data and local profile files.

Repeat the [installer regression tests](../vodka/asi/tests/installer.py) with `python3 vodka/asi/tests/installer.py`. All 40 passed on Linux. Under Wine 37 passed and three filesystem-specific tests were skipped. Native Windows and mod-manager installation still need separate checks.
