# Checking a blank startup on Vodka and Bogdy

If the window stays blank, run the following from the extracted VISE ZIP. Use the folder that contains the runner EXE and `vise.log`. A manually installed plugin is fine. The game can keep running during this check.

- On Windows run `py -3 install.py diagnose "C:\Games\Your runner"`.
- On Linux or Proton run `python3 install.py diagnose "/path/to/runner"`.

Compare the displayed UTC modification time with your launch. Keep the raw log private. The command prints selected results without copying game paths or arbitrary log lines into the report. Its exit code only tells you whether the command ran. **A report cannot confirm a live game, connection or pairing.**

| What the last recorded launch shows | What you can do |
| --- | --- |
| The log ends at phone home and grid setup, phone flow setup, phone UI readiness or map sprite setup | Let loading continue while you see progress. If the screen stays blank and the log stops changing, save the log locally before another launch replaces it. Close the game and retry once with the same settings. Keep your pairing and saves. |
| VISE finished scanning plugins without confirming iFruit | Check the launcher profile, active plugins folder and whether the manager enabled iFruit. |
| iFruit initialization failed | Check the reported stage, runner version and conflicting plugins in the [installation guide](../vodka/asi/INSTALL.md#troubleshooting-and-removal). |
| VISE loaded iFruit, gamepad readiness unconfirmed | If the shader percentage looks stuck, watch the number of pipelines ready. Let a rising count continue. Check again in Story Mode. |
| Virtual gamepad ready, Android tile registration unconfirmed | Open the in-game phone when play allows it. Check the log again. A missing entry alone cannot identify a GameUI problem. |
| Android tile unavailable, update VISE GameUI | Close the game and check the VISE version and GameUI support for the active runner. |
| Android tile registered | The game accepted the tile. Open the in-game phone to find it. Check pairing and sharing separately. |
| No usable log or incomplete startup | Check the folder and log level, then retry after loading finishes. A missing marker alone does not establish a failure. |

Only the last startup header within the final 4 MiB of a regular log file is used. A newer iFruit host entry supersedes earlier readiness messages. A changing file, missing header, incomplete line, duplicate name or link can prevent diagnosis. The installer also shows the report during **status** and guided setup after the installation checks succeed. Close the game for those commands. They warn about old logs when the plugin is absent or newer than the log. File times alone cannot identify which build ran.

## When startup stops during phone setup

On two separate stock Vodka starts under Proton Experimental, the game window did not appear within 90 seconds. One log ended at phone flow setup. The other ended one step earlier, at phone home and grid setup. These were new Proton profiles with populated game caches. The same profiles reached gameplay on retry.

On the launch that stopped at phone home and grid setup, two checks of the game process about 95 seconds apart found VISE loaded without any ASI mapped. A second profile with the same copied save and cache reached gameplay on its first attempt. These observations leave the cause unresolved. The stage describes the last line in the log. It does not identify a faulty component or tell you whether the game is still running.

A later stock Vodka launch stopped after VISE reported `game ui phone: ready`. The game window was still absent after 90 seconds and the log had no iFruit load entry. The same isolated profile reached gameplay on retry. **Phone UI readiness** refers to VISE finishing that setup step. Look for the separate Android tile result before testing the phone connection.

The **v1.0.0-rc.1** ZIP reports only that the iFruit load is unconfirmed at these phone stages. The updated helper names the stage only when the matching line is the final complete line in the latest startup and there is no later plugin result. Run **diagnose** again after loading to check for the plugin, controls and Android tile.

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
