//! On-demand, read-only projections of installed PengVIn mods. No scripts are executed.
use crate::mod_manifest::{MAX_MANIFEST_BYTES, ModCardManifest, parse_manifest, valid_mod_id};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_CARDS: usize = 16;
const MAX_DIRECTORY_ENTRIES: usize = 256;

#[cfg(unix)]
struct CardDirectory(*mut libc::DIR);

#[cfg(unix)]
impl Drop for CardDirectory {
    fn drop(&mut self) {
        // SAFETY: fdopendir returned this owned directory stream.
        unsafe { libc::closedir(self.0) };
    }
}

#[cfg(unix)]
impl CardDirectory {
    fn open(path: &Path) -> Option<Self> {
        use std::os::fd::IntoRawFd;
        use std::os::unix::fs::OpenOptionsExt;
        let fd = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
            .ok()?
            .into_raw_fd();
        // SAFETY: fd refers to an open directory. fdopendir takes ownership on success.
        let dir = unsafe { libc::fdopendir(fd) };
        if dir.is_null() {
            // SAFETY: fdopendir failed and left ownership with us.
            unsafe { libc::close(fd) };
            return None;
        }
        Some(Self(dir))
    }

    fn next_name(&mut self) -> Option<&std::ffi::CStr> {
        // SAFETY: the stream is live. The returned name is borrowed until the next read.
        let entry = unsafe { libc::readdir(self.0).as_ref()? };
        Some(unsafe { std::ffi::CStr::from_ptr(entry.d_name.as_ptr()) })
    }

    fn read(&self, name: &std::ffi::CStr) -> Option<Vec<u8>> {
        use std::os::fd::FromRawFd;
        // SAFETY: the directory stream and NUL-terminated single-component name are live.
        let fd = unsafe {
            libc::openat(
                libc::dirfd(self.0),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return None;
        }
        // SAFETY: openat returned a fresh owned descriptor.
        read_bounded(unsafe { File::from_raw_fd(fd) }, MAX_MANIFEST_BYTES)
    }
}

fn read_bounded(file: File, limit: usize) -> Option<Vec<u8>> {
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut data).ok()?;
    (data.len() <= limit).then_some(data)
}

#[cfg(unix)]
fn log_rejections(count: usize) {
    static LAST_LOG: Mutex<Option<Instant>> = Mutex::new(None);
    if count == 0 {
        return;
    }
    let Some(host) = crate::host_handle() else {
        return;
    };
    let now = Instant::now();
    if let Ok(mut last) = LAST_LOG.lock() {
        if last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(60)) {
            return;
        }
        *last = Some(now);
        drop(last);
        host.log(
            pengvin_mod::LogLevel::Debug,
            &format!("iFruit: skipped {count} invalid companion card file(s)"),
        );
    }
}

#[cfg(not(unix))]
fn log_rejections(count: usize) {
    static LAST_LOG: Mutex<Option<Instant>> = Mutex::new(None);
    if count == 0 {
        return;
    }
    let now = Instant::now();
    if let Ok(mut last) = LAST_LOG.lock() {
        if last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(60)) {
            return;
        }
        *last = Some(now);
        drop(last);
        tracing::debug!("iFruit: skipped {count} invalid companion card file(s)");
    }
}

#[cfg(unix)]
fn load_custom_cards(root: &Path) -> Vec<ModCardManifest> {
    let Some(mut directory) = CardDirectory::open(&root.join("ifruit-cards")) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for _ in 0..MAX_DIRECTORY_ENTRIES {
        let Some(name) = directory.next_name() else {
            break;
        };
        if let Ok(name) = name.to_str()
            && name.strip_suffix(".json").is_some_and(valid_mod_id)
        {
            names.push(name.to_owned());
        }
    }
    names.sort_unstable();
    let mut cards = Vec::new();
    let mut rejected = 0;
    for name in names.into_iter().take(MAX_CARDS) {
        let filename = std::ffi::CString::new(name.as_str()).expect("validated filename");
        let card = directory
            .read(&filename)
            .and_then(|data| parse_manifest(&data).ok())
            .filter(|card| name.strip_suffix(".json") == Some(card.mod_id.as_str()));
        match card {
            Some(card) => cards.push(card),
            None => rejected += 1,
        }
    }
    log_rejections(rejected);
    cards
}

#[cfg(not(unix))]
fn load_custom_cards(root: &Path) -> Vec<ModCardManifest> {
    let dir = root.join("ifruit-cards");
    let Ok(meta) = dir.symlink_metadata() else {
        return Vec::new();
    };
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Vec::new();
    }
    let Ok(canon_dir) = dir.canonicalize() else {
        return Vec::new();
    };
    if !canon_dir.starts_with(root) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&canon_dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.take(MAX_DIRECTORY_ENTRIES).flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.strip_suffix(".json").is_some_and(valid_mod_id) {
            names.push(name);
        }
    }
    names.sort_unstable();
    let mut cards = Vec::new();
    let mut rejected = 0;
    for name in names.into_iter().take(MAX_CARDS) {
        let path = canon_dir.join(&name);
        let card = path
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && !m.file_type().is_symlink())
            .and_then(|_| path.canonicalize().ok())
            .filter(|p| p.starts_with(&canon_dir))
            .and_then(|p| File::open(p).ok())
            .and_then(|f| read_bounded(f, MAX_MANIFEST_BYTES))
            .and_then(|data| parse_manifest(&data).ok())
            .filter(|card| name.strip_suffix(".json") == Some(card.mod_id.as_str()));
        match card {
            Some(card) => cards.push(card),
            None => rejected += 1,
        }
    }
    log_rejections(rejected);
    cards
}

fn read(root: &Path, relative: &str) -> Option<String> {
    let path = root.join(relative);
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file()
        || metadata.len() > 262144
        || !path.canonicalize().ok()?.starts_with(root)
    {
        return None;
    }
    String::from_utf8(read_bounded(File::open(path).ok()?, 262144)?).ok()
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
    let mut snapshot = json!({"jobs":jobs,"lots":lots,"radio":radio});
    let cards = load_custom_cards(&root);
    if !cards.is_empty() {
        snapshot["cards"] = json!(cards);
    }
    snapshot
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
