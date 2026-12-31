# Companion 1.1.0 in-game checks

Both runners used separate game profiles and copies of the same save. The companion ran on a physical REDMAGIC 9 over Wi-Fi and in Chromium. The Android preview used the release app code with its own package name and signing key so the installed app and pairings stayed intact.

| Check | PengVIn on Linux | Stock Vodka under Proton |
| --- | --- | --- |
| [Phone-kit](phone-kit.md) | Opened Wallet and Gallery from Apps | Opened Wallet and Gallery from the home screen |
| Wallet | Selected Withdraw and $1,000 | Selected Withdraw and $1,000 |
| Gallery | Selected Settings, switched Alerts off and moved the slider | Selected Settings, switched Alerts off and moved the slider |
| [Android GPS](interactive-gps.md) | Chose Food and confirmed a 372 m destination. Cleared the pin. | Filtered for Food, confirmed the same destination and cleared it. |
| Browser GPS | Searched places, set and cleared a pin, zoomed, cancelled and confirmed another point | Passed the same sequence |
| [Desktop devices](device-management.md) | Renamed and revoked one of two live clients, then revoked the active REDMAGIC stream | Passed the same sequence |

## What changed in the game

The route to Food measured 662 m on the road. On both runners the phone showed a left turn in 61 m and another left 18 m later. The game HUD showed the destination 0.23 miles away in a straight line. These pictures show the same test on each runner.

| Runner | Android GPS | Game HUD |
| --- | --- | --- |
| PengVIn | <img src="images/110/pg-food.jpg" width="155" alt="PengVIn directions on Android" /> | ![PengVIn route and HUD](images/110/pg-food-hud.jpg) |
| Vodka | <img src="images/110/vod-final-gps.jpg" width="155" alt="Vodka directions on Android" /> | ![Vodka route and HUD](images/110/vod-final-hud.jpg) |

## Touch and pairing

PengVIn initially reused a previous Wallet image when changing the amount and opening Gallery. The renderer now varies its image dimensions and crops back to the phone canvas. A clean restart reproduced the intended changes in both apps. The amount selector changed the label. No transfer was submitted.

| PengVIn Wallet | PengVIn Gallery | Vodka Wallet | Vodka Gallery |
| --- | --- | --- | --- |
| ![Amount](images/110/pg-fixed1.jpg) | ![Controls](images/110/pg-controls.jpg) | ![Amount](images/110/vod-final-wallet.jpg) | ![Controls](images/110/vod-final-gallery.jpg) |

The Android app kept separate names for two games at the same address. An unsuccessful switch left the current entry intact. After restarting PengVIn, the saved entry reconnected without a new code. Forgetting Vodka left PengVIn intact.

On each desktop, revoking a test pairing closed its socket and rejected its next status request. The other socket answered a new ping and retained HTTP access. Revoking the active REDMAGIC pairing stopped the live picture and displayed a pairing rejection on [PengVIn](images/110/pg-revoked.jpg) and [Vodka](images/110/vod-revoked.jpg).

Two earlier Android attempts needed a fresh code and left extra records on the disposable desktop. The trigger was not isolated. The Android confirmation check now uses a separate connection and retries an interrupted status read once. A transport test drops the first read and checks that a 403 never retries. A pairing POST is never replayed. The updated preview paired successfully on the first attempt with each runner. If setup still fails, compare the saved references with the desktop list and revoke unused pairings.

The last change in the parked test affected pairing only. The live tests used the updated preview on both runners. Vodka loaded the desktop build from just before the APK was repackaged. PengVIn also ran the rebuilt archive.

## Coverage limits

The test covered two upstream phone-kit 0.3.0 examples with the optional Linux renderer. Custom canvases, unrelated mod combinations and native Windows were outside this run. The vehicle was stationary in these checks. [Later driving tests](voice-driving.md) cover movement, rerouting, offline voice playback and the downloaded game map on both hosts. The tests used private pairing links. They did not exercise the handset camera scanner.
