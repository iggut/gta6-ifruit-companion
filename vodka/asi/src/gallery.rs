// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only Snapmatic photo gallery discovery for Windows runners.
//!
//! Scans known local save directories (up to depth 3) for `GA8*` and `GA411*`
//! save records and extracts their embedded JPEG payloads without touching
//! save files or requiring any external image decoding crate.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_PHOTOS: usize = 200;
const MIN_RECORD_BYTES: u64 = 1024;
const MAX_RECORD_BYTES: u64 = 8 * 1024 * 1024;
const MAX_JPEG_BYTES: usize = 4 * 1024 * 1024;
const MAX_WALK_DEPTH: usize = 3;

/// Metadata returned by `GET /api/gallery`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct PhotoMeta {
    pub name: String,
    pub mtime: u64,
    pub size: u64,
}

struct PhotoEntry {
    name: String,
    path: PathBuf,
    mtime_ns: u128,
    size: u64,
}

/// Validates a Snapmatic save record name (`GA8...` or `GA411...` with digits/underscores only).
pub fn is_valid_photo_name(name: &str) -> bool {
    let suffix = if let Some(rest) = name.strip_prefix("GA411") {
        rest
    } else if let Some(rest) = name.strip_prefix("GA8") {
        rest
    } else {
        return false;
    };
    !suffix.is_empty()
        && suffix.len() <= 48
        && suffix.bytes().all(|b| b.is_ascii_digit() || b == b'_')
}

/// Extracts the embedded JPEG payload from a `GA8*` / `GA411*` save record.
pub fn extract_jpeg(bytes: &[u8]) -> Option<&[u8]> {
    let start = bytes.windows(3).position(|w| w == [0xff, 0xd8, 0xff])?;
    let tail = &bytes[start..];
    if tail.len() < 64 {
        return None;
    }
    let end = tail
        .windows(2)
        .rposition(|w| w == [0xff, 0xd9])
        .map_or(tail.len(), |pos| pos + 2);
    if !(64..=MAX_JPEG_BYTES).contains(&end) {
        return None;
    }
    Some(&tail[..end])
}

// An explicit profile must never be mixed with a second installation.
fn save_roots() -> Vec<PathBuf> {
    let env = |key| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(custom) = env("IFRUIT_SAVES_DIR") {
        return vec![custom];
    }
    #[cfg(feature = "standalone")]
    {
        let storage = crate::runtime::title().storage;
        if storage.as_os_str().is_empty() {
            return Vec::new();
        }
        vec![storage]
    }
    #[cfg(not(feature = "standalone"))]
    {
        let exe = std::env::current_exe().ok();
        profile_roots(
            env("LARP_DATA_DIR"),
            exe.as_deref().and_then(Path::parent),
            env("LOCALAPPDATA"),
        )
    }
}

#[cfg(not(feature = "standalone"))]
pub(crate) fn profile_roots(
    data: Option<PathBuf>,
    app: Option<&Path>,
    local: Option<PathBuf>,
) -> Vec<PathBuf> {
    if let Some(root) = title_data_root(data, app, local.as_deref()) {
        return vec![root.join("7952987A").join("storage")];
    }
    // Older runners store loose photos directly under a saves directory.
    let mut roots = Vec::new();
    if let Some(dir) = app {
        roots.push(dir.join("saves"));
    }
    if let Some(base) = local {
        for name in ["larp", "Vodka", "VIctoryBogdy", "victory"] {
            roots.push(base.join(name).join("saves"));
        }
    }
    roots
}

// Vodka chooses the data directory before appending the title ID.
#[cfg(not(feature = "standalone"))]
fn title_data_root(
    data: Option<PathBuf>,
    app: Option<&Path>,
    local: Option<&Path>,
) -> Option<PathBuf> {
    data.or_else(|| app.map(|p| p.join("data")).filter(|p| p.is_dir()))
        .or_else(|| {
            local
                .map(|p| p.join("larp").join("data"))
                .filter(|p| p.is_dir())
        })
}

