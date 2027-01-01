# P6 — Declarative Companion Card Manifest for Third-Party Mods

**Rank:** 6 of 8 (Medium-High Impact) · **Effort / Risk:** Medium / Low · **Status:** Scaffolded

## 1. Goal, Impact & Prior Art
Right now, every new third-party mod that wants to appear in **Control Centre → Game apps** (`mod_cards.rs` / `ModHub.java`) requires editing Companion’s own Rust and Java source code (currently hardcoded to Contractor, Real Garages VI, and ViceDrive). Shipping a tiny, strict, read-only JSON manifest (`ifruit-card.v1`) lets **VISE**, **`phone-kit`**, **`FruitBasket`-style**, and **native PengVIn** mod authors publish companion stats, listings, map pins, and safe route actions independently of Companion releases.

- **Prior art:** **GameGlass Shards** (declarative companion control panels), **SimHub dashboard manifests**, **`hadobedo/FruitBasket`** (host-owned multi-page UI contracts), **`dazacode/phone-kit`** (mod-authored phone UI metadata).
- **Why ranked #6:** Unlocks community extensibility cleanly on top of the existing `mod_cards.rs` security model without changing core streaming or executing any third-party code.

## 2. v1.1.0 Baseline in This Repo
- **Rust host:** `pengvin/ifruit-companion/src/mod_cards.rs` already reads bounded files (`<= 262144` bytes, symlink-safe, canonical root check) for three hardcoded mods (`contractor.json`, `real_garages_data.luau`, `vicedrive/stations.json`) and serves `GET /api/mods` (`src/server.rs`).
- **Android:** `android/src/com/gta6/ifruit/ModHub.java` renders hardcoded sections from `/api/mods` and integrates with `GpsOverlay` for pin previews.

## 3. Architecture, Wire & API Contracts

### Manifest discovery path (read-only, zero script execution)
- Mods write `<game_data_root>/ifruit-cards/<mod_id>.json` (atomic rename recommended).
- Host validates canonical path containment, symlink refusal (`symlink_metadata().is_file()`), size cap (`<= 65536` bytes), and strict allowlisted schema — never executes Lua/Luau/JS/shell.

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
- Strings (`title`, `version`, `summary`, `label`, `value`, `subtitle`, `name`, `genre`): no control characters, `title/label/name <= 80` chars, `summary/subtitle <= 160` chars.
- `items`: max `32`. `actions`: max `8`.
- World coordinates (`pin.x`, `pin.y`): finite floats inside `-10500.0..=8000.0` and `-9000.0..=10500.0` (matching `mod_cards.rs`).
- Allowlisted action kinds ONLY: `preview_pin` (read-only GPS preview, never teleports without user opt-in) and `open_mod_route` (scoped through existing `route_id` validation).

### Backward compatibility
- `GET /api/mods` keeps existing `jobs`, `lots`, and `radio` keys untouched and adds optional `"cards": [ ... ]`. Older clients ignore the unknown key cleanly.

## 4. Scaffolding Already Provided
- `pengvin/ifruit-companion/src/mod_manifest.rs` (declared `#[allow(dead_code)] mod mod_manifest;` in `src/lib.rs`)
  - `SCHEMA_ID = "ifruit-card.v1"`, `MAX_MANIFEST_BYTES = 65536`, `MAX_ITEMS = 32`, `MAX_ACTIONS = 8`
  - `ModCardManifest`, `MapPin`, `CardItem` (`Stat`, `Row`, `Station`), `CardAction` (`PreviewPin`, `OpenModRoute`), `ManifestError`
  - `parse_manifest(bytes: &[u8]) -> Result<ModCardManifest, ManifestError>` enforcing all bounds, charset, finiteness, and world-coordinate invariants
  - Full `#[cfg(test)]` suite covering valid parse, oversized file, bad schema, control chars, out-of-bounds pin, NaN/Inf, and count caps.
- `android/src/com/gta6/ifruit/ModCardSchema.java` + `android/tests/ModCardSchemaTest.java`
  - `parseCards(JSONArray)` skipping malformed/oversized cards individually so one bad mod cannot break other cards in `ModHub`.
  - Unit tests covering valid cards, skipped malformed entries, control-char rejection, and pin bounds.

## 5. Ordered Implementation Plan for Resuming Agents
1. **Host loader (`src/mod_cards.rs`):**
   - Add `load_custom_cards(root: &Path) -> Vec<ModCardManifest>` scanning `ifruit-cards/*.json` (max 16 files, symlink-safe, bounded read reusing `mod_cards::read` helper), parsing via `mod_manifest::parse_manifest`, logging rejections at `Debug` level (throttled so a broken mod cannot spam logs).
   - Include `"cards"` array in `mod_cards::snapshot(dir)`.
2. **Android rendering (`android/src/com/gta6/ifruit/ModHub.java`):**
   - Parse optional `obj.optJSONArray("cards")` via `ModCardSchema.parseCards(...)` and render sections using existing `line(...)` / `button(...)` helpers after Contractor/Garages/ViceDrive.
   - Wire `preview_pin` to `gps.preview(x, y, label)` (read-only preview) and `open_mod_route` to scoped route opening only when `route_id` is currently advertised as available by the host.
3. **Documentation for mod authors (`pengvin/ifruit-companion/sdk/CARDS.md`):**
   - Document the schema, atomic write pattern, coordinate bounds, and one copy-paste Luau (VISE) + Python (`phone-kit`) example.
4. **Optional Web/iOS rendering (phase 2):**
   - Render the same `cards` array read-only in the web companion drawer and iOS Control Centre sheet.

## 6. Verification & Acceptance Criteria
- **Unit tests:** `cargo test mod_manifest`, `bash android/tests/run.sh`.
- **Fuzz/abuse check:** Place a symlink pointing outside game data, a 1 MiB file, invalid JSON, control characters, and `x = 999999` in `ifruit-cards/`; confirm `/api/mods` and `ModHub` skip them cleanly while still rendering valid cards.
- **Integration check:** Write a sample `vice-couriers.json` card on PengVIn and verify it appears in Control Centre → Game apps and previews its pin in GPS without touching any game code.

## 7. Non-Goals & Rollback
- **Non-goals:** Executing third-party scripts/HTML inside Companion, granting arbitrary button injection, or silently auto-teleporting.
- **Rollback:** Removing `ifruit-cards/*.json` returns `/api/mods` to exact v1.1.0 output; existing hardcoded cards are unaffected.
