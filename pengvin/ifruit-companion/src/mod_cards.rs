//! On-demand, read-only projections of installed PengVIn mods. No scripts are executed.
use serde_json::{Value, json};
use std::{io::Read, path::Path};

fn read(root: &Path, relative: &str) -> Option<String> {
    let path = root.join(relative);
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file()
        || metadata.len() > 262144
        || !path.canonicalize().ok()?.starts_with(root)
    {
        return None;
    }
    let mut data = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(262145)
        .read_to_string(&mut data)
        .ok()?;
    (data.len() <= 262144).then_some(data)
}

fn label(value: &str) -> Option<&str> {
    let s = value.trim();
    (!s.is_empty() && s.len() <= 80 && !s.chars().any(char::is_control)).then_some(s)
}

fn contractor(data: &str) -> Option<Value> {
    let state: Value = serde_json::from_str(data).ok()?;
    let career = state.get("career")?;
    let mut card = json!({});
    for field in ["done", "failed", "earned", "owed", "streak", "sa"] {
        if let Some(n) = career[field].as_u64().filter(|n| *n <= 1_000_000_000_000) {
            card[field] = json!(n);
        }
    }
    if let Some(code) = state["last"]["code"].as_str().and_then(label) {
        card["last"] = json!(code);
    }
    card.get("done").map(|_| card.clone())
}

fn garages(data: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut name = None;
    let mut price = None;
    let mut slots = false;
    for raw in data
        .lines()
        .skip_while(|line| line.trim() != "lots = {")
        .skip(1)
    {
        let line = raw.split("--").next().unwrap_or("").trim();
        if let Some(text) = line
            .strip_prefix("name = \"")
            .and_then(|s| s.strip_suffix("\","))
        {
            name = label(text);
            price = None;
            slots = false;
        } else if let Some(amount) = line.strip_prefix("price = ") {
            price = amount.trim_end_matches(',').parse::<u32>().ok();
        } else if line == "slots = {" {
            slots = true;
        } else if slots && !line.is_empty() {
            slots = false;
            let (Some(title), Some(cost), Some(coords)) =
                (name.take(), price, line.strip_prefix('{'))
            else {
                continue;
            };
            let mut nums = coords.split(',').map(|s| s.trim().parse::<f64>());
            if let (Some(Ok(x)), Some(Ok(y))) = (nums.next(), nums.next())
                && (-10500.0..=8000.0).contains(&x)
                && (-9000.0..=10500.0).contains(&y)
            {
                rows.push(json!({"name":title,"price":cost,"x":x,"y":y}));
                if rows.len() == 32 {
                    break;
                }
            }
        }
    }
    rows
}

fn stations(data: &str) -> Option<Vec<Value>> {
    let parsed: Value = serde_json::from_str(data).ok()?;
    Some(
        parsed
            .as_array()?
            .iter()
            .filter_map(|item| {
                let name = label(item["name"].as_str()?)?;
                let genre = item["genre"].as_str().and_then(label).unwrap_or("");
                Some(json!({"name":name,"genre":genre}))
            })
            .take(48)
            .collect(),
    )
}

pub(super) fn snapshot(dir: &Path) -> Value {
    let Ok(root) = dir.canonicalize() else {
        return json!({});
    };
    let jobs = read(&root, "vise/scripts/.data/contractor.json").and_then(|s| contractor(&s));
    let lots = read(&root, "vise/scripts/lib/real_garages_data.luau").map(|s| garages(&s));
    let radio = read(&root, "vicedrive/stations.json").and_then(|s| stations(&s));
    json!({"jobs":jobs,"lots":lots,"radio":radio})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_project_supported_fields() {
        assert_eq!(
            contractor(r#"{"career":{"done":2,"other":"x"},"options":true}"#),
            Some(json!({"done":2}))
        );
        assert_eq!(
            stations(r#"[{"name":"City","url":"private"}]"#),
            Some(vec![json!({"name":"City","genre":""})])
        );
        assert!(contractor("{}").is_none());
    }
    #[test]
    fn one_valid_first_bay_per_lot() {
        let sample = "lots = {\nname = \"Park\",\nprice = 800, -- cost\nslots = {\n-- first\n{ 12, -34, 0 },\n{ 88, 21, 0 },";
        assert_eq!(
            garages(sample),
            vec![json!({"name":"Park","price":800,"x":12.0,"y":-34.0})]
        );
        assert!(garages(&sample.replace("12,", "99999,")).is_empty());
    }
}