// Phone Wallpaper 1.0 expects the parent of the title directory, not a
// Companion gallery override or the older loose-photo saves directory.
#[cfg(all(not(feature = "standalone"), any(test, windows)))]
pub(crate) fn wallpaper_root(
    exe: &Path,
    configured: bool,
    data: Option<PathBuf>,
    local: Option<&Path>,
) -> Option<PathBuf> {
    let app = exe.parent()?;
    if configured
        || !exe.file_name()?.eq_ignore_ascii_case("vodka.exe")
        || !app.join("plugins/phone_background.asi").is_file()
        || !app.join("scripts/phone_background.luau").is_file()
    {
        return None;
    }
    let root = title_data_root(data, Some(app), local)?;
    root.join("7952987A")
        .join("storage")
        .is_dir()
        .then_some(root)
}

#[cfg(all(windows, not(feature = "standalone")))]
pub(crate) fn configure_wallpaper() -> bool {
    use std::{env, os::windows::ffi::OsStrExt};
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    let dir = |key| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let Some(root) = wallpaper_root(
        &exe,
        env::var_os("PHONE_ROLL_DIR").is_some(),
        dir("LARP_DATA_DIR"),
        dir("LOCALAPPDATA").as_deref(),
    ) else {
        return false;
    };
    // The plugin reads into a MAX_PATH buffer. Avoid relative paths that
    // could change when another plugin opens a file dialog.
    if !root.is_absolute() || root.as_os_str().encode_wide().count() >= 260 {
        return false;
    }
    let value: Vec<_> = root.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Both NUL-terminated UTF-16 strings live through this call.
    unsafe {
        windows_sys::Win32::System::Environment::SetEnvironmentVariableW(
            windows_sys::core::w!("PHONE_ROLL_DIR"),
            value.as_ptr(),
        ) != 0
    }
}

fn walk_dir(dir: &Path, depth: usize, out: &mut Vec<PhotoEntry>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        // Never follow symlinks outside save roots.
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            if depth < MAX_WALK_DEPTH {
                walk_dir(&path, depth + 1, out);
            }
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_valid_photo_name(name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let size = meta.len();
        if !(MIN_RECORD_BYTES..=MAX_RECORD_BYTES).contains(&size) {
            continue;
        }
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        out.push(PhotoEntry {
            name: name.to_owned(),
            path,
            mtime_ns,
            size,
        });
    }
}

fn collect_photos(roots: &[PathBuf]) -> Vec<PhotoEntry> {
    let mut found = Vec::new();
    let mut visited_roots = HashSet::new();
    for root in roots {
        if !root.is_dir() || !visited_roots.insert(root.clone()) {
            continue;
        }
        walk_dir(root, 0, &mut found);
    }
    // Newest first, then largest size, then path for stable ordering.
    found.sort_by(|a, b| {
        b.mtime_ns
            .cmp(&a.mtime_ns)
            .then_with(|| b.size.cmp(&a.size))
            .then_with(|| b.path.cmp(&a.path))
    });
    let mut seen = HashSet::new();
    found.retain(|entry| seen.insert(entry.name.clone()));
    found.truncate(MAX_PHOTOS);
    found
}

/// Lists up to 200 Snapmatic photos for `GET /api/gallery`.
pub fn api_list() -> Vec<PhotoMeta> {
    collect_photos(&save_roots())
        .into_iter()
        .map(|entry| PhotoMeta {
            name: entry.name,
            mtime: (entry.mtime_ns / 1_000_000_000) as u64,
            size: entry.size,
        })
        .collect()
}

/// Reads the JPEG bytes for one validated Snapmatic photo name.
pub fn api_read_jpeg(name: &str) -> Option<Vec<u8>> {
    if !is_valid_photo_name(name) {
        return None;
    }
    let entry = collect_photos(&save_roots())
        .into_iter()
        .find(|p| p.name == name)?;
    let meta = fs::metadata(&entry.path).ok()?;
    if !meta.is_file() || meta.len() > MAX_RECORD_BYTES {
        return None;
    }
    let bytes = fs::read(&entry.path).ok()?;
    extract_jpeg(&bytes).map(|slice| slice.to_vec())
}
