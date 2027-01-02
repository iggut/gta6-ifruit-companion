# P6 — Declarative Companion Card Manifest for Third-Party Mods

**Rank:** 6 of 8 (Medium-High Impact) · **Effort / Risk:** Medium / Low · **Status:** Implemented for PengVIn + Vodka ASI + Android

## 1. Goal, Impact & Prior Art
Right now, every new third-party mod that wants to appear in **Control Centre → Game apps** (`mod_cards.rs` / `ModHub.java`) requires editing Companion’s own Rust and Java source code (currently hardcoded to Contractor, Real Garages VI, and ViceDrive). Shipping a tiny, strict, read-only JSON manifest (`ifruit-card.v1`) lets **VISE**, **`phone-kit`**, **`FruitBasket`-style**, and **native PengVIn** mod authors publish companion stats, listings, map pins, and safe route actions independently of Companion releases.

- **Prior art:** **GameGlass Shards** (declarative companion control panels), **SimHub dashboard manifests**, **`hadobedo/FruitBasket`** (host-owned multi-page UI contracts), **`dazacode/phone-kit`** (mod-authored phone UI metadata).
- **Why ranked #6:** Unlocks community extensibility cleanly on top of the existing `mod_cards.rs` security model without changing core streaming or executing any third-party code.

## 2. v1.1.0 Baseline in This Repo
- **Rust host:** `pengvin/ifruit-companion/src/mod_cards.rs` already reads bounded files (`<= 262144` bytes, symlink-safe, canonical root check) for three hardcoded mods (`contractor.json`, `real_garages_data.luau`, `vicedrive/stations.json`) and serves `GET /api/mods` (`src/server.rs`).
- **Android:** `android/src/com/gta6/ifruit/ModHub.java` renders hardcoded sections from `/api/mods` and integrates with `GpsOverlay` for pin previews.

## 3. Architecture, Wire & API Contracts

### Manifest discovery path (read-only, zero script execution)
- Mods write `<game_data_root>/ifruit-cards/<mod_id>.json` (atomic rename recommended). See the [author guide](../../pengvin/ifruit-companion/sdk/CARDS.md) for the root location and examples.
- Host validates canonical path containment, symlink refusal for both the directory and files, size cap (`<= 65536` bytes), and strict allowlisted schema — never executes Lua/Luau/JS/shell.

### Schema (`ifruit-card.v1`)
```json
{
  "schema": "ifruit-card.v1",
  "mod_id": "vice-couriers",
  "title": "Vice Couriers",
  "version": "1.2.0",
  "summary": "Active deliveries and drop points",
  "items": [
    { "kind": "stat", "label": "Completed", "value": "14" },
    { "kind": "row", "title": "Ocean Dock Drop", "subtitle": "$4,200", "pin": { "x": 120.5, "y": -340.0 } },
    { "kind": "station", "name": "ViceDrive Night", "genre": "Synthwave" }
  ],
  "actions": [
    { "kind": "preview_pin", "label": "Preview drop", "pin": { "x": 120.5, "y": -340.0 } },
    { "kind": "open_mod_route", "label": "Open app", "route_id": 42 }
  ]
}
```

### Hard validation bounds (matching `mod_cards.rs`)
- `schema` **must** equal `"ifruit-card.v1"`.
- `mod_id`: `^[a-z0-9][a-z0-9_-]{0,31}$`.
- Strings (`title`, `version`, `summary`, `label`, `value`, `subtitle`, `name`, `genre`): no control characters. Limits are 80 UTF-8 bytes, with 160 for `summary/subtitle`, 40 for `genre`, and 32 for `version`.
- `items`: max `32`. `actions`: max `8`.
- World coordinates (`pin.x`, `pin.y`): finite floats inside `-10500.0..=8000.0` and `-9000.0..=10500.0` (matching `mod_cards.rs`).
- Allowlisted action kinds ONLY: `preview_pin` (read-only GPS preview, never teleports without user opt-in) and `open_mod_route` (reserved until the host can advertise scoped third-party launch actions).

### Backward compatibility
- `GET /api/mods` keeps existing `jobs`, `lots`, and `radio` keys untouched and adds optional `"cards": [ ... ]`. Older clients ignore the unknown key cleanly.

## 4. Implementation

- PengVIn (`openat`/`O_NOFOLLOW`) and Vodka ASI (`std::fs` symlink-refusing Windows loader, reading `%LOCALAPPDATA%\larp\ifruit-cards\`) read at most 16 eligible manifests per request and add `cards` to the existing paired `/api/mods` endpoint when at least one file is valid.
- Android displays valid cards after the built-in sections. Map actions preview a local marker with no waypoint or teleport command. The current bridge's route ID scopes input to an already open screen. Android has no launch button until a scoped third-party launch capability exists.
- Web and iOS rendering remain optional follow-up work.

## 5. Verification & Acceptance Criteria
- `bash scripts/check.sh` and `./android/build.sh` passed. The paired endpoint test covers malformed JSON, control characters, oversized files, invalid coordinates, unknown fields, mismatched IDs, and symlinked files and directories.
- A live PengVIn preview served the sample through `/api/mods`, rejected an unauthenticated request, and returned the legacy keys after the file was removed. REDMAGIC 9 displayed the sample from the live host.
- On REDMAGIC 9, a separate GPS fixture verified the pinned row and explicit preview action. The fixture observed only GPS map reads after each tap. The live title did not supply a fresh GPS fix during the smoke test.

## 6. Non-Goals & Rollback
- **Non-goals:** Executing third-party scripts/HTML inside Companion, granting arbitrary button injection, or silently auto-teleporting.
- **Rollback:** Removing `ifruit-cards/*.json` returns `/api/mods` to exact v1.1.0 output; existing hardcoded cards are unaffected.
