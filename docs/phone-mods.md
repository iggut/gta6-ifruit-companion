# Phone mod compatibility

**Release goal — full compatibility with every popular mod that uses the phone.** This is the working inventory for [v1.0.0](roadmap.md#phone-mod-compatibility). A replay proves the behavior exercised by its script. It cannot establish that a game build paints the right screen, routes input correctly or stays stable with other mods loaded.

## Starting inventory

The starting list combines the [documented integrations](../README.md#phone-mods), installed PengVIn manifests and the local PengVIn community catalog at revision `0f156c3`. It is incomplete. The versions identify test targets and known differences. They are not a ranking or a claim about the latest available versions. Check current PengVIn, VISE and aVIary listings, downloads, issue reports and active mod collections before each release. Include mods that use a contact or a text as their entry point even when their catalog category is unrelated to the phone.

| Mod or shared feature | PengVIn evidence and open work | Vodka and other runners |
| --- | --- | --- |
| VISE Apps and PhoneComms | 1.2.1-pengvin.1 opened Sunshine and The Contractor in game. Call scripts passed replay. Check live audio, answer, reject, end, missed calls and texts. | Verify the folder, call controls and handoff separately from the native Android tile. |
| ViceGarage 0.5.0, Boats 0.2.0, Pics 0.3.3 and The Contractor 2.0.0-beta.9.1-pengvin.4 | [Earlier VISE 1.1.0 game tests](release-checklist.md#vise-110-compatibility) and script replays. Repeat navigation, confirmations, binding cancellation and job messages with the packaged plugin. | Verify shared menu ownership, confirmation and Back on available ports. |
| Palmshift 2.0.0, VICEHUSTLING 1.7.1, VI-Stance 0.8.7 | Replay covered shared key handling, expiring offers and hold actions. Test search while TRAP is active. | Check input and alerts on supported versions. |
| Help Me 1.1.0, Boat Hoes, Trailer Hoes 0.5.1, FruitBridge 0.2.2 | Replays cover 911 prompts, list selection and launcher handoff. Verify physical priority and return from external displays. | Check call and launcher ownership per port. |
| Real Garages VI (Sunshine) 0.23.1-pengvin.1 | Stock and [direct touch](../pengvin/ifruit-companion/sdk/README.md#sunshine) changed Marv’s preference in game. [Both briefly became view-only](#sunshine-0231-in-game). Stock Back remains unreliable. | Check the matching garage app and message delivery where available. |
| Garage Lens 0.6.0-pengvin.2, PandaMart 8.0.0 and Pandakea | Verify current preview ownership, catalog input and payment confirmation. Earlier helpers need separate version checks. | Check for corresponding ports and verify their phone UI. |
| ViceNet 2.2.3 and 2.2.40 | Verify stability, conversation selection, typing and sending. [Existing support](../pengvin/ifruit-companion/sdk/README.md#vicenet) leaves composition to game controls. | Identify and test supported messaging integrations. |
| PengTube 1.1.0 and Game DeVIce 0.6.3 | Check registered input, orientation, text entry, playback and return to the native phone. Use disposable saves for any state changes. | Check port availability before assigning coverage. |
| Flying Cars 1.1.0 and Real Florida Overhaul 3.2.0 | Catalog candidates for contact actions and renamed phone UI. Verify dialing, icons, labels and localization. | Check port availability and equivalent actions. |
| Phone2D, FruitBowl and other phone camera replacements | Inventory ports, file ownership and display conflicts. | [Existing installer conflicts](../vodka/asi/INSTALL.md) remain open. FruitBowl shares an ASI filename. Keep conflict protection until safe coexistence is demonstrated. |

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

## Reproducing the PengVIn checks

Run the [mod replays](development.md#replay-pengvin-phone-mods) with complete copies of the installed scripts. A catalog checkout alone can omit libraries that a mod installs at build time. The Sunshine harness needs its matching input and button libraries. Mixing revisions makes the result unreliable.

The build 69 Android client was unchanged for this PengVIn update. The four installed-script tests passed on each of three sets. One used the earlier Real Garages VI 0.17.2 scripts, one combined catalog scripts with the complete 0.20.0 build, and one replaced VISE, The Contractor and Real Garages VI in the first set with copies from the local installation. The installed VISE 1.2.1 and Real Garages VI 0.23.1 scripts required new exact version checks.

- PhoneComms retains the mod's UTF-8 preview truncation and SMS sound path.
- Sunshine keeps the new minimum frame dimensions. The replay supplies an undersized first frame and checks the visible texture coordinates. It also exercises stale input, physical priority, route changes and closing.
- The Marv replay sets texts to **none**, verifies that the game still files the message and checks for silence before and after a reload. It also exercises failed saves and fallback cards.
- Unknown or locally edited scripts still fail the adapter checks. Display-only fallback protects the underlying phone while compatibility work remains open.

## Recording a live result

For each run, record the package hash, runner and VISE versions, mod versions and load order, phone and display, action, expected outcome, observed result and evidence. Check each app against its own game controls first. Repeat with Companion enabled, then with common mod combinations. Verify one action reaches the visible app, no action escapes after a page change and normal phone controls return on exit. Record any workaround, required helper or missing action. Keep unverified ports separate from confirmed unavailable ports.
