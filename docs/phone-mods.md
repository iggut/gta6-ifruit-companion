# Phone mod compatibility

**Release goal — full compatibility with every popular mod that uses the phone.** This is the working inventory for [v1.0.0](roadmap.md#phone-mod-compatibility). A replay proves the behavior exercised by its script. It cannot establish that a game build paints the right screen, routes input correctly or stays stable with other mods loaded.

## Starting inventory

See the [December 30 catalog review](#december-30-catalog-review) for new versions and additional test targets. The starting list combines the [documented integrations](../README.md#phone-mods), installed PengVIn manifests and the local PengVIn community catalog at revision `0f156c3`. It is incomplete. The versions identify test targets and known differences. They are not a ranking or a claim about the latest available versions. Check current PengVIn, VISE and aVIary listings, downloads, issue reports and active mod collections before each release. Include mods that use a contact or a text as their entry point even when their catalog category is unrelated to the phone.

| Mod or shared feature | PengVIn evidence and open work | Vodka and other runners |
| --- | --- | --- |
| VISE Apps and PhoneComms | 1.2.1-pengvin.1 opened Sunshine and The Contractor in game. [1.2.2-pengvin.2 opened both shops and The Contractor over Wi-Fi](#two-phones-on-vise-122). [Both phones returned to video on all 16 live calls](#pengvin-phonecomms-calls). [Build 70 addresses missed standby taps](#standby-call-timing-on-redmagic). Verify audio and real mod conversations separately. | [Both phones displayed banners with VISE 0.9.8](#vodka-phonecomms-banners). [First wake passed on stock Vodka and experimental Bogdy](#first-wake-on-stock-vodka-and-bogdy). [Optional Android call controls](#android-call-controls-on-vise) passed [ten live calls](#tracing-calls-and-returning-to-video) after a route fix. The [earlier REDMAGIC hang-up miss](#live-call-handoff-after-upgrading) did not recur in the [build 70 retest](#build-70-live-call-retest). Its cause remains open. [Apps opened Palmshift and returned home on REDMAGIC](#apps-and-palmshift-on-stock-vodka). [Direct taps on Apps icons](#direct-icon-selection-on-vodka) opened Palmshift and TRAP on REDMAGIC. [Palmshift touch](#palmshift-touch-on-stock-vodka) covers catalog and garage controls. Check additional entries. |
| ViceGarage 0.6.0, Boats and Pics 0.4.0 and The Contractor 2.0.0-beta.9.1-pengvin.4 | [Build 13 garage menus on Fold7](#game-comparison-on-fold7). [Earlier VISE 1.1.0 game tests](release-checklist.md#vise-110-compatibility) and script replays. [Both phones navigated The Contractor](#two-phones-on-vise-122). [Job acceptance, location, abort, banners and binding cancellation](#the-contractor-on-two-phones) passed in one on-foot session. [In-car checks](#in-car-controls-and-idle-redraws) covered driving inputs and idle menu repairs. Verify payouts, physical gamepad input and garage transactions separately. | Verify shared menu ownership, confirmation and Back on available ports. |
| Palmshift 2.0.0, VICEHUSTLING 1.7.1, VI-Stance 0.8.7 | [In-game search and switching between Palmshift and TRAP](#palmshift-search-with-trap-installed) passed with a desktop keyboard and on [Fold7 over Wi-Fi](#fold7-search-and-message-previews). Replays cover expiring offers and hold actions. [REDMAGIC search and PhoneComms interruptions on both phones](#redmagic-search-and-call-interruptions) passed. [Typing during live TRAP requests](#typing-during-live-trap-requests) and [Accept and Later](#trap-bookings-and-active-jobs) passed on both phones. [Delivery navigation](#trap-delivery-navigation) respected player pins. [Moving deliveries and payment](#moving-deliveries-and-payment) showed a missed first tap. Both phones accepted on the first tap in the [Wi-Fi retest](#moving-delivery-retest-over-wi-fi). | [Palmshift catalog navigation and Back](#apps-and-palmshift-on-stock-vodka) passed on REDMAGIC. [TRAP shares the folder with Palmshift](#trap-and-palmshift-on-stock-vodka). [Optional TRAP touch](#direct-touch-in-trap-on-vodka) passed on REDMAGIC over Wi-Fi. Verify VI-Stance and alerts separately. |
| Help Me 1.1.0, Boat Hoes, Trailer Hoes 0.5.1 | Replays cover 911 prompts and list selection. Verify physical priority. | Check call and launcher ownership per port. |
| Contacts and native calls | [Fold7 with Heist Hotline loaded](#heist-hotline-and-contacts-on-pengvin) | [Fold7 and REDMAGIC on stock Vodka with VISE](#contacts-and-native-calls-on-vodka) passed navigation, outgoing call protection and a synthetic PhoneComms handoff. |
| Heist Hotline 0.4.1 | [Contacts and outgoing calls on Fold7](#heist-hotline-and-contacts-on-pengvin) passed with the mod loaded. Yasmani was locked. | No port verified here. |
| Grand Land Lord 0.1.1-pengvin.1 | [Keyboard and Fold7 over Wi-Fi](#grand-land-lord-on-pengvin) opened listings and floor plans. Use game controls for transactions. | No port verified here. |
| Phone Maps 0.3.2 | [Game controls and optional direct touch on Fold7](#phone-maps-on-pengvin) passed for aim, pin, rotation, clear and exit. Zoom and Follow passed by touch. REDMAGIC pending. | PengVIn adapter only. No other runner verified. |
| Flatbed Bros 2026.12.29-5.pengvin.1 | [Fold7 in PengVIn](#flatbed-bros-on-pengvin) opened vehicles, garages and ads. Game controls handle orders, renames and the Scooter Bros switch. | The separate Flatbed Bros 2026.12.27 build is unverified. |
| FruitBridge 0.3.2 and 0.2.2 | [Fold7 launcher and simulated call in PengVIn](#fruitbridge-032) on 0.3.2. Both versions passed script replays. Live provider pairing and calls remain open. | Verify port availability and input ownership. |
| Real Garages VI (Sunshine) 0.23.1-pengvin.1 | Stock and [direct touch](../pengvin/ifruit-companion/sdk/README.md#sunshine) changed Marv’s preference in game. [Both briefly became view-only](#sunshine-0231-in-game). [Scoped Back returned to the grid](#stock-sunshine-in-game-comparison), but some accepted actions missed. [Timed navigation checks](#stock-sunshine-refresh-timing) cover identical redraws. Verify confirmations and both handsets separately. | Check the matching garage app and message delivery where available. |
| Garage Lens 0.6.0-pengvin.1 and .2 | [My Vehicles on Fold7 and REDMAGIC](#garage-lens-preview-checks) passed with the optional .2 build. The stock desktop card sometimes showed the previous vehicle. Version .1 has replay coverage only. | Verify preview support on available ports. |
| PandaMart 8.0.0 and Pandakea | [Direct touch opened both shops in game](#pandamart-and-pandakea-800). Stock stayed view-only without the renderer helper. [Both handsets navigated the catalogs](#two-phones-on-vise-122). Verify payment confirmation. | Check for corresponding ports and verify their phone UI. |
| Do Not Disturb 0.1.0 | [Native call hold and release on Fold7](#do-not-disturb-010). The game supplies the caller’s name when available. | PengVIn native mod. Check equivalent call holds separately on other runners. |
| ViceNet 2.2.3, 2.2.40 and 2.3.2 | [Fold7 conversations and previews on 2.3.2](#vicenet-232). All three versions passed script replays. The [optional touch build](../pengvin/ifruit-companion/sdk/README.md#vicenet) leaves typing and sending to game controls. Verify those controls and longer sessions. | Identify and test supported messaging integrations. |
| PengTube 1.1.0 and Game DeVIce 0.6.3 | Check registered input, orientation, text entry, playback and return to the native phone. Use disposable saves for any state changes. | Check port availability before assigning coverage. |
| Flying Cars 1.1.0 and Real Florida Overhaul 3.2.0 | Catalog candidates for contact actions and renamed phone UI. Verify dialing, icons, labels and localization. | Check port availability and equivalent actions. |
| Phone2D, FruitBowl and other phone camera replacements | Inventory ports, file ownership and display conflicts. | [Existing installer conflicts](../vodka/asi/INSTALL.md) remain open. FruitBowl shares an ASI filename. Keep conflict protection until safe coexistence is demonstrated. |

## December 30 catalog review

We checked the [PengVIn catalog at 674a586](https://git.gtahub.st/pengvin-community/pengvin-community-mods/src/commit/674a586f9862bf3a91a8e19b49a81423c0321396/catalog.json) (116 repository entries and 50 linked entries) and [aVIary at 6e96782](https://github.com/CrumbleCode/aVIary-registry/tree/6e9678279a8df2c3a4c7f3819fd7f40cc9c92a3d/mods) (648 manifests). The tables below identify additional tests from the listings. Popularity, active installations and third-party reports still need independent review. Keep previous results tied to their original versions.

### PengVIn changes to check

- **Input and calls.** Native Input 2.0.4 (`jf-touch`) adds mouse navigation. Check for double activation when switching between mouse and handset. [Do Not Disturb 0.1.0](#do-not-disturb-010) held the synthetic calls until release on Fold7. Check the same behavior on REDMAGIC. [Heist Hotline 0.4.1](#heist-hotline-and-contacts-on-pengvin) still needs a save with Yasmani and his armored truck mission completed.
- **App registration and return.** Repeat [Phone Maps 0.3.2](#phone-maps-on-pengvin) on REDMAGIC. Repeat [Grand Land Lord 0.1.1-pengvin.1](#grand-land-lord-on-pengvin) on REDMAGIC. Check My Music 0.1.0. Verify the Apps list, overflow, focus, Back and return to the correct tile before testing actions that change a save.
- **New versions.** The [FruitBridge launcher](#fruitbridge-032) recognizes the exact 0.3.2 and 0.2.2 scripts. Check live Wi-Fi pairing and call controls separately. See the [ViceNet 2.3.2 comparison](#vicenet-232). Recheck Real Florida Overhaul 3.2.1.
- **Unchanged scripts.** VICEHUSTLING 1.7.1-pengvin.2 has the same menu, order and ring scripts as the tested .1 release. The phone module in VI-Stance 0.8.8-alpha.2 matches the pinned script, but the HUD and font scripts changed. Retest both native plugins in game before extending the supported versions.

### Vodka and LarpCity targets

The aVIary manifests mark both builds **untested** for the following versions unless indicated. These are candidates for a runner test. A PengVIn adapter does not establish support on either build.

| Interaction | Versions to test | What to observe |
| --- | --- | --- |
| App owners | VISE Apps 0.2.0, phone-kit 0.3.0 with enRAGE VI 0.1.0-alpha.6 | Folder registration, competing launchers, focus and Back. Respect the phone-kit conflict with Leonida Registry. |
| Shared garage and vehicle menus | ViceGarage 0.6.0, Boats and Pics 0.4.0, Garage Lens 0.6.1, Real Garages VI 0.25.0, Flatbed Bros 2026.12.27 | One elected menu, accurate row selection, no stale orders or duplicate charges. |
| Touch and confirmation | Palmshift 2.0.0, VICEHUSTLING 1.7.1, VI-Stance 0.8.9-alpha.1, Trailer Hoes 0.4.4, Help Me 1.1.0 | Search, physical priority, holds and cancellation. Check The Contractor 2.0-beta.9.1 and PandaMart 8 on Vodka separately. |
| Input, overlays and mirroring | JF PC Native Controls 1.5.3, Vice Phone 0.4.6-dev.8, GTAndroid Link 1.2.9 | Compare input and display ownership in isolation before combining. Keep Phone2D 0.6.4 disabled for Companion installs on Vodka. |
| Appearance and media | Real iPhone 1.3.3, [Phone Wallpaper 1.0.0](#phone-wallpaper-on-stock-vodka), Phone Camera 1.3.1, Gallery Exporter 1, Real Web Browser 0.9.6 | Check app mapping, rotations, camera handoff, text focus and return to the correct gallery item. [Companion Gallery passed on both phones](compatibility.md#snapmatic-gallery-on-fold7-and-redmagic). [Gallery Exporter 1 on stock Vodka under Proton](compatibility.md#gallery-downloads-and-gallery-exporter) needs the optional storage link for default profiles. Windows remains unverified. |

Vice-Versa 1.1 and Vice Real Phone 1.1.0 declare a mutual conflict. Both version records have empty build maps. Verify runner support separately and never use that pair as a combined test.

## Apps and Palmshift on stock Vodka

We used stock Vodka 0.9.0-rc.2 under Proton, VISE 1.2.2, VISE Apps 0.2.0 (the folder reports 0.1.7) and Palmshift 2.0.0. The mod archive SHA-256 prefixes were `239d4912ddb5` and `5b8ab23e25a0` respectively. Each cold start used a fresh copy of the same save.

With Companion absent, **R** returned to the home screen from the catalog. Both **R** and **Backspace** returned home from the folder. On the earlier Companion plugin (`531a06c75c87`), the game logged Palmshift closing and restoring the original display. REDMAGIC still showed the selected Itali RSX six seconds later. The last three screenshots were byte-identical.

Companion watches for the folder or catalog to open. It restores home controls after 450 ms of native phone frames with less than 200 ms between frames. At low frame rates, Apps and Palmshift can also return home after 900 ms with less than 350 ms between frames. Another mod draw, a new launch or a longer pause interrupts the check. Static pages keep their own rules.

The first fix brought the catalog back to home twice, but Back from the folder also stowed the phone. The local viewer reproduced that with a 55 ms B press. A temporary script blocked just the three menu cancel actions for 160 ms after release. All three repeats with those actions returned home. We removed the script before testing the packaged fix.

**Packaged retest.** We installed the plugin (`cc2dc60d012c`) from the VISE ZIP on the disposable profile. REDMAGIC ran the separate Android build 73 preview over router Wi-Fi. Automated handset gestures and a virtual desktop keyboard exercised these paths in one game session.

| Action | Result |
| --- | --- |
| Android Back from Apps | 3 of 3 returned home with touch available. |
| Android Back from Palmshift | 2 of 2 returned home, including after moving from Banshee to Itali RSX. |
| Desktop Backspace | Returned home once from each screen. Enter opened the highlighted app. |
| Android Back from home | Stowed the phone normally. |

**Keyboard difference on that build.** With Companion connected, **R** left both screens open and **Space** did not launch the highlighted app. Without Companion, R and Space worked. The folder reads game menu actions only when VISE reports no controller. VISE detected the virtual SDL controller with Companion. Use **Enter** and **Backspace**. Palmshift also uses letter keys for Search, so remapping every R press to Back could cancel typing.

**Mapped Back retest.** Plugin `c16f736a9a14` from VISE archive `4dbe65e2756e` reads Vodka’s configured B letter when the folder opens. It only passes a fresh press to the virtual pad while the folder owns the screen. With a local viewer, R presses of 105 and 115 ms each restored home. A 750 ms hold returned home and then stowed the phone. Tap and release. The same session passed a 55 ms B press from the folder, a separate Palmshift launch, a move to Itali RSX and B to return home. Enter and Backspace remain the recommended desktop controls. The letter shortcut does not apply inside Palmshift.

**Repeated exits on the packaged plugin.** In the same game session, a new local viewer alternated five folder visits with five catalog visits. All ten returned to a fresh home image with touch enabled. We sent a directional input using each retired screen identifier after opening the folder, after entering the catalog and after returning home. All 25 attempts received HTTP 409 with `stale_route`. The local check took 506–545 ms from sending Back through observing the next home frame and confirming rejection. It polled every 40 ms and included the 450 ms confirmation period. It does not measure handset display latency.

### Palmshift touch on stock Vodka

**Setup.** Stock Vodka 0.9.0-rc.2 under Proton, VISE 1.2.2, VISE Apps 0.2.0, Palmshift RT 2.0.0 and VICEHUSTLING 1.7.1 shared a disposable profile. We enabled Apps, TRAP and [Palmshift touch](../vodka/asi/INSTALL.md#tap-cars-in-palmshift-rt) separately. The script check recognizes Palmshift by its normalized SHA-256 prefix `90cf41e7214c`. The latest tests here use local VISE archive `92743dd8d968` with plugin `835961662dc1`.

**Why Search matters.** On the first run we opened Search from Filters and tapped C, O and M. The results showed Comet S2 and ’88 Comet. We reset the filters, visited both garage tabs and returned home. After switching viewers, taps on REDMAGIC changed the highlighted icon but Apps failed to open. Desktop Enter also failed. VICEHUSTLING logged that it held 844 controls before the viewer switch. Palmshift queried the left bracket key while reading Search input. The same key [caused a conflict on PengVIn](#palmshift-search-with-trap-installed). The revised adapter uses the sampled X button and skips that keyboard shortcut.

**First package.** On ZIP `82a4ca6a68cb` the local viewer selected each of the six cards on page one and returned from each matching detail page. Moving the selection with the desktop Right key during a touch changed pages. Releasing the old touch returned HTTP 409 and the catalog stayed open. We made these checks before the Search conflict above.

**Recovery.** With ZIP `03626656cd9b` and the bracket shortcut removed, the runner slowed to 4–5 FPS before we reached Search. The phone briefly reported itself hidden and the catalog returned without direct touch. This run could not establish that removing the shortcut fixed the earlier conflict. ZIP `5a9aeaf19d23` added a request for a fresh capture when Apps or Palmshift reports a page on a display that has lost its owner. Tests cover retiring the old gesture, waiting for the new image and respecting another active app.

**Slow frames.** In a host test, steady 200 ms gaps kept resetting the earlier return check indefinitely. The [display tests](../vodka/asi/src/display.rs) now cover Apps and Palmshift at 200, 223, 250, 273 and 349 ms between frames. With uneven frame times, the first complete 450 ms or 900 ms sequence wins. A 350 ms gap restarts confirmation. The tests also interrupt the sequence with an app draw, a screen change and a new launch. The slower check does not apply to Wallpaper or TRAP.

**Before the slow input fix.** On archive `797dd4e00a85` with plugin `d7b18a619662`, the build 73 REDMAGIC preview recovered both menus after the viewer restarted over Wi-Fi. Searching for `COM` found two cars and selecting ’88 Comet opened its details. With the game capped at 4 FPS, a local viewer failed to go back three times in Apps and three times in Palmshift. A tap to open Palmshift also failed. Desktop Backspace still worked in each menu.

**Input deadlines.** At 4 FPS, one game tick lasts 250 ms. The plugin and mod scripts discarded input after 200 ms. Both now allow Apps navigation, Palmshift grid, filter and search input and Palmshift Back to wait less than 350 ms. Other commands, including purchases and sales, still expire at 200 ms. An old gesture cannot carry over to another page. If setup reports older controls, [update the scripts](installer-recovery.md#local-package-checks-on-december-30-2026) along with the plugin.

**4 FPS retest.** We capped stock Vodka through `VKD3D_FRAME_RATE=4` and confirmed 250 ms frames in the window title. With the updated package and scripts, a local viewer returned home from Apps four times and from Palmshift three times. All three taps to open Palmshift worked and desktop Enter reopened Apps six times. Each of the 16 changes rejected a command addressed to the previous screen. Back took 1.82–2.27 seconds from submitting the command until the viewer received a frame for the new screen. These are timings from one deliberately slowed game on a copied profile. They exclude handset delivery and display.

**Fresh Proton prefix.** We initialized an empty Proton Experimental 11.0 prefix (20261209), then copied the private game profile, including its cache and a fresh copy of the same save. We kept the same runner, mods and graphics settings without the 4 FPS cap. The plugin reported ready on the first launch. The setup service returned the APK from the ZIP. This checks a new prefix with existing game data.

- A local viewer disconnected while touching a catalog card. The old release after reconnect returned HTTP 409. Moving the selection with desktop Right during another touch also invalidated that release. All six cards opened their matching detail pages. Search, Garage and Slots worked. Desktop Enter reopened Apps after returning home.
- The separate build 73 preview on REDMAGIC 9 Pro connected over router Wi-Fi. We used the pairing link directly. Searching for `COM` reduced 164 cars to Comet S2 and ’88 Comet. Restarting the preview restored an identical image of the two results without another pairing. Tapping ’88 Comet opened its details. Android Back returned to the list and then home.
- Desktop Enter reopened Apps while REDMAGIC was connected. Restarting the preview restored the same folder image. Tapping the unhighlighted TRAP entry opened Orders. Android Back returned home. Apps reopened with TRAP selected and Back also worked from the folder. We made no purchases or orders. The game log showed five returns to the native phone and no warning about holding 844 controls.

**Simulated account.** The installer tests replayed the local script with Windows and Unix line endings. The keyboard, card grid, garage, cancellation and a simulated purchase ran against an in-memory account. Changing the balance while a confirmation was pending canceled the action. A stale tap, a held controller button and an expired tap could not buy the car. Two confirmations queued together produced one debit. We made no live purchase or sale.

### Direct icon selection on Vodka

The default folder uses directional controls. With [Apps touch](../vodka/asi/INSTALL.md#tap-icons-in-vise-apps), tap the icon or label you want. Blank space leaves the selection alone. A keyboard or controller action takes priority. When the app list changes, lift your finger and tap the new icon. The controls inside an app depend on that app.

**Setup.** We used the installed VISE Apps 0.2.0 library (version 0.1.7, SHA-256 prefix `9b3f2e2bac99`) with VISE 1.2.2, Palmshift RT 2.0.0 and VICEHUSTLING 1.7.1 on stock Vodka 0.9.0-rc.2 under Proton. We installed plugin `1bdaf9d4fb10` from VISE archive `05e2cf114d5d` in a disposable profile and enabled Apps and TRAP touch separately.

**Local viewer.** A right arrow press changed the highlight while a touch was down. The server rejected the old release with HTTP 409 and neither app opened. A tap on Palmshift while TRAP was highlighted opened the catalog. The reverse test opened TRAP from its label. Ten more alternating launches (six icons and four labels) opened the intended app and all ten returned home. We checked the resulting pictures as well as the game log. Tapping the empty third slot before each launch had no effect. Holding desktop R or Backspace for 1.3 seconds still returned home.

**REDMAGIC over Wi-Fi.** We closed the local viewer and connected the separate build 73 preview to the same game session. ADB supplied gestures and captured the handset screen. An empty slot did nothing. With TRAP highlighted, tapping the Palmshift icon opened Banshee. Swiping down selected Itali RSX. With Palmshift highlighted, tapping the TRAP label opened Orders without activating a row. Tapping Stash switched tabs. A horizontal swipe in Apps moved the highlight without launching anything. Android Back returned home from Palmshift, TRAP and the folder.

**Default controls.** After a cold start with both integrations disabled, the local viewer moved the highlight with Right and opened TRAP. The server rejected Down and Back with HTTP 409 (`phone_app_view_only`). Desktop K selected the next row and O closed the app. In Apps, Left selected Palmshift. Down moved from Banshee to Itali RSX and Back returned home. No purchase or TRAP action was confirmed.

**Limits.** The local script replay also exercised a locked icon, a second row, a reordered list, a failed draw and a detached phone. The live runs covered two entries on one row. Other apps, physical controllers, other handsets and native Windows still need checks. The optional adapter changes only the recognized folder library. Removing the plugin restored both original scripts byte for byte.

### Holding Back in Apps

Two cold starts of stock Vodka under Proton used separate copies of the same save and identical VISE 1.2.2, VISE Apps 0.2.0 and Palmshift 2.0.0 files. We used a local video viewer with an isolated desktop keyboard. After each key release we allowed 1.5 seconds for the phone to settle. We checked the screen, the active input route and whether the next touch reopened Apps.

| Input from the folder | Home stayed open on `c16f736a9a14` | Home stayed open on `f26955bc0b37` |
| --- | ---: | ---: |
| R for 105 or 400 ms, Backspace for 105 ms, virtual B for 180 ms | 4/4 | 4/4 |
| R or Backspace for 750 ms, twice per key | 0/4 | 4/4 |
| R or Backspace for 1,300 ms, once per key | 0/2 | 2/2 |

The earlier plugin returned home and then stowed the phone on every long hold. The revised plugin consumes the end of the same physical press on the immediately following home screen. It never sends another B from that screen. In two additional checks we held each key for 1,100 ms, released it, waited 250 ms and pressed it again for 105 ms. Both second presses stowed the phone normally.

On the same revised build, five more folder exits and five Palmshift exits returned home. All 25 attempts to use a retired route were rejected. These are in-game desktop results. They do not cover a physical phone or controller.

The handset results above apply to `cc2dc60d012c`. The hold comparison used a single folder entry.

### TRAP and Palmshift on stock Vodka

We added VICEHUSTLING 1.7.1 (archive SHA-256 prefix `9edf23c8de5b`) to the same setup. Apps showed both Palmshift RT and TRAP. We used a local viewer and a separate copy of the save for each cold start.

**Opening the menu.** On plugin `f26955bc0b37`, selecting TRAP also activated its first row. VISE logged the phone's Select and the game switched dealing on. Closing TRAP with **O** left the viewer on the old picture. The revised plugin consumes the folder's Select during handoff and waits for TRAP to report a close before restoring home. A static image alone cannot close the page.

**Packaged retest.** On plugin `aa2a570e46ff` from VISE archive `8f59e229bea9`, both a 55 ms and a 180 ms remote Select opened TRAP with Start dealing still available. Neither activated a row. On both visits remote Down and Back returned HTTP 409 (`phone_app_view_only`), desktop **K** moved the highlight to Post up and **O** returned home. We reopened Apps, switched to Palmshift, moved to Itali RSX and returned home with remote Back.

With both apps installed, all ten alternating folder and catalog exits restored home and all 25 inputs sent to old screens were rejected. The ten Back checks in the table above passed again. Both deliberate second presses stowed the phone.

The default installation keeps TRAP view-only on the remote screen. Desktop controls still work. PengVIn uses a separate integration.

#### Direct touch in TRAP on Vodka

[Enable TRAP touch](../vodka/asi/INSTALL.md#trap-in-vicehustling) with the checked installer and an unmodified VICEHUSTLING 1.7.1 script. It backs up the script and adds touch only to TRAP on the in-game phone. Tap a tab to change pages. Swipe to move the highlight. **A row tap performs the action immediately**, even if a different row is highlighted. Back closes the app.

**Input during redraws.** We ran the setup above twice, starting each time with a separate save copy. A local viewer alternated Down and Up after each new picture arrived. For each move we polled for a new route and matching JPEG every 12 ms and checked the pink highlight in that image. We counted a miss if the menu stayed on the same row for 850 ms. The first adapter discarded input during header redraws. The revision below holds one press for less than 200 ms while the same menu finishes drawing. A different row, changed order or physical input cancels it.

| Extra wait after receiving the picture | First adapter | Updated adapter |
| --- | ---: | ---: |
| None | 8/10 | 30/30 |
| 60 ms | 6/10 | 30/30 |
| 120 ms | 7/10 | 30/30 |

**Packaged result.** With plugin `c3997316351b` from VISE archive `c12e2bc4efdd`, three runs in the same game session produced the expected highlight on all 90 moves. Median time from submitting the button to observing the matching local frame was 111 ms, with a 95th percentile of 150 ms. These times include polling and exclude handset display and network delay.

On seven visits remote Back returned home. We tapped Stash, swiped to the second row and toggled a switch off and on. The count went from 11 to 10 and back to 11. Three additional navigation sequences combined tab taps, swipes, desktop **K**, directional buttons and Back. Palmshift then opened, moved to Itali RSX and returned home. Removing Companion restored the original mod script byte for byte.

**REDMAGIC over Wi-Fi.** A third cold start used the same packaged plugin and touch adapter with a separate Android build 73 preview. The phone and PC used their Wi-Fi interfaces for the encrypted connection. ADB supplied gestures and captured the screen. We checked both the handset image and the game’s active input route.

- A horizontal swipe in Apps highlighted TRAP. A tap opened Orders with the first row untouched. Tapping Stash, swiping and tapping one switch twice changed the count from 11 to 10 and back. A tap returned to Orders. Desktop **K** selected Post up. Android **Back** restored home.
- We reopened TRAP and alternated ten vertical swipes. All ten moved the highlight between the first two rows as expected. Each move had its own input route. Android **Back** restored home again.
- Palmshift opened next. Swiping down moved from Banshee to Itali RSX. Android **Back** restored home. On two more folder visits we held desktop **R** and **Backspace** for 1.3 seconds each. The phone stayed open on home after each release.

**Limits.** The script replay checks stale orders, physical input priority, detached pages and one action per press. The handset test used automated gestures and a separately installed preview under the same Android build number. It did not measure touch-to-display latency or upgrade the signed app. Gamepad controls, purchases, other handsets, native Windows and other runners still need verification for this adapter.

## Phone Wallpaper on stock Vodka

The local Windows installer accepts [VISE 1.2.1](https://github.com/letilav0/VISE/releases/tag/v1.2.1) and [VISE 1.2.2](#vise-122-on-stock-vodka) on stock Vodka with the retail 1.0.2.1 x64 bundle and XInput proxy. The optional call controls check the original and patched PhoneComms files against the expected hashes for 0.9.8, 1.2.1 and 1.2.2. Run **disable-calls** before replacing VISE. Keep Bogdy on its tested 0.9.8 bundle.

With [Phone Wallpaper 1.0.0](https://github.com/CodeChrisB/PhoneWallpaperMod) alone on Vodka 0.9.0-rc.2 under Proton, **Settings → Wallpaper → Select from Camera Roll** showed **No Photos**. The isolated profile contained five GA811 and five GA411 records. The mod scans GA8 records under a Roaming AppData folder by default. This runner stores them in Local AppData.

The [packaged ASI](../vodka/asi/INSTALL.md#phone-wallpaper) supplies the game's data directory to the mod for the current process when both mod files and the title storage exist. It respects an explicit `PHONE_ROLL_DIR`. Host tests cover portable, local and custom game storage, missing files, an existing override and a different runner.

**Why the editor stayed on screen.** The mod draws a 690 × 1206 canvas while the game continues to draw Settings underneath. The previous capture logic retained the last canvas after Save on REDMAGIC and Back on Fold7. The entity render target reported the same ID with the menu open and closed. That signal could not establish when the mod finished.

The new logic matches Phone Wallpaper’s opening event to the current screen. It waits for 450 ms of continuing native frames without another canvas draw before returning control to the game. A rendering stall restarts the check. Unrelated VISE screens can remain still indefinitely. Closing the overlay discards queued button presses and waits for a new game frame.

**December 30 live checks.** We used the local packaged ASI `a5fdbd686cb7`, isolated Android build 73 previews, router Wi-Fi and no ADB tunnels. The game ran on Proton. The preview used automated taps and swipes on each physical phone.

| Check | Fold7 cover screen | REDMAGIC 9 Pro |
| --- | --- | --- |
| Settings → Wallpaper → Camera Roll | Five thumbnails, also after reopening | Same five, also after reopening |
| Back from the roll, then Back from Wallpaper | Settings returned and the next tap reopened Wallpaper | Same |
| Save from editor | First photo applied. Back from Settings showed it on the grid. | Swiped down to photo four. Saved and saw that photo on the grid. Settings had moved its highlight to Ringtone. |
| One synthetic incoming PhoneComms call after Save | Answer, End call and live video resumed | Same |

VISE recorded four native display returns and exactly two sequences of incoming, answered and hangup. Removing Companion restored the original PhoneComms file. Both preview packages were removed. All ten source photo records in the test profile and 1,008 monitored files in the real installations and saves matched their starting hashes.

**Standard installation.** Swipe to move the highlight and tap to confirm. Tapping thumbnail three while photo one was highlighted opened photo one. A swipe can move the underlying Settings highlight. For direct selection use the [optional wallpaper adapter](../vodka/asi/INSTALL.md#phone-wallpaper).

### Direct touch in Phone Wallpaper

Stock Vodka 0.9.0-rc.2, VISE 1.2.1, Phone Wallpaper 1.0.0, Companion ASI `3c33a9b65334` and Android build 73 ran over router Wi-Fi on Proton without ADB tunnels. The checked installer verifies both the original script and the adapted result. It does not bundle Phone Wallpaper. The adapter routes gestures to the script’s current page. A page change cancels the previous touch and requires a new capture before accepting another action.

| Automated action on the physical handset | Fold7 cover | REDMAGIC 9 Pro |
| --- | --- | --- |
| Tap empty sixth tile, then third photo while first is selected | Grid stayed put, then night sky opened | Same |
| Stretch, rotate clockwise and use the editor Back control | Picture changed shape and orientation, then photo three was highlighted | Same |
| Swipe down, then tap photo four while five is selected | Fourth photo opened | Same |
| Save and check Settings focus | Wallpaper stayed highlighted | Same |
| Open the roll again, Back twice, then return to the grid | Reopened and showed the saved background on the grid | Passed after the correction below |
| Answer and end one synthetic call | Live phone returned | Live phone returned |

REDMAGIC first exposed a failure to reopen after Save. Phone Wallpaper keeps the editor busy until the next page loads. The corrected adapter permits the menu to load that page. We reloaded the script in the isolated session, saved photo five and reopened the roll on REDMAGIC, then repeated the full selection and reopen sequence on Fold7. The final ZIP reproduced the tested ASI and corrected script byte for byte. Both original scripts were restored on removal.

### Cropping on the handset

With [direct touch enabled](../vodka/asi/INSTALL.md#phone-wallpaper), drag the photo to pan, use **+** and **−** or drag the 1×–8× slider. Tap the photo to hide the toolbar and tap again to restore it. Save uses Phone Wallpaper’s existing crop operation. Updating from the first adapter requires running **enable-wallpaper** again with its original backup present.

**December 30 comparison.** Automated gestures ran through the build 73 preview over router Wi-Fi without ADB tunnels on stock Vodka 0.9.0-rc.2 under Proton, VISE 1.2.1 and Phone Wallpaper 1.0.0. The first package (`ecc2f1995eea`) exposed a dark editor image. The new package (`6110364042c7`) reverses the 2.2 gamma curve on the editor photo only. The REDMAGIC retest used the same correction in a later package on VISE 1.2.2. The toolbar, original photos and Save path are unchanged.

We measured motion by matching a central patch before and after the drag on the 512 × 1024 stream. Color error is the mean absolute RGB difference on a 0–255 scale between the control-free handset viewport and the 1080 × 1888 saved JPEG, both sampled at stream size. This measures image data before physical panel display.


| Handset and photo | Measured movement | First package | Corrected package |
| --- | --- | ---: | ---: |
| Fold7 cover, photo five | 84 px left, 67 px up | 59.13 | 3.89 |
| REDMAGIC 9 Pro, photo four | 85 px right, 73 px down | 61.85 | 2.55 on [VISE 1.2.2](#vise-122-on-stock-vodka) |
| Fold7 cover repeating the photo four crop | 85 px right, 73 px down | — | 2.55 |

Both phones matched the requested drags, showed the new background on the grid and returned to live video after answering and ending a synthetic PhoneComms call. On the corrected package, the Fold7 handled another call, reopened the editor and repeated the REDMAGIC crop. Both final Fold7 JPEGs matched the original runs byte for byte. On photo five the plus and minus sequence returned the original image. The toolbar pixels below the slider matched the earlier capture.

The first attempt to retest REDMAGIC stopped at Play Protect review. Replaying the correction on a saved screenshot gave 3.06 mean error. A later [live run on REDMAGIC](#vise-122-on-stock-vodka) measured 2.55 through the full streaming path. Both VISE and the ASI changed between the two live tests.

Rust tests cover event coalescing, cancellation and the boundary between photo and toolbar. The Luau replay checks both zoom limits, hidden controls and all four normalized edges passed to Save. The installer tests cover LF and CRLF scripts, changed files and missing backups. The isolated upgrade preserved the original backup, and disabling the adapter restored the original file.

One cold launch of the corrected package stalled during VISE initialization. The last log line reported that the pause rows were ready. No Companion startup line appeared. The same plugin loaded on the next two launches. After restarting the game, the script loaded the last saved JPEG and a local stream showed the expected background on the grid. The cause of the first stall remains open.

**Remaining limits.** We did not test File Explorer, the default wallpaper list, multiple pages in game, the Fold7 inner display, third-party callers, other phone replacements or Windows outside Proton. The script replay covers a later page and ignores gutters, empty cells, stale Save commands and repeated Save while busy. This test does not qualify the full streaming and recording matrix on VISE 1.2.1.

### VISE 1.2.2 on stock Vodka

The [stock Vodka upgrade test](vise-startup.md#stock-vodka-with-vise-122) used Phone Wallpaper 1.0.0 with direct touch and the PhoneComms controls enabled. Companion ASI `6110364042c7` and the Android build 73 preview ran over router Wi-Fi without ADB port forwarding. Automated input on the Fold7 cover screen opened Settings, Wallpaper and Camera Roll, selected photo five, zoomed in and out, moved the slider and dragged the photo 84 px left and 67 px up. Those three menus, the initial editor, zoom, pan and full preview matched the seven corresponding 1.2.1 screenshots byte for byte. The 1080 × 1888 saved JPEG matched as well. Answering and ending a synthetic incoming call returned the handset to live video.

On a separate profile, REDMAGIC 9 Pro paired over router Wi-Fi with the same Android preview and final ASI `ac126df1f5c0`. No ADB forwarding was active. The preview opened the same three menus and selected photo four. Zooming in and out restored the initial viewport. After slider adjustment and a drag, the measured displacement was 85 px right and 73 px down. The saved 1080 × 1888 JPEG matched the earlier REDMAGIC file byte for byte. The phone returned to live video after answering and ending a synthetic PhoneComms call. The [color comparison](#cropping-on-the-handset) uses the same photo and gestures across versions.

## Heist Hotline and Contacts on PengVIn

**Scope.** We built [Heist Hotline 0.4.1](https://github.com/ShuShuzinhuu/heist-hotline/tree/c67ae8aedfe91000609ea2188feb3709ae74ed85) with its locked dependencies. Its 46 tests passed. Four disposable runs used the same title 1.0.2.1, PengVIn 0.3.3 at `8462b442` with local renderer patches, VISE 1.2.2-pengvin.2, Palmshift RT 2.0.0-pengvin.1 and Heist Hotline binaries. The mod logged that it was ready in all four. We kept the default story requirements.

**Baseline and regression.** Without Companion, the keyboard opened Wyman’s actions, dialed him and canceled with Back. On the Fold7 over Wi-Fi with preview 71, tapping K, B or W in All Contacts also opened the first matching contact’s actions. Dialing still required a separate tap. During the call, the handset showed “Loading”. A diagnostic run identified the extra Select sent after the game had already moved focus.

**Build 72.** We repeated the test with the packaged PengVIn mod and the separate Android preview over LAN HTTPS without ADB forwarding. K selected Kat, B selected Billy and K returned to Kat. Tapping Kenton opened his actions and Back returned to Kenton. After a horizontal swipe, tapping W twice left Wyman’s actions closed. Tapping his name and then Call showed “Wyman” and “Calling…” on the Fold7 while the game showed “Dialing…”. The handset now says “Use game controls”. Game Back canceled the call and the handset returned to standby. The mirrored red hang-up icon is read-only on this screen.

**Android build 73.** A signed emulator test found that the hint could linger after the host omitted it on the same screen. The fix refreshes the label, accessibility text and control sheet without changing input permissions. Upgrading from build 71 preserved pairing. The emulator verified that the hint appeared and cleared. Taps remained blocked throughout the read-only interval. The physical test above used build 72.

**Remaining checks.** Wyman was the last contact on the available save. Yasmani appears after *Boobie Time* and the default offer requires *That’s Where the Money Is…*. Repeat with an eligible save to verify his offer, cancellation and mission flow. No purchase or mission was tested. The letter strip is recognized by its layout. Recheck other layouts and REDMAGIC. The [stock Vodka check](#contacts-and-native-calls-on-vodka) covers the shared Contacts behavior only.

## Contacts and native calls on Vodka

**Comparison.** Two isolated gameplay sessions used the same stock Vodka 0.9.0-rc.2 executable, VISE 0.9.8, copied save and Android build 73 preview on the Fold7 cover screen. We used Proton Experimental, the packaged VISE plugin and LAN HTTPS over router Wi-Fi without ADB forwarding. The contact list came from the game. Heist Hotline was absent.

K selected Kat and B selected Billy. Tapping Kenton opened his actions. Back returned to Kenton. After a sideways swipe, two taps on W left the action sheet closed. We tapped Wyman, then Call. The handset showed “Calling…” and the game showed “Dialing…”. In both runs we sent game Back 2.7 seconds after tapping Call.

| Observation | Previous plugin | Updated plugin |
| --- | --- | --- |
| Input while dialing | Contacts and dialing shared screen ID 2. Touch remained enabled. | Dialing switched to ID 3. The phone showed **Use game controls** and touch was disabled. |
| After game Back | Returned to standby. | Returned to standby. Waking the phone opened a fresh screen. Tapping Phone opened Contacts and Back returned to the launcher. |

The VISE plugin checks the player’s phone state on the game thread. A call retires queued selections from Contacts. The native call image provides no remote Answer or Hang Up command. With the updated plugin we then loaded the [test caller](../vodka/asi/tests/phone_controls.luau.example) limited to one incoming call, using the installer’s PhoneComms adapter. Live video yielded to the standby prompt. The script logged one answer and one hang-up. The live launcher returned automatically.

**REDMAGIC call controls after Gallery.** With the build 73 preview and the stock Vodka plugin from `29d628b`, we opened a saved photo over Wi-Fi and returned to the live grid. The first test profile lacked the PhoneComms library, so the caller could not load. The unmodified library started a call that timed out without an Android prompt. With the [optional call controls](../vodka/asi/INSTALL.md#optional-android-call-controls) enabled, Android showed the prompt. The script logged one answer and one hang-up. Live video resumed automatically. This single simulated call tests the adapter.

**REDMAGIC native call.** A separate stock Vodka run used the same build 73 preview and VISE plugin without the synthetic caller. In All Contacts we tapped K, swiped the index and tapped W twice. The list stayed open until we tapped Wyman. While dialing, the app displayed **Use game controls**. The host changed screen ID 2 to 3, reported view-only input and disabled touch. Game Back canceled the call. A tap over the navigation card left the phone on standby. A tap on the wallpaper reopened the launcher on screen 7. A fresh tap opened Contacts and Android Back returned to the launcher.

**Scope.** Native call protection still needs checks on other runners. The source kit lacks the VISE script callback used for native call detection. The two Fold7 gameplay runs used copied shader caches after a cold launch was stopped during compilation. They do not establish long-term GPU stability.

## Grand Land Lord on PengVIn

**Setup.** Grand Land Lord 0.1.1-pengvin.1 came from [catalog revision 674a586](https://git.gtahub.st/pengvin-community/pengvin-community-mods/src/commit/674a586f9862bf3a91a8e19b49a81423c0321396/grand-land-lord). The two disposable profiles used title 1.0.2.1, PengVIn 0.3.3 at `8462b442` with the same renderer patches, VISE 1.2.2-pengvin.2 and Palmshift RT 2.0.0-pengvin.1. The asset archive matched the catalog checksum. VISE staged 113 stream assets. Use a separate profile for trials. Property ownership is saved by this mod. Keep its files and a save backup before changing versions.

**Keyboard baseline.** With Companion absent, Apps listed Palmshift RT and Grand Land Lord. Selecting the second tile opened Explore with Peacock Mansion first. Down and Enter opened Villa Capri. Plan showed its floor plan. Two Back presses returned to Villa Capri in the list. The Houses filter showed House Under the Palms and Yellow Bay House. Back exited to the game phone with Apps selected.

**Input checks.** Companion matches the staged app, painter, page layout and glass renderer to the original scripts and their pinned hashes. Only the staged app is adapted. The replay runs the mod's row builder, selectors and input update with simulated properties. It checks changed listings, duplicate taps, scroll, filters, Back, overlay ownership, lost targets, stalls and physical input. It also checks that taps cannot tour, buy, collect rent or approve a confirmation.

**Fold7 over Wi-Fi.** Preview 71 connected using LAN HTTPS with no ADB forwarding. Apps opened Grand Land Lord next to Palmshift RT. Villa Capri showed three rooms, 360 m² and its floor plan. Tapping the arrow restored the Plan highlight. Android Back returned to the same listing. Houses showed House Under the Palms and Yellow Bay House. Swiping scrolled to Blue Stilt House. Saved, Homes, Wallet and Explore all opened. The wallet showed zero properties and zero spent. Right on the game keyboard selected Villas. A handset tap restored All. We opened Peacock Mansion, returned to Explore and exited with Apps selected. VISE logged the close and Companion released menu input.

**Missed Back.** The first touch build revoked controls whenever UI Kit skipped a duplicate draw in the same game frame. One Android Back press missed. In the first 11 seconds of idle Explore after touch became available, the route ID advanced by 14 and status polling caught six transitions to view-only. Reusing the last completed frame across duplicate ticks reduced both counts to zero in the repeat. We sampled about every 80 ms in one run per build. This measures idle input availability. Scrolling and page transitions still change the active controls. A stalled picture expires after 450 ms.

**Limits.** Use the game controls for purchases, leases, collecting rent, visits, navigation, favorites, changes to settings and the desktop overlay. No live transaction, occupied property, tenant text, simultaneous controller hold, other language, REDMAGIC or additional runner was tested here. The temporary preview was removed. The three profiles exited cleanly and the 931 protected file hashes matched.

## Phone Maps on PengVIn

**Which build to use.** The original [Phone Maps 0.3.2](https://github.com/mavis140/phone-maps/tree/7a4327e7d69563645cc333d40ad65ba7ff3c8d7d) works with game controls. For direct touch, build the [optional adapter](../pengvin/ifruit-companion/sdk/REGISTERED.md#phone-maps-032) from the packaged SDK. The builder produces a separate folder with the modified source. It leaves the installed copy alone. Keep one copy enabled. Open the pause map for about ten seconds to load local detail before using Maps.

**Input.** A terrain tap moves the crosshair. Set Pin and Clear require a separate tap. On the next game tick, Maps checks the current waypoint, the chosen coordinates and any snapped icon again. A held game control, changed target, rotation, closed app or expired tap cancels the request. Zoom and Follow can animate without repeatedly replacing the same controls.

**Comparison.** Separate profiles used PengVIn `8462b442` with the same patched renderer, VISE 1.2.2-pengvin.2 and Palmshift RT 2.0.0-pengvin.1. With stock Maps and no Companion, the game keyboard opened Maps from overflow, moved the crosshair, placed a pin, rotated the display, cleared the pin and returned home. The SDK build passed 48 automated tests with three manual drawing checks skipped. The upstream test host passed 49 checks with the adapted library, including input bindings and rotation.

**Renderer.** PengVIn changed how it draws rotated home screens and handles home editing. The post-paint patch now preserves those controls on newer sources. All four renderer patches applied and were recognized on a second pass on `0c69f3a9`, `d99fc845`, `ea4357c8` and `8462b442`. Only the last of these was rebuilt and played for this comparison.

**Fold7 over Wi-Fi.** Android preview 71 used LAN HTTPS without ADB forwarding. Swiping to overflow revealed the Maps tile. Tapping terrain in Maps moved the crosshair with no route. Set Pin then showed left in 200 ft and 0.4 mi remaining. Companion reported left in 60.9 m and 720.1 m by road, consistent with the rounded labels. The game rotation key preserved guidance. Zoom in, zoom out and Clear worked on the rotated map. The route disappeared on the phone and in Companion. Follow returned to the player in portrait. Android Back returned to overflow with Maps selected and released touch control.

**Animation check.** In one run per revision, the touch route ID advanced by 89 across two zoom taps and 56 on Follow when every camera movement replaced the controls. With the revised adapter the increases were 3 and 2. The retest screenshots showed the map and controls instead of Loading. Status polling at about 80 ms still caught brief view-only transitions. These counts measure changes to input routing. Display latency was not measured. The preview was removed and the 931 protected file hashes matched after the runs.

**Remaining checks.** Repeat on REDMAGIC. Check moving targets, live controller contention, conflicts with other mapping apps and additional runner ports before extending the claim.

## Flatbed Bros on PengVIn

**Test setup.** Disposable profiles used the same PengVIn, VISE 1.2.2-pengvin.2, Palmshift RT 2.0.0-pengvin.1 and Flatbed Bros 2026.12.29-5.pengvin.1 from catalog revision `674a586`. Companion recognizes the exact Flatbed app script and adapts only its staged copy. The native worker and the separate notices script stay unchanged.

**Keyboard baseline.** Without Companion the Apps folder showed Flatbed Bros and Palmshift RT. The first Enter on Flatbed opened TV ads. The second launch opened Vehicles. Garages opened Port Gellhorn Station and Back returned through Garages to the home screen with Apps highlighted.

**What changed.** The first Companion test displayed Vehicles but remained view-only. Flatbed normally skips identical draws, so it never supplied the fresh picture required for touch. One requested redraw fixed that. The next run had brief input gaps and one Android Back press left the detail screen open. Changing just the depot clock reproduced the loss of input in a replay. The adapter now ignores the unused top-level clock when comparing snapshots and waits for a complete picture before accepting input.

**Fold7 over Wi-Fi.** The final local package used a separate build 71 preview over LAN HTTPS with no ADB forwarding. Tapping the Flatbed tile opened Vehicles. We opened the Dominator and returned with Android Back, switched to Garages, opened Port Gellhorn Station and used its Back arrow. One upward swipe moved the highlight from the station to Port Gellhorn Motel. The TV ads list switched from Daily Limit to Driver Safety. Its Back row returned to Vehicles. Android Back exited with Apps highlighted. After reopening with the game keyboard we repeated the Dominator and exit checks successfully.

The game reported touch ready on all 468 samples over 12 seconds on Vehicles and 312 over eight seconds on Garages. Each idle interval kept one route ID. These samples measure input availability while stationary. They do not measure latency or guarantee that every gesture will land during gameplay.

**Limits.** Some vehicle statistics show long decimals in this port. The session did not book a move, spend money, change settings or exercise delivery notifications. Verify those flows separately with a disposable save, along with REDMAGIC, more crowded folders and the separate Vodka build.

**Replay coverage.** The installed Luau script and Companion SDK ran against a simulated depot. The test checks an Enter press on the launch tick, a list of 18 garages, clipping at the footer, controller priority, a changed destination ID behind the same name, handset loss, target changes and a stalled tick. It also checks keyboard fallback when the helper is missing. It also checks that touch cannot confirm a repair, type into Rename or toggle Scooter Bros. Only state queries reached the simulated worker.

## Do Not Disturb 0.1.0

**PengVIn 0.3.3, title 1.0.2.1, VISE 1.2.2-pengvin.2 and Palmshift RT 2.0.0-pengvin.1.** The Fold7 connected to isolated profiles over Wi-Fi with LAN HTTPS and no ADB forwarding. The moon tile toggled Do Not Disturb and its red mark survived closing and reopening the phone. A swipe up on the full home grid exposed the Android tile on the next row.

A test mod placed synthetic incoming calls through PengVIn’s game call API. Times below run from the call request to the runner’s ringing callback. They include time spent waiting for the tester to disable Do Not Disturb and put away the game phone.

| Fold7 preview | Switch off | Queued while on | Caller label on standby |
| --- | ---: | ---: | --- |
| Build 70 | 0.98 s | 40.15 s | Stayed on iFruit |
| Build 71 | 1.09 s | 72.64 s | Changed to Companion QA |

The game resolved the name about 0.92 s after the initial ring snapshot. Neither held call produced a ring event or standby alert during the hold. Each rang once after release. On build 71, dismissing the named preview left the call ringing in the game. The preview is informational. Use the game to answer.

**Back after toggling.** In a separate timing check, PengVIn counted Android Back about 1.6 seconds after switching on, but the phone stayed open. Back about 5.3 seconds after switching off closed it. The same sequence using Enter and Escape without Companion produced the same two outcomes. Timing and switch direction both varied in this comparison. If the grid stays open, wait a few seconds and press Back again. We also saw one wake open a WhatUp conversation while a call was held. Closing the phone and waking it again returned to the grid. The cause is unconfirmed.

**Coverage limits.** These tests used the unmodified Do Not Disturb plugin and a separate game-only caller. They did not exercise its settings menu, story progression, lock-screen delivery, audible output, SMS or the REDMAGIC.

## ViceNet 2.3.2

**PengVIn and Fold7.** Two isolated game runs used ViceNet 2.3.2-pengvin.1, VISE 1.2.2-pengvin.2, Palmshift RT 2.0.0-pengvin.1 and a separate build 70 preview over Wi-Fi with LAN HTTPS and no ADB forwarding. A local worker used ViceNet’s phone handlers with synthetic conversations. We left the usual service launcher out of the test profiles. Both games and both workers exited cleanly.

| Check | Observed on Fold7 |
| --- | --- |
| Packaged SDK touch build | Tapping the second row marked Mission opened Marina. Tapping the draft sent no command. A message preview appeared above the thread. |
| Swipe and return | Three swipes changed the number of newer messages below the view from 0 to 1, then 4, then 1. The last acknowledgment was delayed by 265 ms. The 12-character draft stayed intact. Back returned to Marina in the list, then to Apps. |
| Palmshift open | Both the touch build and the original notification writer displayed a synthetic text above the catalog without taking focus or changing the selected car. |
| Standby | With the original writer, a second text appeared and cleared while the video viewer and game phone stayed closed. |

**What changed.** The original 2.3.2 notification body matches 2.2.40 byte for byte. The generated version label changed. Companion now accepts both exact headers and still validates the full body. In game it added one handler to the staged copy and left the original file untouched. The touch build already supplied its own handler and did not get a second one.

**Limits.** The writer comparison retained the SDK’s other Linux changes, including omission of the player’s back weapon hint. It does not establish stability of the unmodified plugin. VISE logged occasional hitches in both runs, with the longest reports around 68 and 72 ms in the Luau runtime. These runs do not isolate the cause. Live accounts, composing and sending, audible playback, longer sessions, REDMAGIC and other runners remain unverified for 2.3.2.

## FruitBridge 0.3.2

**PengVIn with VISE 1.2.2-pengvin.2 and Palmshift RT 2.0.0-pengvin.1.** Both isolated game profiles used the same runner and mod binaries. Without Companion, keyboard input opened the microphone list and the Virtual Android setup screen. Tab from the picker stowed the phone once. Reopening FruitBridge restored the launcher with Microphone selected.

**Fold7 over Wi-Fi.** A separate build 70 preview connected over LAN HTTPS without ADB forwarding. Repeated taps on Physical Android left the prompt waiting for Enter in game. It expired on its own and Back canceled it on a second attempt. Two deliberate taps on Virtual Android reached the same “Setup required” screen as the keyboard. Back returned to the launcher. We canceled the microphone prompt without changing devices, backed out to the Apps tile, opened the Palmshift catalog and returned to Apps.

**Calls and pairing.** A simulated incoming call after leaving Virtual Android showed Page Up for Answer and Page Down for Decline on the game HUD. An early test build hid FruitBridge’s shortcut table. During development, a script replay also showed that answering with a controller shortcut could launch a pending Virtual Android selection. Replays now check that the shortcut or a decline event takes priority, and that stale Select and Back events cannot act on the Wi-Fi pairing screen.

**Open checks.** The Wi-Fi connection above carried Companion traffic. We did not pair FruitBridge with a physical device, run an installed virtual device, place a call or record audio. Live provider video, large-window handoff, physical call controls, REDMAGIC and other runners still need separate checks.

## ViceGarage 0.6.0 and Boats and Pics 0.4.0

**PengVIn.** We built all three `-pengvin.1` ports from the December 30 catalog revision above. Each ships build 13 of the shared menu. All three scripts and the separate Boat Hoes delivery script were outside the previous adapter’s version checks. Both installed-source tests failed on the first provider before the update. Support now requires the exact shared body and the matching provider name, icon and splash paths. The separate delivery tile has its own script check.

**Installation matters.** Compiling the libraries and copying the scripts alone left the tile missing without Companion. VISE logged `no icon: invalid_arg` and only Palmshift appeared in Apps. Use the catalog installer or include each entry's asset mappings. After checking all three upstream archives against the catalog sizes and SHA-256 values and installing the 43 mapped files, we saw exactly three tiles in both runs. ViceGarage, Boats and Pics shared one ViceGarage tile. Boat Hoes had its own tile beside Palmshift RT.

### Game comparison on Fold7

The runs used separate copies of the same save in the same vehicle, VISE 1.2.2-pengvin.2 and Palmshift 2.0.0-pengvin.1. We verified the loaded libraries and runner hashes. We used a virtual desktop keyboard without Companion, then the packaged PengVIn plugin and a separate build 70 preview on the Fold7 cover display. The preview used router Wi-Fi and LAN HTTPS with no ADB forwarding. Android input events drove taps, swipes and Back.

| Action | Observed in both runs |
| --- | --- |
| Open ViceGarage and select Cars. Open 7th Avenue Garage and go back. | All four tabs were present. The garage contained one empty slot. Back restored the list with that garage selected. |
| Switch to Pictures, then Boats. | Pictures showed 100% and four cars. Boats showed 100% registration and fuel on. Back returned to the phone grid. |
| Reopen Apps and select Boat Hoes. | The delivery splash gave way to **My Boats** with no registered boats. Back restored the grid. |

On the Fold7 a swipe moved the selection two rows. We opened Port Gellhorn Station Garage, selected its Dominator, then cancelled **Move the Dominator** with Android Back. The car was still in its original slot. The on-screen arrow restored focus to that garage. Tapping the empty boat list did nothing. Reopening ViceGarage, pressing Q on the desktop and tapping Atlantic Court on the handset opened the right garage. Desktop Backspace restored its selection and Android Back returned to the grid.

The packaged plugin had SHA-256 `5a3e1faf59e2200af80a341171480d209a69620822d925b483d48126d10f7726`. All three sessions including the missing-artwork run exited cleanly. After removing the temporary preview, the original package inventory and all 931 protected file checksums matched.

### Boat delivery regression

Boats 0.4.0 can switch between water and trailer delivery without changing the boat or price. In a [Luau replay](../pengvin/ifruit-companion/src/vise/boat.rs) a queued tap initially ordered the changed delivery. The adapter now treats the delivery method as part of the displayed request. A queued tap and a late tap against the old screen both failed safely. A new tap survived an identical refresh and dispatched one simulated order. The [garage replay](../pengvin/ifruit-companion/tests/garage.luau) also exercises the Cars pages and swap confirmation on builds 12 and 13. Builds 10, 12 and 13 passed their applicable checks. We also replaced one provider at a time in the older three-mod set. All three combinations passed staging and individual script replays. Live election with mixed versions remains untested.

No live boat order, car transfer, swap, purchase or settings change was attempted. Test those with an appropriate disposable save. REDMAGIC and other runners still need their own checks.

## PengVIn PhoneComms calls

We used [a scripted contact](../pengvin/ifruit-companion/VISE.md#repeat-calls-in-one-session) in the running game with VISE 1.2.2-pengvin.2, The Contractor 2.0.0-beta.9.1-pengvin.4, PandaMart and Pandakea 8.0.0. Each launch used an isolated profile, a copy of the same save and one Android viewer. The build 69 preview connected to the packaged listener over HTTPS on router Wi-Fi. ADB drove Android controls and captured screens over USB on REDMAGIC 9 Pro and wireless debugging on Fold7. We used no port forwarding or reverse tunnels.

| Test | Observed on the Fold7 cover display and REDMAGIC |
| --- | --- |
| Incoming call over live iFruit | Answer followed by End produced one answer and one hangup. Decline on the next call produced one decline callback and the matching end reason. |
| Outgoing call over live iFruit | Cancel ended the first attempt. A six-second press on Cancel spanned the second connection. Releasing it left the timer running until a separate End tap. |
| Return to the game | The Android screen showed the native grid again after each of the four calls. The desktop reported a viewer and new frames each time. |
| Standby | End and Decline left the viewer off. One End needed a second tap. The final unanswered call timed out after eight seconds and showed **Missed call**. |

**Four launches, 28 calls.** Each handset completed the seven-call sequence twice. The grid returned automatically after all 16 calls that began over live video. All 12 standby calls ended on standby. Each script callback occurred once in the expected order. In the first REDMAGIC run, the desktop test driver stopped during the fourth call. The game and handset remained connected. We resumed the test on the same call and confirmed that a separate End tap restored video.

**Earlier REDMAGIC miss on build 69.** Eleven of twelve End actions worked on the first tap. In the second REDMAGIC session the fifth call stayed connected after an automated tap at the center of End. We verified the same contact and connected screen before tapping again about 16 seconds later. Only the second attempt produced a hangup callback. The first tap coincided with a change in native phone visibility. The Fold7 also accepted a tap during a similar change. A [host regression test](../pengvin/ifruit-companion/src/ws.rs) checks that a visibility cycle preserves the call ID and delivers one queued hangup. This run did not trace Android dispatch or socket delivery. The [later trace](#standby-call-timing-on-redmagic) identifies a reproducible failure without establishing the cause of that particular miss. Track this separately from the [Vodka miss](#live-call-handoff-after-upgrading).

The first Fold7 run checked the banner alone on timeout. The second Fold7 run and both REDMAGIC runs also checked the PhoneComms thread. Each contained one incoming message with the expected text and exactly one unread item. A separate Luau replay checked that disabling the follow-up still shows the missed-call banner without adding a message. With the follow-up enabled, a late Answer did not reopen the call or generate an extra banner.

These checks cover PhoneComms callbacks and the Android display. They do not establish audio quality, real job conversations, native SMS rendering, simultaneous viewers or hinge transitions during a call.

| Component | SHA-256 |
| --- | --- |
| PengVIn `8462b442ba75-13205930-ifruit-40befe5ada15` | `7a533b25edd713f04255a40d823f435c020c605627bbd69f147df48afffd0613` |
| Loaded Companion library | `33a5dcd6260b09cac7e464c1e087f8b431ad3b0a8f1bc17b34c9e21ef31616f7` |
| PhoneComms before staging | `26d9898e08c9e30b056e9644c61b832889c0a9945ea0b4e3420c76b937f1cd5a` |
| PhoneComms with the adapter | `1548f32438cdaf7f646239809cd94b8fc0f6860c6408da4178761960166194fd` |

The VISE, Contractor and preview hashes match the [shop test table](#two-phones-on-vise-122). Both previews were removed. The original iFruit package paths and the checked game, mod and save hashes matched their pre-test values.

### Standby call timing on REDMAGIC

We traced the Android button, WebSocket write, PC receipt, script input and PhoneComms callbacks on REDMAGIC 9 Pro. We used the PengVIn profile above and a temporary diagnostic plugin. Each [scripted incoming call](../pengvin/ifruit-companion/tests/phone-standby.luau) started on standby. The driver checked the test caller, tapped Answer and waited for a connected card before tapping End. On a miss it waited at least two seconds, checked the same call and tried again. The app itself never repeated a tap.

**The PC rejected four first taps that had left Android successfully.** In each case the handset was still showing the previous update of the same call. The PC received the tap 110–140 ms after the host bridge received the next update, outside the 100 ms allowance. Android received that update 14–24 ms after it sent the tap. These intervals use each device's own clock. The trace does not isolate radio power saving, router buffering or another source of delay.

Build 70 uses [empty WebSocket pings](../android/src/com/gta6/ifruit/WsClient.java) around the next expected 400 ms update. With an active call the client can send up to three pings, starting after 270 ms and spaced by at least 65 ms. A new update resets the schedule. Pings stop when the card goes away, expires or reaches the end of this short window. They do not renew a call, change a tap's revision, acknowledge driving guidance or extend the host deadline.

| Diagnostic run, in order | Calls | First taps accepted | Gaps between updates, median / p95 | Gaps over 480 ms |
| --- | ---: | ---: | ---: | ---: |
| Original timing, varied taps | 15 | 29/30 | 409 / 512 ms | 35/307 |
| Original timing, taps near renewal | 12 | 21/24 | 409 / 511 ms | 37/315 |
| Pings, taps near renewal | 12 | 24/24 | 419 / 432 ms | 2/267 |

The last two runs used the same test script and game binaries. The driver waited for a host revision change, then varied the delay before requesting an Android tap from 252 to 292 ms. USB input delivery added its own delay. Gaps measure successive call revisions received by Android, excluding the break after each transmitted action. The counts include periods waiting for a retry. These are small sequential runs on one router. The median increased by 10 ms, while long gaps and retries fell. These gaps measure update spacing. Touch-to-display latency needs a separate measurement. Additional traffic and battery impact need longer tests.

**Build 70 without diagnostic logging.** We corrected the probe timer to use the same clock as the Android call expiry check, including time asleep. We ran six more [standby calls](../pengvin/ifruit-companion/VISE.md#repeating-standby-calls) on each handset with the original packaged PengVIn plugin above. All 12 Answer and 12 End actions worked on the first tap. Each call logged exactly one answer and one hangup. Both temporary previews were removed. We verified the original package paths, game files and saves after testing.

The build 70 preview and signed APK had identical DEX and resources. Their manifests and signatures differed. The Wi-Fi checks used the separate preview package. The signed APK SHA-256 is `9e1f1724850d0c19b7e2fcd1f6be4affb79ba948eb2f3a5bb310c9f98dc97ab0`. In a disposable emulator, the signed upgrade from build 69 preserved pairing and passed the live call handoff and return checks. See the [stock Vodka retest](#build-70-live-call-retest) for the separate in-game results.

## Vodka PhoneComms banners

**Tested with Vodka 0.9.0-rc.2, VISE 0.9.8 and Android build 69.** We used two private Proton sessions and copies of the same save. The runner, VISE core, Luau plugin and PhoneComms library matched the installed files. We installed the ASI from the local ZIP. The test contact used real PhoneComms calls and texts. A separate script event supplied the optional preview.

To repeat, use a disposable profile with the same library in `scripts/lib`. Copy [the test script](../vodka/asi/tests/phone_events.luau.example) to `scripts/companion_qa.luau` in that profile only. It repeats every 20 seconds of game ticks. Wait for play to start, put iFruit away and follow the numbered stages in `vise.log`. Remove the script after the run.

| Stages | Stimulus | Observed result |
| --- | --- | --- |
| 0–2 | Silent text, visible text, silent text | Only **Open QA** appeared. Its ID and four-second deadline survived the second silent text. |
| 3–4 | Outgoing call and hang-up | No incoming banner. |
| 5–7 | Incoming call, unrelated end event, preview, matching hang-up | **Companion QA** stayed visible through the unrelated end and preview. The matching end cleared it. No call controls were advertised. |
| 8–9 | Optional preview with vibration disabled | **Preview QA** appeared and cleared. The payload kept the vibration opt-out. |

With no video viewer, two authenticated WebSocket runs delivered each change once. The visible text, incoming call and preview lasted 4.00, 4.01 and 1.25 seconds on the first run and 4.01, 4.02 and 1.25 seconds on the second. These are client-observed banner lifetimes. They do not measure input or network latency.

The Fold7 cover display and REDMAGIC 9 Pro paired simultaneously over router Wi-Fi using HTTPS. ADB handled automation over wireless debugging and USB respectively, with no forwarding or reverse tunnels. On standby, both displayed all three banners below the navigation dashboard and returned to **Tap to wake**. With the game phone open, a separate `shop:notify("Open QA")` appeared above the home screen on both phones without a route change.

**Earlier startup failure.** Both previews paired while the game loaded. They stayed on **Tap to reconnect** after play began and missed the first in-game alerts. We paused the script and tapped reconnect on REDMAGIC. Both displays opened the same native phone screen. We then put iFruit away and restarted the script for the standby checks. The [first wake retest](#first-wake-during-a-call) covers the subsequent fix.

The separate preview packages were removed. Both installed app inventories and paths matched their starting values. The live save and selected mod checksums matched before and after each session. This covers foreground banners. Call controls, timed replies, lock-screen delivery, mod-specific audio, the VISE Apps folder and other runner builds still need separate checks.

| Component | SHA-256 |
| --- | --- |
| Vodka VISE ZIP | `df3e8a793099d5498060658e6bc32e99e9b482179405318636b386fbbb147452` |
| Extracted ASI | `2b8b19c7b5c78b499f409736765d3f5105036eb58433cb8fc0cfc3781163e492` |
| PhoneComms library | `e7725e50f019aeddd12a7e5b820fd47c9dedd5f8b1b07669f1a6d265be8f0b19` |
| Build 69 preview | `aeb6ccd04b0bc7f5a526fb51041bd1ef2bfe7d72046f0b4e08c103850bf48d4f` |

### First wake during a call

The earlier pairing failure occurred when an incoming PhoneComms call overlapped the first wake. We tested the ASI above on four fresh launches of stock Vodka using copies of the same save. A local authenticated client kept a video subscription open, polled status about every 50 ms and sent one unlock 450 ms after readiness or the beginning of the later call, whichever came last. The test used a single seven-second PhoneComms ring. A successful unlock response only confirms receipt.

| Before the fix | Observed time to `phone_visible` | Fresh unlock after hang-up |
| --- | --- | --- |
| No call | 1.397 s | — |
| First unlock with 1.04 s of ringing left | Still hidden after 3 s | 0.156 s |
| First unlock with 4.45 s of ringing left | Still hidden after 3 s | 0.208 s |
| Call began 7.24 s after readiness, before first unlock | Still hidden after 3 s | 0.156 s |

In the second row's session we then closed and reopened iFruit during three more calls. All three opens worked in 1.394–1.398 s. This isolates the failure to the first opening in these trials. It does not identify which part of the game consumed the input.

**Current behavior.** Until a phone screen has been visible, the VISE plugin withholds wake readiness while PhoneComms reports an incoming call. A matching end event releases it. The ten-second expiry protects against missing events. A text can replace the card without ending the call. Clients still have to request the wake once the game accepts input. An open phone and later wakes keep their normal controls.

We ran the updated plugin with the longer overlap again. The same desktop client saw readiness return when the call ended. It sent its single unlock and observed a visible phone 1.399 s later. This is a desktop status measurement, not time to physical display.

We repeated the longer overlap with the same two build 69 previews over router Wi-Fi. Both paired during loading. The desktop observed `phone_visible` 1.86 s after the call ended. Both handsets showed the live grid without a reconnect tap. After putting iFruit away, both showed a later incoming call on standby, and the game stayed ready on the same route with no video viewer. Both previews were removed and the installed package paths matched. This verifies automatic opening after the call. Build 69 still leaves call controls and incoming caller details to the game during loading.

A separate run began the call **after** the game had signaled readiness. An early unlock received HTTP 503 (`loading`). After hang-up we waited another 1.81 s with the viewer attached. The phone stayed closed until a fresh request opened it in 1.401 s. This check covers stale requests across the readiness change.

The stock retests after the initial fix used ZIP `650380b436ea51630c24e79ea8983be22eda7109dc5391f0724369512e337223`. The ASI was `18e7a87150f7e35f3482e3392d98f51623b5eee8fd9a30fa89cf773ddcdebbdc`.

### First wake on stock Vodka and Bogdy

On experimental Bogdy, the first desktop status sample with an incoming banner still reported ready with ASI `18e7a87150f7`. The next sample 452 ms later already reported unavailable. The gap between samples leaves the duration of the stale value unknown. A regression test reproduced the problem by delivering an incoming call between game ticks and immediately checking status and unlock.

The plugin now withdraws readiness before publishing a valid incoming call if the phone has never opened. The status response checks readiness again after reading the banner. Invalid messages and outgoing calls leave it unchanged. The first-wake check stops applying once iFruit has been visible.

We tested ASI `d1d575d531f4b6090c55c1e02a2f11ef4de23bde020018519b04a57777afa124` with VISE 0.9.8, the PhoneComms library and the separate build 69 preview identified above. The final local ZIP (`8ba0277d51dbb840fb65c23878cb1c732ce703e261fa2e19634143ca0346e1f8`) contains the same ASI with updated installer diagnostics. Each row covers two launches from copies of the same save. The timings are desktop observations from the authenticated status endpoint. They exclude handset presentation time.

| Runner | Call after readiness, desktop client | Call during startup, both phones over Wi-Fi |
| --- | --- | --- |
| Stock Vodka 0.9.0-rc.2 | Fresh unlock to visible in 1.375 s | Call cleared to visible in 1.815 s |
| Experimental Bogdy VIctory AMD fac3da1a | Fresh unlock to visible in 1.338 s | Call cleared to visible in 1.756 s |

To repeat, install the plugin first. Put [the single-call script](../vodka/asi/tests/phone_wake.luau.example) in the disposable profile as `scripts/companion_qa.luau`. Use a fresh game process for each check. Remove the script when finished.

1. For the desktop run, change `startAfter` to 23. Keep a video viewer attached with the phone closed. Confirm readiness before the call. Poll status about every 10 ms until the first call banner. On both runners that response had `game_hooked=false`. An immediate unlock returned HTTP 503 (`loading`). Neither replayed it within 1.8 s after hang-up. A fresh unlock opened the phone. Locking it hid it again.
2. For the Wi-Fi run, leave `startAfter` at 14 and connect during loading. Check that the incoming call precedes readiness. Wait for the seven-second call to end without touching reconnect. Both phones displayed the live grid automatically. The Fold7 cover display and REDMAGIC 9 Pro used HTTPS over router Wi-Fi. ADB handled test setup and observation without forwarding or reverse tunnels.

On Bogdy, both handsets also showed **Open QA** over the live grid. After stowing the phone we repeated the banner sequence above. The text, incoming call and preview stayed in desktop status for 4.02, 4.01 and 1.29 s. Both screens showed the matching banners. The route stayed fixed without a video viewer. Both temporary previews were removed. We verified the original app paths and the checksums of the live saves and selected mods.

A [separate launch stalled before any confirmed plugin load](vise-startup.md#what-happened-on-bogdy). Bogdy remains experimental. These synthetic contacts do not qualify individual phone mods or in-app call controls.

### Android call controls on VISE

The [optional adapter](../vodka/asi/INSTALL.md#optional-android-call-controls) supports mods that import the recognized shared library on VISE 0.9.8. The installer accepts the same source with LF or CRLF endings. Only **enable-calls** changes the library. The regular install and a stock library retain passive banners. Close the game before changing the library and disable the adapter before a VISE upgrade.

VISE gives each mod its own script environment. The adapter runs inside the owning script. A press carries the current call and phase. The game thread checks the owner again before acting. Normal game keys take priority. A delayed press, conflicting owners or loss of focus can discard the action. Check the call screen before tapping again.

**Taps during a call update.** PhoneComms normally refreshes the same call every 400 ms. If a tap refers to the immediately preceding update, the PC must receive it within 100 ms of the refresh. Earlier builds checked that deadline again when the game thread ran. A tap arriving 88 ms after a refresh could be lost if the game handled it at 140 ms. The [host queue](../pengvin/ifruit-companion/src/vise/standby.rs) now reports when the tap arrived. The [call script](../pengvin/ifruit-companion/src/vise/phone_controls.luau) checks that offset and allows up to 250 ms for delivery. It still rejects another refresh, a changed phase or a different owner. A final check at the input poll gives local controls priority. The [text offer update](#replies-during-a-request-refresh) followed separately.

**Desktop checks.** We ran separate private Proton profiles of stock Vodka 0.9.0-rc.2 and experimental Bogdy VIctory AMD fac3da1a. Both used ASI `62078857044603aeec1242ccae218946d7309448d67d4679b11f957347347dc9`. An authenticated WebSocket client stayed on standby without first opening the phone. In the initial implementation the call rang in the game and timed out before the client saw controls. The corrected build keeps ordinary wake blocked during a first call and checks gameplay and focus independently for scoped input.

To reproduce, start with a disposable copy and enable controls. After the game becomes playable, copy [the four-call script](../vodka/asi/tests/phone_controls.luau.example) to `scripts/companion_qa.luau`. Check the following outcomes in `vise.log` under `CALL_QA`. Remove the script after the last call.

| Call | Expected action and game result |
| --- | --- |
| 1. Incoming | Answer, see the connected timer advance, then end. The script reports `answered` and `hangup`. |
| 2. Incoming | Decline. The mod receives one decline callback and its hang-up reason is `decline`. |
| 3. Outgoing | Cancel before connection. The script reports `cancel`. |
| 4. Outgoing | Wait for connection and end. The script reports `hangup`. |

Both runners produced this sequence. On the desktop we also sent the old Decline after the first call connected and the old Cancel after the fourth connected. Both calls stayed connected until we sent a fresh End call.

**Both phones over Wi-Fi.** We paired the build 69 previews above with HTTPS over the router. ADB drove the Android UI and captured the screens without port forwarding or reverse tunnels. On each runner we put the phone away and ran the four calls twice. REDMAGIC answered and Fold7 ended that call. Fold7 declined the next one. REDMAGIC cancelled the outgoing attempt and ended the connected outgoing call. We swapped roles for the second cycle. Each runner logged the expected 20 events across eight calls. Both phones showed the correct controls. Desktop polling observed no video viewer during these standby calls.

**Returning to the live phone.** On stock Vodka we also opened a single mirror, placed one incoming call and checked that video yielded to the call card. Fold7 answered, ended and returned to the grid. On REDMAGIC the first End call tap did not end the call. The test script ended it after its 15-second limit and video returned. Count that as a missed tap. REDMAGIC passed the next four attempts. In the final three repeats a script listener recorded both Answer and Hang Up and the host saw the viewer return. The first miss remains unexplained. Check whether the timer stops before assuming a tap succeeded.

One stock launch [stalled during VISE startup](vise-startup.md#when-startup-stops-during-phone-setup) before loading the plugin. The retry reached gameplay. The temporary previews were removed and the installed package paths and checked live saves matched. These tests cover a synthetic contact on REDMAGIC 9 Pro and the Fold7 cover screen. They do not establish caller media, timed replies, concurrent calls, every mod or native Windows compatibility.

### Live call handoff after upgrading

We upgraded private copies of both profiles from the preceding adapter. The ZIP (`c3c79c9770acf5ffb819354352da3134884e90025920505c2ae59c8edadf5865`) contains ASI `7a3347c6555186da49bd204c90895e20fb6235814f71b8009ff17a3a6118c597`. Both copies retained the original VISE 0.9.8 library in the installer backup. We paired one build 69 preview at a time over router Wi-Fi with HTTPS. ADB automated taps over USB on REDMAGIC and wireless debugging on Fold7, without tunnels.

For each attempt, open the live grid and run just the first incoming call in [the script](../vodka/asi/tests/phone_controls.luau.example) by changing `index >= 4` to `index >= 1`. Observe `ifruit:call_input_v1` in the disposable test script. Verify that the viewer yields to the call, then tap **Answer** and **End call**. Require one event per tap, the matching script callbacks, no watchdog and an automatic return to the live grid.

| Runner | REDMAGIC 9 Pro | Fold7 cover display |
| --- | --- | --- |
| Stock Vodka 0.9.0-rc.2 | 2 of 3 passed. First End call missed. | 2 of 2 passed |
| Experimental Bogdy VIctory AMD fac3da1a | 2 of 2 passed | 2 of 2 passed |

**Open issue on stock Vodka.** REDMAGIC showed **End call** and the test sent the tap. The script saw Answer but no Hang Up event. The watchdog ended the call after 15 seconds. The two repeats passed. This reproduces the symptom from the earlier build. The log cannot distinguish an Android send failure from a rejection or loss before script delivery. The next check needs timestamps at the Android click, socket write, host receipt and game dispatch. Keep the call ID private and record only timing and disposition.

**Timing check.** With video stowed, an authenticated desktop client retained the preceding revision on each runner. For each Answer and Hang Up it waited 135 ms after seeing a renewal before sending the old revision. The call stayed in the same phase. At the next renewal it repeated with the immediately preceding revision after 70 ms on the first call and 84 ms on the second. Host receipt offsets were 73–86 ms. All four timely actions on each runner reached the script once. None of the four late attempts per runner reached it. Four successful REDMAGIC taps also exercised this path at 1, 2, 23 and 39 ms. These offsets measure time since a call refresh, not touch latency.

We removed both previews and verified the original package paths and checksums for the monitored saves and mods. The new PengVIn adapter passed local script replay. Its live behavior with this change still needs a separate game run.

### Tracing calls and returning to video

We traced REDMAGIC on two fresh stock Vodka launches with temporary diagnostic copies of the app and plugin. Both used the same incoming call script and router Wi-Fi. The Android trace recorded dispatch, click and socket write. The desktop recorded receipt, validation, game tick and script delivery. The traces excluded caller names, call IDs, message content and credentials.

All 21 answers and 21 hang-ups reached the script once. Android logged 0–3 ms from click handling to completion of the socket write. The PC measured 0–22 ms from receipt to the game tick. These intervals use separate clocks and exclude network transit, physical contact and display latency. Eleven actions used the preceding revision. In the last five trials of the first launch, the test waited an extra 60 ms before pressing End call to vary the timing.

One of the first eleven calls ended correctly but left Android on standby. The game still showed iFruit. Tapping the wallpaper brought the mirror back. The second launch logged the checks for resuming video. All ten calls returned automatically. The earlier missed End call did not recur in these traces. A missing tap and a missed video return have different symptoms and need separate counts.

We found a race in the Vodka runtime. It released the lock between changing call ownership and retiring the old screen. A status reader could see the end of a call with the wrong screen number. The [new transition](../pengvin/ifruit-companion/src/server.rs) keeps the lock through both changes. A regression test checks the lock at the exact point the old capture is invalidated and verifies a single screen change even when multiple conditions change together. The traces do not establish that this race caused the missed return.

**Packaged retest.** We removed the diagnostics and repeated the single-call procedure above over router Wi-Fi with the ordinary build 69 previews. Both profiles used the same VISE ZIP (`c7f32e010817ebb2711705699381a4134c3ac47f5dd97be85ba362b42bd7a34a`) and ASI (`afc6e7c7f17638310683306c260b858b26f4f82db2e6870746abb8b2d3eb4148`). Each runner started fresh with REDMAGIC first. We then stowed the phone, disconnected that preview and paired the Fold7 cover display.

| Runner | REDMAGIC 9 Pro | Fold7 | End call on the preceding revision |
| --- | --- | --- | --- |
| Stock Vodka 0.9.0-rc.2 | 3 of 3 | 2 of 2 | 76 ms after renewal |
| Experimental Bogdy VIctory AMD fac3da1a | 3 of 3 | 2 of 2 | 76, 51 and 22 ms after renewal |

Each call produced one Answer and one Hang Up, the matching script callbacks and an automatic return to the grid. The test logged no watchdog or duplicate event. These are synthetic calls, with one fresh launch per runner. The earlier missed tap remains open. If the timer keeps running, end the call in the game. If the call has ended and the game still shows iFruit, tap the wallpaper to resume the mirror.

### Build 70 live call retest

We repeated the [single incoming call](#live-call-handoff-after-upgrading) over router Wi-Fi using HTTPS with the [build 70 preview](#standby-call-timing-on-redmagic) (SHA-256 `de6d479fdd254655d8c05fb42a2da96a977bc3ef10df427841f3323c124ddd5e`). ADB drove taps over USB on REDMAGIC and wireless debugging on Fold7. No ports were forwarded. The local [VISE package](../vodka/asi/INSTALL.md) had ZIP SHA-256 `d59fbed2b6d2f0aaba8cbb4103d68fd16ca12012c7e72ea97b66f07717ac4c53` and ASI SHA-256 `b9dda993b4a1be5a364b475f1640bb65bcd8e7a2b59d0ce0717df2dd767ea16b`.

We used disposable profiles with VISE 0.9.8, optional call controls, copied saves and warm shader caches. We stopped the first cold stock launch during shader compilation, before placing a call. Each measured run started with REDMAGIC and then switched to Fold7. Each phone received four calls while the live grid was open.

| Runner | Phone | Answer on first tap | End on first tap | Automatic video return |
| --- | --- | ---: | ---: | ---: |
| Stock Vodka 0.9.0-rc.2 | REDMAGIC 9 Pro | 4/4 | 4/4 | 4/4 |
| Stock Vodka 0.9.0-rc.2 | Fold7 | 4/4 | 4/4 | 4/4 |
| Experimental Bogdy VIctory AMD fac3da1a | REDMAGIC 9 Pro | 4/4 | 4/4 | 4/4 |
| Experimental Bogdy VIctory AMD fac3da1a | Fold7 | 4/4 | 4/4 | 4/4 |

On stock Vodka, two REDMAGIC End taps reached the host 16 and 8 ms after a renewal. On Bogdy, one REDMAGIC End tap arrived 27 ms after renewal and one Answer tap arrived 7 ms after renewal. All four were inside the existing 100 ms limit. We verified one input event and one corresponding callback per action, checked the live viewer after each hang-up and inspected the grid at the end of each group.

Both temporary previews were removed. The original Android package paths and 928 checksums covering game, mod and save files matched the initial inventory. The VISE plugin and PengVIn library in the local release packages each embedded the signed build 70 APK.

These short runs with a synthetic contact cannot establish the cause of the earlier miss or reliability across other networks and mod conversations.

## PandaMart and Pandakea 8.0.0

The [packaged SDK](../pengvin/ifruit-companion/sdk/README.md#pandamart-and-pandakea) builds a separate copy of either release from pinned catalog objects. Use `--version 8.0.0` for the new shops. The default stays at 7.0.1 for existing build commands. The stock mod and the touch build have the same mod ID. Use one per profile.

### Build checks

| Version | Renderer tests | Shop and input tests | VISE launch and ownership tests | Catalog images |
| --- | ---: | ---: | ---: | ---: |
| 7.0.1 | 13 | 56 | 19 | 233 |
| 8.0.0 | 15 | 73 | 19 | 272 |

Both builds ran offline from the SDK extracted from the local release archive. The shared patch reproduced the previous 7.0.1 Rust sources before the Back fix. Both versions now test that Back follows the same item after a reorder and returns to categories if the item disappears. The 8.0.0 package retained the original settings, notices and licenses, including the VISE license. All 272 generated images matched the installed 8.0.0 catalog byte for byte.

The 8.0.0 plot tests check that a Buy tap only highlights the row, the on-screen Back row exits without payment, and Select cannot use a missing, differently priced or substituted offer. The shop still measures how long the game phone has shown the price before permitting payment. Those are automated checks.

### PengVIn game comparison

We used isolated copies of the same save, VISE 1.2.1-pengvin.1, The Contractor 2.0.0-beta.9.1-pengvin.4 and the local PengVIn package. The viewer used loopback MJPEG. Companion reported pre-paint frames only on this runner.

- **Installed 8.0.0 copied into the test profile.** Both shops registered in Apps alongside The Contractor. VISE confirmed each shop opened. The mirrored image stayed on the game phone grid. The viewer was marked view-only, and Down returned HTTP 409 in both shops. Keyboard Escape released each shop.
- **First touch build.** PandaMart showed 81 cars. Tapping Buy highlighted the action and asked for Select. An old Select and touch both returned HTTP 409. Back left the balance at $19,274. A swipe moved the highlight from row two to row six and Sort put the $1,650 Asterope GZ first by price. Services opened the private office. In Pandakea, page two opened Study, then Corner desk #047 at $329. Back returned through the collection and departments to the phone. After both shops closed, Down moved The Contractor from Story Mode to Contracts.
- **Back after a catalog refresh.** In the first touch build we opened `asterope2` before the display names arrived. The shop resorted the list and Back highlighted ’32 Hustler. The shared patch now finds the same item by ID when handling Back from the handset.
- **Updated touch build.** The same $1,650 vehicle moved from row 2 to row 30 of 81. The open detail page still showed the original internal name. Back highlighted Asterope GZ at row 30 and reopening the car showed the new name and matching price. Pandakea again opened the $329 desk and returned to the grid. All eight pairs of stale Select and touch requests were rejected.

All three sessions exited normally. Save and mod checksums matched immediately before and after each test. VISE changed to 1.2.2-pengvin.2 on the host between sessions. We kept the isolated test copies at 1.2.1-pengvin.1 throughout. During the first touch run the test client tried to capture a frame before it arrived. A subsequent tap opened the in-game Camera from the grid. We closed Camera without taking a photo and verified the grid before opening Apps on the last run.

**Open checks** include the stock renderer helper, completed purchases, building plots, furniture placement and ports on other runners. Only 8.0.0 ran in game here.

The comparison used the same PengVIn executable and Companion library throughout. The SHA-256 digests below identify the local builds.

| Component | SHA-256 |
| --- | --- |
| PengVIn | `2573eecd884db3263912d60eb192463bad6bcfc4c2df4e219c8bea07a3891f09` |
| Companion library | `d241e8e067fa90aa9c77d3eaccb41c1d314bd1443dd42cf892a1ab8f7cb24a27` |
| Stock PandaMart | `6aeb3ea81ac23ce045a928b3ae1d14950cf97a8f7ac49f4d6284b3988b64caa3` |
| First touch library | `b11b9d75836bb8b3bdf1fbf3007f3e56bbb92d7e4ec0c2a87168ec99c93bc4a4` |
| First local archive | `37936d1dadb162b8d0a9188bd798229d7edb0487e3bccd5a863669a1ae49c12f` |
| Updated touch library | `6af0fb7bd9c23c7ff8b288fe04f0c1fb28a08574a657030558f05d8cc7a98051` |
| Updated local archive | `545dfe9079e06ce77dd65c09a0175207ac7961102483bd0a44e91c63f56b1b34` |

### Two phones on VISE 1.2.2

We used a private PengVIn profile with VISE 1.2.2-pengvin.2, The Contractor 2.0.0-beta.9.1-pengvin.4 and the updated touch library above. Both phones paired with the packaged Android HTTPS listener over router Wi-Fi. ADB automated Android input and screen capture, over USB for REDMAGIC and wireless debugging for Fold7. No ADB ports were forwarded or reversed. The Fold7 used its cover display.

The temporary APK used build 69 sources and resources with a separate package name and test signature. We checked its installed hash on each handset. Both previews were removed after the run and the installed iFruit package lists and paths matched their starting values.

| In-game action | Visible result |
| --- | --- |
| REDMAGIC opened the second car before names loaded and tapped Cars after the refresh. | Back highlighted Asterope GZ at 30 of 81. Fold7 joined on that row and reopened it. Both displayed the same $1,650 car. |
| Fold7 opened Pandakea. REDMAGIC changed pages. Fold7 tapped Study and REDMAGIC opened the corner desk. | Both showed #047 at $329. Back to collection highlighted that desk. Departments restored Study on page 2 of 16. The balance stayed at $19,274. |
| REDMAGIC opened The Contractor. Fold7 swiped up 15% of its screen height. | Both showed Record, two rows below Story Mode. A 5% downward swipe on each phone stayed put. An 8% downward swipe on REDMAGIC moved to Contracts and another on Fold7 moved to Story Mode. These match the [6.7% row step](../pengvin/ifruit-companion/src/vise/session.rs) measured against the displayed frame. Android Back on Fold7 returned both to the phone grid. |
| We force-stopped the REDMAGIC preview. Fold7 reopened PandaMart and sorted Cars by price. | REDMAGIC reconnected without pairing again and showed the live price order. It opened the first listing. Both showed Asterope GZ at $1,650. Android Back on REDMAGIC returned through the list and categories to the phone grid. |

The VISE adapter suite passed 80 regular tests and four additional tests with local mod files. The latter included Luau replays of the folder and PhoneComms. See the [separate call tests](#pengvin-phonecomms-calls). The shop runs did not check audio, job actions, hinge changes or payment confirmation.

| Component | SHA-256 |
| --- | --- |
| VISE 1.2.2-pengvin.2 | `042c57d2d93fa04f385693afac09df82e7796bec50039706cc0b2585c278b57f` |
| The Contractor | `cbf32c203c5af4b5d5eebce1f6fb3a0322a6b6426d193f129faee949d435af7a` |
| Build 69 preview | `aeb6ccd04b0bc7f5a526fb51041bd1ef2bfe7d72046f0b4e08c103850bf48d4f` |

### Live vehicle name refresh

In the Wi-Fi test the first car detail page still read `asterope2`, listing 2 of 81, after the game resolved the vehicle names. The shop refreshed its text menu but missed the open phone detail. The shared SDK patch now schedules a repaint on the phone input thread when a catalog name changes while an item is open. The item key and highlighted action stay intact. A name change alone does not resort an open list under the player's finger.

The new SDK extracted from the local package passed 13 renderer, 57 shop and input, and 19 VISE checks on 7.0.1. The corresponding counts were 15, 74 and 19 on 8.0.0. The additional shop test checks that the refresh leaves the action in place and skips a list. All 272 catalog images for 8.0.0 still matched stock.

We tested 8.0.0 in two fresh PengVIn sessions using VISE 1.2.2-pengvin.2 and loopback MJPEG. Both used the same private save and companion library as the Wi-Fi test. In the first run the viewer process stopped partway through the check. The game stayed open. After reconnecting, the detail showed Asterope GZ at row 30 and its decoded pixels matched the reopened listing. We repeated the check to isolate the refresh from the reconnect.

On the uninterrupted run, the open detail changed from `asterope2` at 2 of 81 to Asterope GZ at 30 of 81 without any input. The price stayed at $1,650. The input route advanced from 10 to 11. Select and touch using route 10 each received HTTP 409 with `stale_route`. Back on the current route highlighted Asterope GZ at row 30. The balance was still $19,274. The physical Wi-Fi run above predates this automatic title update.

| Component | SHA-256 |
| --- | --- |
| 8.0.0 with automatic title refresh | `890711518f6ace557a6afe76f9e9fe57ad3e49065a9ba49a5d8a63eee3e11ee1` |
| Local PengVIn archive with the revised SDK | `66d8e40287d3e62f7a97f23b79d57fababd1958ec08dc59fdc362749cc5c1c22` |

## The Contractor on two phones

**PengVIn with build 70.** We ran The Contractor 2.0.0-beta.9.1-pengvin.4 and VISE 1.2.2-pengvin.2 alongside the [PandaMart and Pandakea touch build](#two-phones-on-vise-122). The VISE and Contractor hashes match that table. REDMAGIC 9 Pro and the Fold7 cover display shared one game over router Wi-Fi with HTTPS. ADB drove the [separate Android previews](#build-70-live-call-retest) over USB and wireless debugging respectively, without port forwarding. The packaged PengVIn library had SHA-256 `7092b58ed715944f17d54476ef266e9d68fee28b5d05d88ee7ff456f0851c973`.

**Use a disposable profile and a save copy.** Aborting a job records a failure. Test controls before taking a job. Check each result on the mirror, in the VISE log and in the disposable profile's Contractor data.

| Action | Observed result |
| --- | --- |
| Open **More → Controls → Open App / Key** on REDMAGIC. Wait for **Press it now** and use Android Back. | Android showed **Back to cancel**. The prompt cleared, **Nothing changed** appeared and the key stayed Q. |
| Start **Open App / Pad** on Fold7. Tap another row on REDMAGIC, then use Back on Fold7. | Both screens stayed on the pending assignment until Back. The controller button stayed LB. Neither cancellation created a Contractor key override. |
| Select the keyboard row on REDMAGIC and send K through the isolated desktop keyboard. Select it again on Fold7 and cancel. | The mod saved K. Cancelling preserved the saved file byte for byte. |
| Assign Q again. Press Android Back during the desktop key hold. | The mirror was temporarily view-only. Android opened its controls and the game kept Q. Another Back dismissed the controls. The log contained exactly two saved changes, K and Q. |
| Open **Story Mode** on REDMAGIC and **The Courier** on Fold7. Tap the displayed **Back** row on REDMAGIC. Reopen the file. | Both screens showed the same confirmation. Back returned to the highlighted chapter without starting a job. Reopening showed a different target. The host rejected both Select and touch from the previous confirmation with HTTP 409. |
| Tap **Accept Contract** on Fold7. Wait for the active file. Use **Locate Target** on REDMAGIC. | VISE logged one acceptance. Both screens displayed the same job and updated directions. REDMAGIC also showed the introductory message. |
| Tap **Abort Contract** on REDMAGIC. Reopen the file list and try a locked chapter on both devices. | Both mirrors returned to the grid with the failure banner. The copied profile recorded one failure and zero earnings. The locked chapter showed its unlock requirement and no new offer. |

The [Luau replay](../pengvin/ifruit-companion/tests/contractor.luau) uses the installed mod's row layouts for regular and story offers, acceptance and the active job. It checks both a queued and a late Close tap when the second row changes to Abort. Run it from `pengvin/ifruit-companion` with the [local adapter fixtures](../pengvin/ifruit-companion/VISE.md) available.

```sh
IFRUIT_LUAU=/path/to/luau IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_adapters_and_unknown_revision_fallback -- --ignored --nocapture
```

This was one on-foot session with a virtual desktop keyboard, game audio muted and no physical gamepad input. Successful job completion, payouts and physical gamepad priority still need live checks. Both previews were removed, the game exited cleanly and all 928 protected file checksums matched.

### In-car controls and idle redraws

We compared four isolated PengVIn runs starting from copies of the same save in the same vehicle. Each used the VISE and Contractor versions above with stock PandaMart and Pandakea 8.0.0 (PandaMart library SHA-256 `6aeb3ea81ac23ce045a928b3ae1d14950cf97a8f7ac49f4d6284b3988b64caa3`). The previous plugin and first candidate used both build 70 Android previews over Wi-Fi as in the on-foot test. The previous PengVIn library matched that test. The first candidate had SHA-256 `b5f8c9b458b10610fc604c73afb41af591b75e271945bd03a0fcdf9be511bfc1`.

Up opened the phone grid and Q opened The Contractor's in-car list. Down highlighted **Contracts**. We sent W for 1.35 seconds, then Space for 1.7 seconds. Enter opened the list with **Hits** selected and Backspace returned to **Contracts**. We then sent S for one second and W for 0.72 seconds. A read-only VISE script sampled the player's speed and phone state in the vehicle at roughly 100 ms intervals. Each cell shows samples with the phone open / total samples and the highest speed reading in that window.

| PengVIn session | W then Space | S then W |
| --- | --- | --- |
| Without Companion | 45/45, 10.346 | 35/35, 5.048 |
| Previous plugin | 46/46, 10.290 | 33/33, 4.824 |
| First candidate, both phones | 47/47, 10.302 | 33/33, 4.817 |
| Rebuilt package, Fold7 | 46/46, 10.274 | 32/32, 4.738 |

These checks establish that the vehicle moved while the phone stayed open. The mod suppresses vehicle exit and handbrake inputs while its list is open. The readings do not measure braking, steering or performance.

**Why labels disappeared.** Every 900 ticks the mod redraws the screen to restore missing pixels. A band background and its text could land in different batches. We saw incomplete labels on both Android mirrors. With **Contracts** highlighted and no input, a local MJPEG observer captured three recurrences on the previous plugin. From the first incomplete image to the return of the original JPEG, they lasted 448, 340 and 360 ms. The menu route stayed the same. These intervals measure the outgoing stream, not handset display latency.

**Updated behavior.** On an unchanged, fully painted page, the [PengVIn adapter](../pengvin/ifruit-companion/src/vise/contractor_repaint.luau) now redraws horizontal strips in the original layer order. Each strip includes its background and text within the mod's 320-rectangle budget. A new page can interrupt the repair. The mod's usual batching still applies to initial loads, page changes and layouts that cannot fit even one row within that budget.

On the first candidate with both phones connected, all 106 JPEGs received during an 83-second observation were byte-identical and showed the complete list. The [replay](../pengvin/ifruit-companion/tests/contractor.luau) separately forced periodic repairs on a small layered picture. It reproduced a cleared row before the fix and now checks every intermediate frame, recovery after deliberate pixel loss, skipped frames, an overfull row and a new composition mid-repair.

In both two-phone runs, a REDMAGIC tap on **Contracts** during S opened the list with **Hits** selected. Android Back on Fold7 during W restored **Contracts**. We checked the speed before and after each command and the resulting menu on each device.

**Rebuilt package.** After Rust formatting changed the binary, two packaging runs produced identical artifacts. The PengVIn library had SHA-256 `acc9110b935601ed4846613d426712786f887a4dc0611770d85b2fba7b13a743`. On Fold7 alone we repeated the 83-second check. All 106 JPEGs matched the complete image from the first candidate byte for byte. Both touch during S and Android Back during W worked on Fold7. The REDMAGIC preview install was cancelled while Play Protect review was pending. That handset still needs a repeat with this exact package.

In all four runs E left the player in the vehicle and Backspace from the home page returned to the phone grid. All four games exited cleanly, both devices matched their original iFruit package inventories and all 931 protected file checksums matched. These are PengVIn results for one menu and vehicle. They do not establish parity on Vodka or with other mods.

## PengVIn Search on build 73

We used the Linux archive `ee8160fd88ef` with the local PengVIn unstable build `d0ee89f12dca-f6fc5f24-ifruit-40befe5ada15` and the iFruit renderer. The executable SHA-256 began with `f89f3c62dfa8`. We checked the loaded Companion library (`dd885cf8d0e0`), VISE 1.2.2-pengvin.2, Palmshift 2.0.0-pengvin.1 and VICEHUSTLING 1.7.1-pengvin.1. The mods and save were private copies.

On a REDMAGIC 9 Pro over Wi-Fi, the separate build 73 preview opened **Apps → Palmshift RT → Filters → Search**. Tapping C, O and M narrowed 164 cars to Comet S2 and ’88 Comet. We restarted the preview. The same catalog returned without another pairing and the two screenshots matched byte for byte. Tapping ’88 Comet opened its details. Android Back returned to the catalog and then home. Desktop Enter reopened Apps. Tapping TRAP opened Orders and Android Back returned home. We placed no orders and bought no cars.

**Without the renderer helper.** We repeated the same steps on the matching unmodified PengVIn unstable build `d0ee89f12dca-f6fc5f24` (executable SHA-256 prefix `88c794277bbf`). We verified that all four loaded mod libraries matched the previous run. The two cars returned after reconnect, the unselected ’88 Comet opened and TRAP returned to the native grid. Across 17 REDMAGIC screenshots, the RGB pixels in rows 360 through 2109 matched the corresponding screenshots from the renderer-enabled session. The comparison excludes the status area and the bottom edge. It covers these VISE pages only. Apps that rely on the renderer to capture a later drawing pass still need the helper.

The [long recording on the unmodified build](long-recording.md#four-minutes-without-the-renderer-helper) had pauses. Check the [renderer instructions](../pengvin/ifruit-companion/README.md#pengvin-renderer-patch) before comparing Camera Pro on your setup. The desktop keyboard and call tests below used earlier packages.

**Android tile.** After the recording, we woke the phone and tapped Android on the grid. The desktop showed **Ready to share**. Pressing Enter in the game produced a QR code that decoded to a pairing link for the expected HTTPS listener. While it was displayed, REDMAGIC stayed on **Use the in-game phone**. Its screenshots before and during the code matched byte for byte. The plugin reported view-only mode. Desktop Backspace restored the phone grid, and a tap reopened Apps with TRAP still selected. We used the preview’s direct pairing link to connect initially. This checks the in-game code and handoff only. We did not scan with the handset camera or share the Android screen.

**Updated helper.** We repeated Search, reconnect, ’88 Comet and TRAP twice on [the rebuilt renderer](camera-readback.md#current-pengvin-helper-on-build-73) with the same libraries. With camera buffer reuse disabled, all 17 central screenshot regions matched. With reuse enabled, 16 matched on the first check. The first TRAP screenshot lacked part of the player summary. A later screenshot matched without another tap. The delay between samples does not measure how long the row took to fill in.

## Palmshift Search with TRAP installed

**PengVIn.** We loaded Palmshift 2.0.0-pengvin.1 and VICEHUSTLING 1.7.1-pengvin.1 together with VISE 1.2.2-pengvin.2. Each run started in the same vehicle from a new copy of the same save. We checked the loaded libraries and the two entries in the Apps folder. The first four sessions used a virtual desktop keyboard and a local viewer on the packaged plugin's Unix socket. The [Fold7 session](#fold7-search-and-message-previews) followed separately.

| Component | SHA-256 of loaded library |
| --- | --- |
| Palmshift | `f4109c562bca02f9867b12e0abe489d8d22dee97b5d2b619d10afc53a1e7bd4b` |
| VICEHUSTLING | `bac88b3ff828ef7ab05d309b39d34aa7d0ac2e8ae5e5915d5f85b3c8f2e16b19` |
| Previous Companion | `acc9110b935601ed4846613d426712786f887a4dc0611770d85b2fba7b13a743` |

**Without Companion**, we opened **Apps → Palmshift RT → Filters → Search**. Enter sometimes left us on the same screen. After entering `COMET` we saw two matching vehicles. Backspace removed one letter and typing T restored it. Closing Palmshift restored the grid, but Enter, arrow keys and Backspace stopped navigating it. VICEHUSTLING logged that it was holding 844 controls. Its plugin treats a read of virtual key `0xDB` as a request to keep driving while suppressing other game inputs. Palmshift normally polls that key for its on-screen keyboard.

**With the previous plugin**, the shared-key adapter avoided that poll. Typing `COMET` opened the game map and switched to Brief. In a diagnostic run we entered `COMET` through the mirror, verified two matches, and tried a stale replacement. The host rejected the stale edit and kept the query. Pressing M on the desktop then both appended M in Search and opened the game map. That diagnostic build sent an editor event but its receiver expected a raw string. VISE sends a JSON string.

**Corrected package.** The staged adapter now reports when it draws Search on Palmshift's own surface. On each such tick, the focused, interactive game phone keeps A–Z, 0–9, Space and Minus for text entry. The report carries no keys or query. The protection expires without renewal and does not depend on a viewer. The [Luau replay](../pengvin/ifruit-companion/tests/palmshift.luau) covers renewal, display replacement and exit. The [native event test](../pengvin/ifruit-companion/src/vise/plugin.rs) checks the JSON payload and shutdown.

The rebuilt library had SHA-256 `68c6beec241010ca703dc6bfce99d3476d7cbb499a7e8f304310751d57c27511`. We observed the following in one session.

| Check | Result |
| --- | --- |
| With no viewer, type `COMET`, then P. Use Backspace twice, type T and press Enter. | Search showed two matches, then zero for `COMETP`. P did not pause the game. Filters retained `COMET` and the catalog showed Comet S2 and ’88 Comet. |
| Close Palmshift. Use the keyboard to reopen Apps, move right and open TRAP. Connect the viewer, tap **Spots** and send Back. | The keyboard opened TRAP. The mirror switched from Orders to Spots and returned to the grid. |
| Reopen Palmshift through the mirror and edit the filter again. | Both matches persisted. M appended one letter without opening the map. A replacement sent against the earlier route failed with `field_unavailable` and left `COMETM` intact. |
| Replace the query with `P` through the mirror, then type `WASD 1-PM` on the keyboard. Replace the query with `COMET` and tap **OK**. | The editor showed `PWASD 1-PM`. Filters showed `COMET` after OK. Another stale edit was rejected and **Show results** displayed both cars. |
| Close Palmshift, disconnect the viewer, put the phone away and press M. | The game opened the map normally. |

All four game sessions exited cleanly and all 931 protected file checksums matched.

### Fold7 search and message previews

A fifth PengVIn session used the same rebuilt library, both mods and a separate build 70 preview on the Fold7 cover screen. The preview matched the packaged APK in all 31 entries outside the manifest and signatures. The app connected over router Wi-Fi with LAN HTTPS and no ADB forwarding. Android input events automated taps, typing and Back on the real handset.

| Check | Observed on Fold7 |
| --- | --- |
| Open **Apps → Palmshift RT → Filters → Search** twice and type `comet` each time. | The [test contact](../pengvin/ifruit-companion/tests/catalog-notice.luau) sent two messages in total. Both previews appeared 16 pixels above the editor at 1080 × 2520. Both times the draft kept its text and focus. |
| Submit the first draft with Enter, then tap **OK → Show results**. Edit the second draft to `comets2` and cancel. | The catalog showed Comet S2 and ’88 Comet. Cancel preserved the original `COMET` filter and two matches. |
| Reopen the editor and type `comet`. Press H on the desktop while the draft is open. | The editor closed. The game showed `COMETH` and zero matches. Reopening the editor and choosing **Clear** restored all 164 entries. |
| Use Android Back through Filters and Catalog. Reopen **Apps → TRAP**, select **Spots** and go back. | The mirror switched from Orders to Spots and returned to the phone grid. No purchase was made. |

The game exited cleanly. We removed the preview and verified the original iFruit package inventory and all 931 protected file checksums.

**Fixture regression.** After this run we found that moving the selection with a desktop arrow could restart the test contact's timer. The fixture now ignores navigation and action receipts. The [protocol replay](../pengvin/ifruit-companion/tests/test-vise-protocol.sh) uses the real SDK and a test contact to check the six-second deadline, duplicate suppression, closing the app before delivery and reopening it. In a separate integration check, both pinned Palmshift scripts passed alone and with VICEHUSTLING installed. The handset run used real PhoneComms and the earlier fixture.

### REDMAGIC search and call interruptions

**December 30, PengVIn.** We used fresh copies of the same in-vehicle save and the Palmshift, VICEHUSTLING and VISE versions listed above. The first run loaded Companion `f7a5fece9a0d`. The second loaded `82eceb5c4e74`. The runner and three mod libraries matched byte for byte. Both runs used the signed Android build 73 preview over router Wi-Fi with LAN HTTPS and no ADB tunnels. We automated input on the physical phones.

**Search on REDMAGIC.** The updated [test contact](../pengvin/ifruit-companion/tests/catalog-notice.luau) sent one message on each of three visits to Search in the first run. Each preview ended 17 pixels above the editor at 1116 × 2480. All three drafts kept focus and the text `comet`. Enter, **OK** and **Show results** found Comet S2 and ’88 Comet. Editing to `comets2` and choosing **Cancel** left both results intact. With the editor open again, a desktop H closed the editor and changed the game query to `COMETH` with no matches. **Clear** restored 164 entries. Android Back returned through Filters and Catalog to the grid. We reopened Apps, switched to TRAP, selected Spots and returned to the grid without a purchase.

**Call failure.** With an unsubmitted draft open, VISE logged an incoming PhoneComms call. The original host treated every mod screen as ineligible. REDMAGIC stayed in Search until timeout and never showed the call buttons. A second synthetic caller using the same callbacks on the native grid reached Answer and End and returned to video.

**Changed behavior.** A supported PhoneComms call can now interrupt a readable phone display attached by a mod. The host drops pending edits and gestures before asking a single viewer to yield. The call buttons still require a fresh report after both the stream and the attachment have gone away. Observing a game call state alone cannot interrupt an attached display. On return, the editor is closed and requires a fresh tap. Unsubmitted text is discarded.

| Live check on the new library | Result |
| --- | --- |
| REDMAGIC, answer and end during a draft | One answer and one hangup. Search returned with an empty filter and 164 entries. A fresh edit found the same two vehicles. |
| REDMAGIC, decline during a second draft | One decline callback and the matching end reason. Search returned to the previously applied `COMET` filter with two results. Both message previews again cleared the editor by 17 pixels. |
| Fold7 cover, answer and end | We disconnected REDMAGIC and joined the same game on the Fold7. One answer and one hangup. The original filter and two results returned. |
| Fold7 cover, let the call time out after 20 seconds | A missed-call banner appeared over Search. Android Back deleted the T. A desktop T restored `COMET` and the same two results. |

The calls used the incoming branch of [the PhoneComms session test](../pengvin/ifruit-companion/tests/phone-session.luau) with a single attempt per contact, started three seconds after loading each test script while the editor was open. The VISE log confirmed the callbacks. Both sessions exited cleanly, the previews were removed and all 1,008 protected file checksums matched. The regression test checks a queued search, unreadable displays, competing viewers, overlays and a fresh call report after the display is released.

### Typing during live TRAP requests

**December 30, PengVIn.** Two isolated runs used the same runner, VISE, Palmshift and VICEHUSTLING libraries listed above. We automated the desktop keyboard and the signed build 73 preview on physical phones over router Wi-Fi with LAN HTTPS and no ADB tunnels. We used the mod’s own test request in a disposable save. Its normal order handler controlled the countdown and the result.

**Failure on REDMAGIC.** With Companion `82eceb5c4e74`, we got out of the vehicle and typed `COMET` in Search. The field showed two matches. E did not re-enter the vehicle and M did not open the map. When a TRAP request arrived, typing `NHY` produced `COMETNHY` with zero matches. N also declined the request. The native plugin sent all three shortcut events independently of the game’s input mask.

**Retest with Companion `861558b17e5f`.** In each trial the game emitted all three shortcuts. The handset showed `COMETNHY` and the same request remained open. We cleared the search, returned through Filters, Catalog and the phone grid, then put iFruit away. The countdown continued throughout.

| Device | What happened on standby |
| --- | --- |
| REDMAGIC, 1116 × 2480 | The request appeared with 13 seconds left. A fresh desktop N at 10 seconds declined it and cleared the card. |
| Fold7 cover, 1080 × 2520 | The first request appeared with 10 seconds left. The test skipped a late tap and the card expired. On a new trial, tapping **Decline** at 15 seconds sent exactly one reply for the original request ID. The mod closed it and the card disappeared. |

The [order replay](../pengvin/ifruit-companion/tests/trap-offer.luau) checks both event orders, timer progress, explicit menu actions and shortcut recovery. The [delivery replay](../pengvin/ifruit-companion/tests/trap-shortcuts.luau) checks the second consumer of Y and N using its installed dispatch code. No delivery was started in game. The diagnostic script hit its log limit twice. We verified the outcomes using the offer IDs, mod state and phone screens. We removed the previews and matched both original phone package inventories.

**Final package without a viewer.** Two builds produced identical archives. The library in these archives (`f39711fae58e`) differed from the handset run in symbol and build metadata. All four loaded segments matched except for the build ID and section table offset. We loaded this final library in a third isolated run. With the player in the vehicle and no viewer connected, we triggered a live request before typing `COMETNHY`. It stayed open through all eight letters. Enter returned to Filters, where a fresh N declined the request and left Filters visible. All three games exited cleanly and all 1,008 protected file checksums matched after each run.

### TRAP bookings and active jobs

**PengVIn, December 30.** We used the same packaged library (`f39711fae58e`), game, mod versions, separate Android build 73 previews and router Wi-Fi setup as above. The player stayed in a parked vehicle. We automated taps on the physical phones. A disposable VISE observer recorded offer IDs, replies, queue changes, job starts, game time and cancellations. Contact numbers below distinguish the simulated senders within this run.

| Phone and action | Observed effect in the game |
| --- | --- |
| REDMAGIC, Later at 12:22 a.m. | Contact 1 stayed booked for 2:22 a.m. through the device switch. The delivery started once at 2:22 a.m. with the Fold7 connected. |
| REDMAGIC, Accept | Contact 2 started once. Contact 1 kept the original booking. |
| Fold7 cover, Accept | Contact 3 started once. Contact 1 stayed in the queue. |
| Fold7 cover, Later at 1:56 a.m. during contact 3’s job | Contact 2 joined the queue for 3:56 a.m. The current job stayed active. Contact 2 started once at 3:56 a.m. and the queue emptied. |

Each tap produced one matching reply. VICEHUSTLING briefly brought the game phone to the character’s ear before returning to standby. On both immediate jobs we typed `COMETNHY` in Palmshift Search. The game emitted the three order shortcuts, the query appeared on Android and the active job timer kept counting down. After leaving Search and stowing iFruit, a fresh desktop N cancelled each job. We cancelled the delayed jobs after observing their starts. We did not complete a handover or collect a payment.

The [installed order replay](../pengvin/ifruit-companion/tests/trap-offer.luau) also books at 11:30 p.m. and checks every game minute through 1:30 a.m. It rejects early starts and repeated replies after dispatch.

### TRAP delivery navigation

**PengVIn, December 30.** In the booking run above, both phones asked for a waypoint while the game drew an active delivery route. VICEHUSTLING draws its own route without setting a map pin. Companion now reads the fixed destination from the supported drop-off script while a job is active. A player pin always takes priority. Companion never changes the game map.

We repeated the test with the packaged library (`a50f15eb4bd1`), VISE 1.2.2-pengvin.2, VICEHUSTLING 1.7.1-pengvin.1 and Palmshift 2.0.0-pengvin.1. Both build 73 previews used router Wi-Fi as above. We compared the Android dashboard with host samples and the game display. A separate test script set and cleared a known player pin using the game’s map API. We excluded two early attempts that ran before the API was available. We verified each subsequent change on a game tick.

| Phone and sequence | Dashboard result |
| --- | --- |
| REDMAGIC, accept without a pin | Left in 61 m with 825 m remaining. Cancelling cleared the route. |
| REDMAGIC, set a pin before accepting another job | The 1.1 km pin stayed selected. Clearing it revealed the 840 m delivery route. |
| Fold7 cover, set a pin during a 210 m delivery | The pin took priority. After clearing it, the game no longer showed the road path. The phone showed a direct bearing and 152 m straight-line distance, with no stale turn. |
| Fold7 cover, repeat with a different delivery | The 549 m road route returned after clearing the pin and was still visible 20 seconds later. We set the pin again and cancelled the job. The 1.1 km pin survived. Clearing it returned the dashboard to **Set a waypoint**. |

The vehicle stayed parked, so these checks cover destination changes and cancellation. The [moving tests](#moving-deliveries-and-payment) followed separately. The [script replay](../pengvin/ifruit-companion/tests/trap-shortcuts.luau) checks walk-ups, job end and script unload. The [host tests](../pengvin/ifruit-companion/src/vise/trap_route.rs) check invalid reports and expiry after three seconds without an update. The game exited cleanly. Both phone package lists and all 1,008 protected file checksums matched their starting values.

### Moving deliveries and payment

**PengVIn, December 30.** We kept the same game and mod versions, packaged library (`a50f15eb4bd1`) and build 73 previews. We accepted two requests from the real mod in a disposable game profile over router Wi-Fi. A test script used VISE’s driving task to steer the player’s vehicle toward each destination. We compared screenshots of the game and phones with host samples taken about every 280 ms. The counts include repeated readings. They measure neither frame rate nor latency.

| Phone | Host readings during the delivery | What we saw | Game wallet |
| --- | --- | --- | --- |
| REDMAGIC | 433 over 121 s | The 458 m route began with a left turn. The driver took another path. The phone switched to a U-turn, then a right turn with 669 m to go. It showed **Arrived** at the stop, 2.8 m from the destination. | $0 → $55 |
| Fold7 cover | 813 over 228 s | The 841 m route began with a U-turn in 216 m. The dashboard changed as the route changed. At a traffic light the phone showed zero speed with a left turn ahead. It showed **Arrived** at the stop, 3.0 m from the destination. | $55 → $65 |

On both phones another incoming request temporarily replaced the directions. After it expired the dashboard returned without a tap. **Arrived** indicates proximity only. We waited for the mod to report the customer seated, with no other offer open. One desktop Y press in the isolated game triggered each handover. We recorded one inventory deduction event, one cash event and one completed sale per job. The change in the game wallet matched each order. Both screens returned to **Set a waypoint**. The game exited cleanly. Both previews were removed, both iFruit package inventories matched and all 1,008 protected file checksums were unchanged.

The first automated **Accept** tap on REDMAGIC left the card open. We confirmed that the mod had received no reply, then tapped again on the same offer. That produced one reply and one job. The first Fold7 tap worked. The logs cannot pinpoint where the first REDMAGIC tap was lost.

### Replies during a request refresh

**PengVIn.** We reproduced a separate timing problem in the [host queue](../pengvin/ifruit-companion/src/vise/standby.rs) and [offer replay](../pengvin/ifruit-companion/tests/trap-offer.luau). A reply on the preceding revision reached the host 99 ms after refresh. The old deadline was checked again at 101 ms and the reply was discarded. We cannot tell whether that explains the missed REDMAGIC tap above.

The host now records the time of receipt. The [helper](../pengvin/ifruit-companion/src/vise/ifruit_phone.luau) checks that time against the same request and allows a bounded delay before the mod polls. The [timing rules](../pengvin/ifruit-companion/VISE.md#standby-requests) preserve the 100 ms limit for receiving a tap on the preceding revision. They also preserve the mod’s own expiry and local input priority.

**Live game retest.** Two rebuilds produced identical archives. We loaded the new library (`9738956a2769`) in a separate game and used an authenticated local WebSocket client to control when each reply reached the host. A disposable VISE app issued 18 requests through the packaged helper. Each had a new owner. We delayed the next input poll by at least 50 ms after the callback and repeated the following six cases three times.

| Trial | Observed result |
| --- | --- |
| Accept, Later and Decline on the preceding revision | All nine replies reached the host 71–88 ms after refresh. The mod polled at 141–170 ms and received each choice once. |
| Later on the current revision | All three replies were delivered once. |
| Accept with a local action pending at the poll | All three local actions took priority. |
| Accept on the preceding revision, deliberately sent 115 ms after seeing the refresh | No callback reached the helper. All three requests expired. |

We then used the installed TRAP handler. One **Accept** reached the host 83 ms after refresh and started one job. We cancelled it after checking the start. The game exited cleanly and all 1,008 protected file checksums matched. The timing retest covered the game and helper locally.

### Moving delivery retest over Wi-Fi

**PengVIn, December 30.** We verified the loaded library against the new package (`9738956a2769`). We repeated the [moving test](#moving-deliveries-and-payment) on the signed build 73 previews over router Wi-Fi with no ADB tunnels. Both automated **Accept** taps worked on the first attempt. These two observations cannot establish a first-tap success rate.

| Phone | Host receipt | Delivery and handover |
| --- | --- | --- |
| REDMAGIC | Preceding revision, 47 ms after refresh | The 291 m route initially called for a left turn, then changed to a right. One completed sale raised the game wallet from $0 to $17. |
| Fold7 cover | Current revision, 202 ms after its report | The phone showed a 493 m route and counted down to a right turn. One completed sale raised the game wallet from $17 to $82. |

Both phones showed arrival before the customer was ready. Wait for the game’s handover prompt. After payment both returned to **Set a waypoint**. We removed the previews, verified both iFruit package inventories and checked all 1,008 protected files after a clean exit.

The [Android replay](../android/tests/DriveTraceTest.java) compares [31 observations](drive-trap-screens.csv) with [829 local status samples](drive-trap-pg.csv.gz). Each observation matched at least one sample in its own capture window. The windows span screenshot capture or an accessibility read, so they cannot establish display latency. The timestamps are relative to the first host sample, rounded to 10 ms for host polling.

- We transcribed 10 REDMAGIC and 14 Fold7 screenshots into the same wording as the dashboard labels. The rows marked `crop` check the displayed speed and instructions.
- Three REDMAGIC and four Fold7 accessibility reads returned labels at arrival or after payment. Two earlier recorder calls failed to import an image library and five moving reads returned no usable UI hierarchy. They are excluded. Moving accessibility announcements and audible screen-reader output remain unverified.

**Still open.** Check manual driving, on-foot handovers, physical controllers, audible chimes, the Fold7 inner display, other mod combinations and ports on other runners. The PhoneComms interruption checks above used one vehicle and test contacts.

## Garage Lens preview checks

The [packaged builder](../pengvin/ifruit-companion/sdk/README.md#garage-lens) produced separate Linux libraries for both releases. Each build passed its PNG decoding test and preserved 211 PNGs, the INI file, the manifest and the Luau controller byte for byte. The stock mod still requires a separate build for Android previews.

The [native replay](../pengvin/ifruit-companion/tests/garage_lens_rows.cpp) compiles the patched Garage Lens selection and overlay code with a simulated canvas. It checks that a row change during drawing discards the old card and that a new focus event withdraws the old controls before the next tick. A repeated focus event on the same row keeps its card. Script polling and submenus cannot enable the arrows.

Version 0.6.0-pengvin.2 tracks empty phone slots. With a vehicle, an empty slot and two matching vehicles, the replay confirmed that **Next** reaches the last row, **Previous** returns to the third row and neither arrow crosses the empty slot. Version .1 lacks that row mapping. Keep the empty-slot check specific to .2.

To repeat with both pinned revisions present locally, run from the repository root on Linux with a C++20 compiler.

```sh
IFRUIT_LENS_CATALOG=/path/to/pengvin-community-mods python3 -m unittest discover \
  -s pengvin/ifruit-companion/tests -p test_build_garage_lens.py -v
```

**Live comparison on 0.6.0-pengvin.2.** Two isolated PengVIn 0.3.3 runs used the same starting save and VISE 1.2.2-pengvin.2. With stock Garage Lens alone, the desktop card still showed the Caracara 4x4 after keyboard navigation highlighted the ’90 Elegy and then the Dominator. Moving back to the Elegy updated the card. Treat the game highlight as authoritative.

The second run used the [optional SDK build](../pengvin/ifruit-companion/sdk/README.md#garage-lens), the packaged PengVIn companion and temporary Android build 73 over Wi-Fi without ADB forwarding. In **Scooter Bros → My Vehicles**, both REDMAGIC and the Fold7 cover screen showed the following results.

- **Next** moved from Caracara 4x4 to Elegy to Dominator, one vehicle per tap. **Previous** returned to Elegy. The outward arrow was disabled at each end.
- With Preview expanded, keyboard Down and Up changed the card to Dominator and back to Elegy. Opening the Elegy request menu hid the card and arrows. Back restored the Elegy preview. No vehicle was requested or renamed.
- After REDMAGIC disconnected on Elegy, the Fold7 joined the open list with Elegy highlighted and the preview available. Leaving Scooter Bros on Fold7 removed the preview.

These checks used automated touches and game keyboard input. Physical controller input, same-device reconnect after stowing, empty slots in a live save and combinations with other garage mods still need in-game checks.

## Sunshine 0.23.1 touch checks

The optional build passed 74 offline tests, including 29 with a simulated VISE host. Its 103 script and asset files matched the installed stock version byte for byte. The tests select Marv and workshop preferences, check that stale input cannot confirm them, and verify that adding scuba gear changes a boat registration quote from $9,500 to $11,000. Canceling an equipment quote sends no order.

## Sunshine 0.23.1 in game

Three private PengVIn 0.3.3 sessions started from copies of the same save. The runner reported `8462b442 (dirty)`. Load order was VISE 1.2.1-pengvin.1, Real Garages VI 0.23.1-pengvin.1 and The Contractor 2.0.0-beta.9.1-pengvin.4. For the last two sessions, the packaged Companion loaded first. A local MJPEG viewer used the packaged relay on loopback. Game controls used a virtual keyboard confined to a private 1920 × 1080 display.

- **Without Companion**, the Apps folder listed both mods. Sunshine selected Jason’s Place, showed a $19,274 balance and opened Settings. Changing Marv’s texts from **All** to **Only What Matters** moved the checkmark. Two Back presses returned to the phone grid.
- **Stock Sunshine with Companion** showed the same balance and lot. Four remote Down presses moved to Settings. A tap over a different row opened the highlighted Settings entry, as expected in stock mode. Keyboard Down and remote Select changed the preference. Some unscoped Back requests returned HTTP 409 during navigation. We reached Sunshine’s home page but did not verify a clean return to the grid in this session.
- **Direct touch with Companion** scrolled the clipped Settings row into view on the first tap and opened it on the second. Tapping **Only What Matters** left **All** checked until Select. Back returned to Sunshine and then the phone grid. Apps opened The Contractor. It rejected button and touch requests carrying the earlier Sunshine route. Back without a route was refused on the Contractor list. Back with the current route restored the grid.

The game logged one change to Marv’s text preference per session. All three titles exited with code 0. The initial and final checksums matched for both live save trees, the installed test mods, VISE and garage data, the PengVIn executable and enabled-mod settings.

### Idle controls

With **Only What Matters** checked, the viewer stayed open without input for 15 seconds per mode. Each interruption is a consecutive group of status samples with `view_only` set. The counters describe the host’s published frames and input route. They cannot establish how many taps a player would miss.

| Settings page | View-only samples | Interruptions | Route changes | New frames | Longest sampling gap |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Stock](sunshine-stock.csv) | 57 of 291 | 11 | 10 | 10 | 71 ms |
| [Direct touch](sunshine-touch.csv) | 3 of 287 | 3 | 0 | 0 | 80 ms |

Stock redraws after a status reply, even if the content matches. The observed route changes match the 1.5-second polling interval. The optional worker skips unchanged status updates. The three remaining view-only samples on the direct build occurred with a stable route. Investigate page acknowledgments during slow ticks before changing any timeout. Keep rejecting input on superseded pages.

These were single runs with different background CPU loads. The direct run reached roughly 5 FPS during startup. Repeat under matched load on both handsets and over Wi-Fi. Verify notification delivery, sounds, reconnects, purchase and equipment quotes, and other runners separately. Use disposable data for workshop changes because they affect all saves.

Recalculate the table from the repository root with the [menu probe](../scripts/benchmark/menu_availability.py).

```sh
python3 scripts/benchmark/menu_availability.py select docs/sunshine-stock.csv
python3 scripts/benchmark/menu_availability.py direct docs/sunshine-touch.csv
```

To repeat, open the same Settings page in an isolated profile with a connected viewer. Use a new CSV path and the test relay’s loopback port. Leave the screen untouched, verify the same page before and after, and repeat with `select` for stock. The probe only reads status. It cannot identify the app from the counters alone.

```sh
python3 scripts/benchmark/menu_availability.py direct /tmp/sunshine-direct.csv \
  --record /path/to/test-profile/mods/.pengvin/data/ifruit-companion/companion.json --port 28768
```

### Tested artifacts

| File | SHA-256 |
| --- | --- |
| PengVIn executable | `2573eecd884db3263912d60eb192463bad6bcfc4c2df4e219c8bea07a3891f09` |
| Local PengVIn package used in game | `5023cfa23947abb0f0b6bc2f8d38c9450e3dda927fa71df44b6589873dded3ac` |
| Companion library | `613d67cb84e3b21e90a73450d8cb366c5bc05a0a1517a9521c3c9a48d0d2d59f` |
| Stock Real Garages VI library | `53f3cc16ce073f9e138ea013cb813afeedc82bd9d89d1bc06561abdcc283d98e` |
| Locally built direct touch library | `51563bd1df621795c034021d34ba1528199ef7bd0843cac2d9c983aafd71e555` |

The subsequent documentation rebuild changed only the README and its entry in the file manifest.

## PengVIn menu publication replay

Since `4fbb211`, PengVIn can send the first image of a new menu page to the JPEG encoder as soon as the GPU read completes on a previously identified screen. The first attachment still waits for the normal game check. The frame-rate cap still applies. A competing image invalidates pending encoding. Input stays disabled until the matching image has been published.

The [in-game comparison](#stock-sunshine-in-game-comparison) covers stock Sunshine. The three direct-touch interruptions on a stable route still need separate investigation.

A controlled Linux replay compared `00d1a98` with the candidate. The test used a saved Settings JPEG as input for a 690 × 1206 screen callback. It simulated the same GPU image on a new route, with the previous frame old enough to allow another at 60 FPS. The replay waited up to the stated delay for a queued frame before simulating the next game tick. It then encoded the JPEG, published it, verified the old route was rejected and admitted Select on the new route.

| Simulated wait until next tick | Earlier build, median | Candidate, median | Frames available before tick, earlier → candidate |
| --- | ---: | ---: | ---: |
| 8 ms | 23.73 ms | 11.18 ms | 0/32 → 32/32 |
| 24 ms | 38.39 ms | 11.68 ms | 0/32 → 32/32 |
| 75 ms | 91.74 ms | 11.20 ms | 0/32 → 32/32 |

Timing starts at callback entry and ends after the input checks. The delays are test inputs. The debug builds ran on a busy desktop. These numbers exclude game rendering, GPU readback, network transit and handset display. They cannot predict a player’s latency or the fraction of missed inputs.

Recalculate from [192 samples](sunshine-publish.csv) with `python3 scripts/benchmark/menu_publish.py`. The first and fourth runs used the earlier build. The middle runs used the candidate. Each run included 16 iterations per delay.

To replay locally, provide a JPEG and use the same toolchain and cached dependencies as the PengVIn tests. The [helper](../scripts/benchmark/menu_publish.py) puts the [replay](../scripts/benchmark/menu_publish.rs.in) into a separate test crate. Use `--source /path/to/earlier/pengvin/ifruit-companion` and a new destination to compare another checkout.

```sh
work=$(mktemp -d)
python3 scripts/benchmark/menu_publish.py --prepare "$work/probe"
IFRUIT_FRAME=/path/to/settings.jpg cargo test --offline --locked \
  --manifest-path "$work/probe/Cargo.toml" menu_publish_replay -- --nocapture
```

## Stock Sunshine in-game comparison

We compared two local PengVIn packages with stock Real Garages VI 0.23.1. Both used the [same runner](#tested-artifacts), VISE, The Contractor, a fresh copy of the same save and a loopback MJPEG viewer. The viewer process stopped during candidate startup and reconnected before the phone opened. Both sessions rejected button and touch commands from the previous Apps route. Two Back presses with the current route returned from Settings to Sunshine and then to the phone grid.

Each session included three 15-second windows without input. The Settings images before and after each window showed **Only What Matters** selected. The game logged one preference change per session. Each window contained 323 samples, 10 route changes and 10 new frames. The longest sampling gap was 48 ms.

| Build | View-only samples by window | Total | Interruptions |
| --- | --- | ---: | ---: |
| Earlier | [10](sunshine-pengvin/control-1.csv), [11](sunshine-pengvin/control-2.csv), [10](sunshine-pengvin/control-3.csv) | 31/969 (3.20%) | 27 |
| Candidate | [8](sunshine-pengvin/candidate-1.csv), [7](sunshine-pengvin/candidate-2.csv), [8](sunshine-pengvin/candidate-3.csv) | 23/969 (2.37%) | 23 |

Every interruption began on a sample with a new route. Four interruptions on the earlier build spanned two samples. Each candidate interruption lasted for one observed sample. Shorter gaps can fall between polls. The control ran first, each build had one game launch and swap stayed nearly full. The difference of 0.83 percentage points is descriptive. These counters cannot establish touch latency or reliable input over Wi-Fi.

**Earlier missed input.** Before sampling, the candidate accepted Select, Down and Select from the highlighted Settings row and ended on About. After returning to Settings, Down and Select left **All** checked. Checking the highlight after each individual press let us select the intended preference. The responses confirm queue acceptance only. The sequence does not identify which action was lost. The [follow-up](#stock-sunshine-refresh-timing) traced individual Up and Down presses. Never retry a confirmation automatically.

Both games exited with code 0. The checked live save trees, installed mods, VISE and garage data, runner and enabled-mod settings retained their original checksums. Only the Companion library differed among the loaded mod binaries. Neither handset participated.

| Local build | Package SHA-256 | Companion library SHA-256 |
| --- | --- | --- |
| Earlier | `257debfa7001c39a9f4d81344b41d6e564c6472dcaf660877bfabb7798d8ff15` | `613d67cb84e3b21e90a73450d8cb366c5bc05a0a1517a9521c3c9a48d0d2d59f` |
| Candidate | `0e2c4d2615610a05f54797b7783d95274d91dca0f61feab004bf00c82d637da4` | `1830485934aeb4eccdadc7b2ebf9abb5626d95d23beedc9acde46af493dd6132` |

Recalculate individual windows with `python3 scripts/benchmark/menu_availability.py select docs/sunshine-pengvin/candidate-1.csv`. The [regression test](../scripts/benchmark/test_menu_availability.py) checks all six traces and their alignment with route changes.

## Stock Sunshine refresh timing

With stock Real Garages VI 0.23.1-pengvin.1, a status poll about every 1.5 seconds can repaint the very same menu. The worker also changes the size of the backing texture on every frame. It pads the fixed 690 × 1206 picture with up to 63 columns and 127 rows. Comparing raw texture sizes failed even when every status field matched.

The controller now checks that padding against the frame number. It keeps the current input route only across consecutive idle frames from successful, identical open status replies. Replies must be at least one second and less than two seconds apart. Each frame must follow its reply by less than 250 ms. The comparison includes nested fields and packed lists. Input, unrelated replies, a frame gap or unexpected dimensions invalidate the match. A change of price alone is enough to reject an old press. The controller never resends an action.

### Navigation near a refresh

We ran isolated PengVIn sessions with the [same runner and mods](#tested-artifacts), including The Contractor. The local model was paused and swap remained nearly full. Temporary diagnostics recorded each action at dispatch, receipt and forwarding. We sent one route-scoped Up or Down at each of 20 scheduled offsets, moving only between Jason’s Place (0) and Form LLC (1). The [per-press results](sunshine-navigation.csv) use the orange outline in the loopback MJPEG picture sampled about 540 ms after the request. No purchase or confirmation was attempted.

| Diagnostic build | Accepted | Stale on arrival | Cleared by redraw | Forwarded and visibly moved | Other |
| --- | ---: | ---: | ---: | ---: | --- |
| Before | 19 | 3 | 4 | 12 | 1 refused (409) |
| Comparing raw dimensions | 19 | 1 | 3 | 15 | 1 unavailable |
| Validating expected padding | 20 | 0 | 0 | 20 | 0 |

Each row is one run. The control measured offsets from the first observed route change. The other two runs measured from the incoming worker frame because an identical refresh can keep the route. The runs deliberately targeted the redraw boundary and used different timing references. They demonstrate how a press can be lost and exercise the fix. They cannot estimate a general failure rate or explain the earlier About selection.

During a [15-second idle window](sunshine-pengvin/refresh.csv) after the first post-input refresh, all 323 samples kept the same route with Select available. The worker delivered ten more pictures on that route. The [raw-dimension version](sunshine-pengvin/raw-size.csv) showed ten route changes and five view-only samples in 323 polls. Gaps shorter than the polling interval may go undetected.

| Diagnostic library | Companion SHA-256 |
| --- | --- |
| `control` | `0c7a209655b448493516750dc18ce6cc685db6e608ef4c9f9c6cdb562d3c9f0e` |
| `raw-size` | `a929e360f1521b2ddd1ea3e03bb6c7e795f485bcab32a284abc73139e0897950` |
| `padding` | `8fac14191a13f764c3a31b98b229daeb1e55b823f00157325e1da685165f0ca5` |

### Packaged navigation check

In a fresh game session the uninstrumented PengVIn package rejected button and touch input from the previous Apps screen. [All 20 Up and Down presses](sunshine-pengvin/packaged-navigation.csv) moved the visible highlight. We used the same waits from the start of each trial, without synchronizing to the worker. After two seconds to settle, [all 323 idle samples](sunshine-pengvin/packaged-idle.csv) showed Select available on one route over 15 seconds.

- Package SHA-256 `a0176dc38244ee874427085f6b72780266907d8876e493a3382178501d905536`
- Loaded Companion SHA-256 `d241e8e067fa90aa9c77d3eaccb41c1d314bd1443dd42cf892a1ab8f7cb24a27`

All five sessions, including a separate check of status fields, exited with code 0. Checked live saves, enabled mods, runner and mod data retained their original checksums. These trials used a local viewer. Both handsets, Wi-Fi, other runners, direct touch, rapid sequences and purchase confirmation still need separate checks for this change.

## Reproducing the PengVIn checks

Run the [mod replays](development.md#replay-pengvin-phone-mods) with complete copies of the installed scripts. A catalog checkout alone can omit libraries that a mod installs at build time. The Sunshine harness needs its matching input and button libraries. Mixing revisions makes the result unreliable.

The build 69 Android client was unchanged for this PengVIn update. The four installed-script tests passed on each of three sets. One used the earlier Real Garages VI 0.17.2 scripts, one combined catalog scripts with the complete 0.20.0 build, and one replaced VISE, The Contractor and Real Garages VI in the first set with copies from the local installation. The installed VISE 1.2.1 and Real Garages VI 0.23.1 scripts required new exact version checks.

- PhoneComms retains the mod's UTF-8 preview truncation and SMS sound path.
- Sunshine keeps the new minimum frame dimensions. The replay supplies an undersized first frame and checks the visible texture coordinates. It also exercises stale input, physical priority, route changes and closing.
- The Marv replay sets texts to **none**, verifies that the game still files the message and checks for silence before and after a reload. It also exercises failed saves and fallback cards.
- Unknown or locally edited scripts still fail the adapter checks. Display-only fallback protects the underlying phone while compatibility work remains open.

## Recording a live result

For each run, record the package hash, runner and VISE versions, mod versions and load order, phone and display, action, expected outcome, observed result and evidence. Check each app against its own game controls first. Repeat with Companion enabled, then with common mod combinations. Verify one action reaches the visible app, no action escapes after a page change and normal phone controls return on exit. Record any workaround, required helper or missing action. Keep unverified ports separate from confirmed unavailable ports.
