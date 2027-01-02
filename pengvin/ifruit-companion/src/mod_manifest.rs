// SPDX-License-Identifier: GPL-3.0-or-later
//! Strict, read-only validator for declarative third-party mod cards (`ifruit-card.v1`).
//! Matches `mod_cards.rs` world-coordinate bounds and performs zero script execution.

use serde::{Deserialize, Serialize};

pub const SCHEMA_ID: &str = "ifruit-card.v1";
pub const MAX_MANIFEST_BYTES: usize = 65_536;
pub const MAX_ITEMS: usize = 32;
pub const MAX_ACTIONS: usize = 8;

const MIN_X: f64 = -10_500.0;
const MAX_X: f64 = 8_000.0;
const MIN_Y: f64 = -9_000.0;
const MAX_Y: f64 = 10_500.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapPin {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CardItem {
    Stat {
        label: String,
        value: String,
    },
    Row {
        title: String,
        #[serde(default)]
        subtitle: String,
        #[serde(default)]
        pin: Option<MapPin>,
    },
    Station {
        name: String,
        #[serde(default)]
        genre: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CardAction {
    PreviewPin { label: String, pin: MapPin },
    OpenModRoute { label: String, route_id: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModCardManifest {
    pub schema: String,
    pub mod_id: String,
    pub title: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub items: Vec<CardItem>,
    #[serde(default)]
    pub actions: Vec<CardAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    TooLarge,
    InvalidJson,
    UnsupportedSchema,
    InvalidModId,
    InvalidText(&'static str),
    InvalidCoordinates,
    TooManyItems,
    TooManyActions,
    InvalidRouteId,
}

fn valid_text(value: &str, max_len: usize, allow_empty: bool) -> bool {
    let trimmed = value.trim();
    if !allow_empty && trimmed.is_empty() {
        return false;
    }
    value.len() <= max_len && !value.chars().any(char::is_control)
}

pub(crate) fn valid_mod_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 32 {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn valid_pin(pin: &MapPin) -> bool {
    pin.x.is_finite()
        && pin.y.is_finite()
        && (MIN_X..=MAX_X).contains(&pin.x)
        && (MIN_Y..=MAX_Y).contains(&pin.y)
}

pub fn parse_manifest(bytes: &[u8]) -> Result<ModCardManifest, ManifestError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(ManifestError::TooLarge);
    }
    let manifest: ModCardManifest =
        serde_json::from_slice(bytes).map_err(|_| ManifestError::InvalidJson)?;
    if manifest.schema != SCHEMA_ID {
        return Err(ManifestError::UnsupportedSchema);
    }
    if !valid_mod_id(&manifest.mod_id) {
        return Err(ManifestError::InvalidModId);
    }
    if !valid_text(&manifest.title, 80, false) {
        return Err(ManifestError::InvalidText("title"));
    }
    if !valid_text(&manifest.version, 32, true) {
        return Err(ManifestError::InvalidText("version"));
    }
    if !valid_text(&manifest.summary, 160, true) {
        return Err(ManifestError::InvalidText("summary"));
    }
    if manifest.items.len() > MAX_ITEMS {
        return Err(ManifestError::TooManyItems);
    }
    if manifest.actions.len() > MAX_ACTIONS {
        return Err(ManifestError::TooManyActions);
    }
    for item in &manifest.items {
        match item {
            CardItem::Stat { label, value } => {
                if !valid_text(label, 80, false) || !valid_text(value, 80, false) {
                    return Err(ManifestError::InvalidText("stat"));
                }
            }
            CardItem::Row {
                title,
                subtitle,
                pin,
            } => {
                if !valid_text(title, 80, false) || !valid_text(subtitle, 160, true) {
                    return Err(ManifestError::InvalidText("row"));
                }
                if let Some(p) = pin
                    && !valid_pin(p)
                {
                    return Err(ManifestError::InvalidCoordinates);
                }
            }
            CardItem::Station { name, genre } => {
                if !valid_text(name, 80, false) || !valid_text(genre, 40, true) {
                    return Err(ManifestError::InvalidText("station"));
                }
            }
        }
    }
    for action in &manifest.actions {
        match action {
            CardAction::PreviewPin { label, pin } => {
                if !valid_text(label, 80, false) {
                    return Err(ManifestError::InvalidText("action"));
                }
                if !valid_pin(pin) {
                    return Err(ManifestError::InvalidCoordinates);
                }
            }
            CardAction::OpenModRoute { label, route_id } => {
                if !valid_text(label, 80, false) {
                    return Err(ManifestError::InvalidText("action"));
                }
                if *route_id == 0 {
                    return Err(ManifestError::InvalidRouteId);
                }
            }
        }
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_manifest() {
        let json = br#"{
            "schema": "ifruit-card.v1",
            "mod_id": "vice-couriers",
            "title": "Vice Couriers",
            "version": "1.2.0",
            "summary": "Active deliveries",
            "items": [
                { "kind": "stat", "label": "Completed", "value": "14" },
                { "kind": "row", "title": "Ocean Dock", "subtitle": "$4200", "pin": { "x": 120.5, "y": -340.0 } },
                { "kind": "station", "name": "ViceDrive Night", "genre": "Synthwave" }
            ],
            "actions": [
                { "kind": "preview_pin", "label": "Preview drop", "pin": { "x": 120.5, "y": -340.0 } },
                { "kind": "open_mod_route", "label": "Open app", "route_id": 42 }
            ]
        }"#;
        let parsed = parse_manifest(json).unwrap();
        assert_eq!(parsed.mod_id, "vice-couriers");
        assert_eq!(parsed.items.len(), 3);
        assert_eq!(parsed.actions.len(), 2);
    }

    #[test]
    fn rejects_invalid_bounds_and_inputs() {
        assert_eq!(
            parse_manifest(&vec![b' '; MAX_MANIFEST_BYTES + 1]),
            Err(ManifestError::TooLarge)
        );
        assert_eq!(
            parse_manifest(br#"{"schema":"wrong","mod_id":"a","title":"A"}"#),
            Err(ManifestError::UnsupportedSchema)
        );
        assert_eq!(
            parse_manifest(br#"{"schema":"ifruit-card.v1","mod_id":"Bad!","title":"A"}"#),
            Err(ManifestError::InvalidModId)
        );
        assert_eq!(
            parse_manifest(br#"{"schema":"ifruit-card.v1","mod_id":"ok","title":"Bad\nTitle"}"#),
            Err(ManifestError::InvalidText("title"))
        );
        assert_eq!(
            parse_manifest(
                br#"{"schema":"ifruit-card.v1","mod_id":"ok","title":"A","actions":[{"kind":"preview_pin","label":"Go","pin":{"x":99999.0,"y":0.0}}]}"#
            ),
            Err(ManifestError::InvalidCoordinates)
        );
        let too_many_items = format!(
            r#"{{"schema":"ifruit-card.v1","mod_id":"ok","title":"A","items":[{}]}}"#,
            std::iter::repeat_n(r#"{"kind":"stat","label":"k","value":"v"}"#, MAX_ITEMS + 1)
                .collect::<Vec<_>>()
                .join(",")
        );
        assert_eq!(
            parse_manifest(too_many_items.as_bytes()),
            Err(ManifestError::TooManyItems)
        );
    }
}
