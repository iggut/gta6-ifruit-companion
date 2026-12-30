# Phone mod compatibility

**Release goal — full compatibility with every popular mod that uses the phone.** This is the working inventory for [v1.0.0](roadmap.md#phone-mod-compatibility). A replay proves the behavior exercised by its script. It cannot establish that a game build paints the right screen, routes input correctly or stays stable with other mods loaded.

## Starting inventory

The starting list combines the [documented integrations](../README.md#phone-mods), installed PengVIn manifests and the local PengVIn community catalog at revision `0f156c3`. It is incomplete. The versions identify test targets and known differences. They are not a ranking or a claim about the latest available versions. Check current PengVIn, VISE and aVIary listings, downloads, issue reports and active mod collections before each release. Include mods that use a contact or a text as their entry point even when their catalog category is unrelated to the phone.

| Mod or shared feature | PengVIn evidence and open work | Vodka and other runners |
| --- | --- | --- |
| VISE Apps and PhoneComms | 1.2.1-pengvin.1 folder and call scripts passed replay. Check live audio, answer, reject, end, missed calls and texts. | Verify the folder, call controls and handoff separately from the native Android tile. |
| ViceGarage 0.5.0, Boats 0.2.0, Pics 0.3.3 and The Contractor 2.0.0-beta.9.1-pengvin.4 | [Earlier VISE 1.1.0 game tests](release-checklist.md#vise-110-compatibility) and script replays. Repeat navigation, confirmations, binding cancellation and job messages with the packaged plugin. | Verify shared menu ownership, confirmation and Back on available ports. |
| Palmshift 2.0.0, VICEHUSTLING 1.7.1, VI-Stance 0.8.7 | Replay covered shared key handling, expiring offers and hold actions. Test search while TRAP is active. | Check input and alerts on supported versions. |
| Help Me 1.1.0, Boat Hoes, Trailer Hoes 0.5.1, FruitBridge 0.2.2 | Replays cover 911 prompts, list selection and launcher handoff. Verify physical priority and return from external displays. | Check call and launcher ownership per port. |
| Real Garages VI (Sunshine) 0.23.1-pengvin.1 | Stock navigation and Marv texts passed replay. The optional [touch build](../pengvin/ifruit-companion/sdk/README.md#sunshine) passed offline tests for Settings and scuba quotes. Verify both modes in game. | Check the matching garage app and message delivery where available. |
| Garage Lens 0.6.0-pengvin.2, PandaMart 8.0.0 and Pandakea | Verify current preview ownership, catalog input and payment confirmation. Earlier helpers need separate version checks. | Check for corresponding ports and verify their phone UI. |
| ViceNet 2.2.3 and 2.2.40 | Verify stability, conversation selection, typing and sending. [Existing support](../pengvin/ifruit-companion/sdk/README.md#vicenet) leaves composition to game controls. | Identify and test supported messaging integrations. |
| PengTube 1.1.0 and Game DeVIce 0.6.3 | Check registered input, orientation, text entry, playback and return to the native phone. Use disposable saves for any state changes. | Check port availability before assigning coverage. |
| Flying Cars 1.1.0 and Real Florida Overhaul 3.2.0 | Catalog candidates for contact actions and renamed phone UI. Verify dialing, icons, labels and localization. | Check port availability and equivalent actions. |
| Phone2D, FruitBowl and other phone camera replacements | Inventory ports, file ownership and display conflicts. | [Existing installer conflicts](../vodka/asi/INSTALL.md) remain open. FruitBowl shares an ASI filename. Keep conflict protection until safe coexistence is demonstrated. |

## Sunshine 0.23.1 touch checks

The optional build passed 74 offline tests, including 29 with a simulated VISE host. Its 103 script and asset files matched the installed stock version byte for byte. The tests select Marv and workshop preferences, check that stale input cannot confirm them, and verify that adding scuba gear changes a boat registration quote from $9,500 to $11,000. Canceling an equipment quote sends no order.

In an isolated game profile, verify the highlighted option, quoted total, **Select** and **Back** with the stock mod first. Repeat with the touch build as the only copy of Real Garages VI. Check direct taps, navigation sounds and return to the Apps folder with other phone mods loaded. Keep workshop changes confined to disposable data because they affect all saves.

## Reproducing the PengVIn checks

Run the [mod replays](development.md#replay-pengvin-phone-mods) with complete copies of the installed scripts. A catalog checkout alone can omit libraries that a mod installs at build time. The Sunshine harness needs its matching input and button libraries. Mixing revisions makes the result unreliable.

The build 69 Android client was unchanged for this PengVIn update. The four installed-script tests passed on each of three sets. One used the earlier Real Garages VI 0.17.2 scripts, one combined catalog scripts with the complete 0.20.0 build, and one replaced VISE, The Contractor and Real Garages VI in the first set with copies from the local installation. The installed VISE 1.2.1 and Real Garages VI 0.23.1 scripts required new exact version checks.

- PhoneComms retains the mod's UTF-8 preview truncation and SMS sound path.
- Sunshine keeps the new minimum frame dimensions. The replay supplies an undersized first frame and checks the visible texture coordinates. It also exercises stale input, physical priority, route changes and closing.
- The Marv replay sets texts to **none**, verifies that the game still files the message and checks for silence before and after a reload. It also exercises failed saves and fallback cards.
- Unknown or locally edited scripts still fail the adapter checks. Display-only fallback protects the underlying phone while compatibility work remains open.

## Recording a live result

For each run, record the package hash, runner and VISE versions, mod versions and load order, phone and display, action, expected outcome, observed result and evidence. Check each app against its own game controls first. Repeat with Companion enabled, then with common mod combinations. Verify one action reaches the visible app, no action escapes after a page change and normal phone controls return on exit. Record any workaround, required helper or missing action. Keep unverified ports separate from confirmed unavailable ports.
