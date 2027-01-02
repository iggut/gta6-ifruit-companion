# Companion cards for PengVIn and Vodka mods

Publish a JSON snapshot to show a card in Android **Control Centre → Game apps**. Tap **Refresh** to pick up a new snapshot. The host reads the card on demand through the paired `GET /api/mods` endpoint.

Create `ifruit-cards/<mod_id>.json` under Companion's data root:
- **PengVIn:** `.pengvin/data/ifruit-cards/` next to the `ifruit-companion/` data directory that contains `companion.json`.
- **Vodka (VISE ASI):** `%LOCALAPPDATA%\larp\ifruit-cards\` next to `ifruit_companion.json`.

Create an ordinary directory and write a temporary file beside the destination, then atomically rename it over the previous snapshot. Remove the JSON file to remove the card.

## Schema `ifruit-card.v1`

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
    { "kind": "preview_pin", "label": "Preview drop", "pin": { "x": 120.5, "y": -340.0 } }
  ]
}
```

- `schema`, `mod_id` and `title` are required. The ID matches `[a-z0-9][a-z0-9_-]{0,31}` and must equal the filename stem. `version`, `summary`, `items` and `actions` are optional.
- A `stat` takes `label` and `value`. A `row` takes `title` and optional `subtitle` and `pin`. A `station` takes `name` and optional `genre`.
- A `preview_pin` action takes `label` and `pin`. Its coordinates are JSON numbers in game world units, with inclusive bounds of −10,500 through 8,000 for `x` and −9,000 through 10,500 for `y`. Tapping a pinned row or preview action opens a marker on the connected handset GPS without setting a game waypoint.
- `open_mod_route` takes `label` and a positive unsigned 32-bit `route_id`. It is reserved for host-authorized launches. Current clients hide it because the host has no scoped launch capability for third-party cards.
- Text fields allow up to 80 UTF-8 bytes, with 160 for `summary` and `subtitle`, 40 for `genre`, and 32 for `version`. Required text must contain a non-whitespace character. Control characters, unknown fields and unknown kinds invalidate the card.
- Each file can be at most 65,536 bytes with up to 32 items and eight actions. Keep the directory for card snapshots only. The host inspects up to 256 directory entries and reads the first 16 eligible filenames in lexical order. It skips rejected files and refuses symlinks.

## VISE Luau producer

A VISE script can prepare the data and hand it to its desktop publisher. Pass the following function's result to your mod's existing export bridge, or use `print` to emit the JSON for a local authoring check. The desktop publisher owns the file write.

```luau
local function courierCard(completed: number): string
    return string.format([[
        {
          "schema": "ifruit-card.v1",
          "mod_id": "vice-couriers",
          "title": "Vice Couriers",
          "items": [{ "kind": "stat", "label": "Completed", "value": "%d" }]
        }
    ]], math.max(0, math.floor(completed)))
end

print(courierCard(14))
```

Use your bridge's JSON encoder when adding dynamic text fields.

## Python publisher for phone-kit or native mods

This example uses only the Python standard library. Pass the PengVIn data root containing the `ifruit-companion` directory as the first argument.

```python
import json
import os
from pathlib import Path
import sys
from tempfile import NamedTemporaryFile

directory = Path(sys.argv[1]) / "ifruit-cards"
directory.mkdir(parents=True, exist_ok=True)
card = {
    "schema": "ifruit-card.v1",
    "mod_id": "vice-couriers",
    "title": "Vice Couriers",
    "items": [
        {"kind": "stat", "label": "Completed", "value": "14"},
        {"kind": "row", "title": "Ocean Dock Drop", "pin": {"x": 120.5, "y": -340.0}},
    ],
}
with NamedTemporaryFile(mode="w", encoding="utf-8", dir=directory,
                       suffix=".tmp", delete=False) as temporary:
    path = Path(temporary.name)
    try:
        json.dump(card, temporary, ensure_ascii=False, allow_nan=False)
        temporary.close()
        os.replace(path, directory / f"{card['mod_id']}.json")
    finally:
        path.unlink(missing_ok=True)
```
