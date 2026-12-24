//! The Gallery app's photo card, and a small photo browser on top of it.
//!
//! The phone camera saves its photos as `GA8…` records beside the save (each an `ASAV` header
//! holding a square JPEG), and the title's Gallery app draws one card with a grey placeholder in
//! this build. While that placeholder is on the phone screen the mod paints the newest photo over
//! it (the title's own picture for the in-game phone, and the frames sent to the app), and lets
//! the finger browse every photo the phone has taken:
//!
//! - tap the card: open the photo full screen; tap again: back to the card
//! - swipe left / right: next / previous photo (newest first), in the card or full screen
//!
//! The title's Gallery app has no widgets for any of that, so the touches on this screen are
//! taken by [`touch`] instead of the widget touch layer.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};

use pengvin_mod::Host;
use pengvin_mod::screens::ScreenPoint;

/// The placeholder box on the 512x1024 phone screen: (x, y, width, height).
pub const RECT: (u32, u32, u32, u32) = (34, 43, 444, 501);
const PW: usize = 444;
const PH: usize = 501;
const SCREEN_W: usize = 512;
const SCREEN_H: usize = 1024;
/// Where the square photo sits in the full-screen view.
const FULL_SIDE: usize = SCREEN_W;
const FULL_Y: usize = (SCREEN_H - FULL_SIDE) / 2;
/// The full-screen view's background.
const BG: [u8; 4] = [10, 10, 16, 255];

/// The colours of the empty card: the grey placeholder and the card's white beside it.
const GREY: [u8; 3] = [193, 196, 201];
const WHITE: [u8; 3] = [250, 250, 250];
const TOLERANCE: u8 = 12;
/// How long after a placeholder read the gallery still counts as on screen.
const SEEN_MS: u64 = 800;

struct Photo {
    path: PathBuf,
    stamp: (u128, u64),
}

struct Decoded {
    stamp: (u128, u64),
    /// The photo fitted to the card box.
    card: Vec<u8>,
    /// The photo as a square at screen width (for the full-screen view).
    full: Vec<u8>,
}

struct Gallery {
    photos: Vec<Photo>,
    checked_ms: u64,
    /// 0 = newest.
    index: usize,
    fullscreen: bool,
    /// When the title last drew the gallery placeholder.
    last_seen_ms: u64,
    /// Finger down position (normalized phone screen).
    down: Option<(f32, f32)>,
    decoded: Option<Decoded>,
    /// (handle, index, fullscreen, newest stamp) of the paint that is registered.
    painted: Option<(u64, usize, bool, (u128, u64))>,
}

const fn empty_gallery() -> Gallery {
    Gallery {
        photos: Vec::new(),
        checked_ms: 0,
        index: 0,
        fullscreen: false,
        last_seen_ms: 0,
        down: None,
        decoded: None,
        painted: None,
    }
}

static GALLERY: Mutex<Gallery> = Mutex::new(empty_gallery());

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn saves_dir_from(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    if let Some(data) = xdg_data_home.filter(|s| !s.is_empty()) {
        let path = Path::new(data).join("PengVIn/saves");
        if path.is_dir() {
            return Some(path);
        }
    }
    if let Some(home) = home.filter(|s| !s.is_empty()) {
        let path = Path::new(home).join(".local/share/PengVIn/saves");
        if path.is_dir() {
            return Some(path);
        }
    }
    None
}

fn saves_dir() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_DATA_HOME").ok();
    let home = std::env::var("HOME").ok();
    saves_dir_from(xdg.as_deref(), home.as_deref())
}

/// Every phone photo, newest first.
fn list_photos() -> Vec<Photo> {
    let Some(saves) = saves_dir() else {
        return Vec::new();
    };
    let mut photos = Vec::new();
    for title in fs::read_dir(&saves).into_iter().flatten().flatten() {
        let storage = title.path().join("storage");
        let Ok(entries) = fs::read_dir(&storage) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !(name.starts_with("GA8")
                && name[3..].bytes().all(|b| b.is_ascii_digit() || b == b'_'))
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            photos.push(Photo {
                path: entry.path(),
                stamp: (modified, meta.len()),
            });
        }
    }
    // Newest first; the path breaks ties (the record's own name carries its sequence number).
    photos.sort_by(|a, b| {
        b.stamp
            .0
            .cmp(&a.stamp.0)
            .then_with(|| b.stamp.1.cmp(&a.stamp.1))
            .then_with(|| b.path.cmp(&a.path))
    });
    photos
}

/// Decodes a GA8 record's JPEG into the card (covered and centred) and the square full image.
fn decode_photo(path: &Path) -> Option<(Vec<u8>, Vec<u8>)> {
    let bytes = fs::read(path).ok()?;
    let start = bytes.windows(3).position(|w| w == [0xff, 0xd8, 0xff])?;
    let img = image::load_from_memory_with_format(&bytes[start..], image::ImageFormat::Jpeg)
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width().max(1), img.height().max(1));
    // Card: scale to cover 444x501 and centre-crop.
    let scale = ((PW as f32) / (w as f32)).max((PH as f32) / (h as f32));
    let sw = ((w as f32 * scale).ceil() as u32).max(PW as u32);
    let sh = ((h as f32 * scale).ceil() as u32).max(PH as u32);
    let scaled = image::imageops::resize(&img, sw, sh, image::imageops::FilterType::Triangle);
    let cx = (sw as usize).saturating_sub(PW) / 2;
    let cy = (sh as usize).saturating_sub(PH) / 2;
    let card = image::imageops::crop_imm(&scaled, cx as u32, cy as u32, PW as u32, PH as u32)
        .to_image()
        .into_raw();
    let full = image::imageops::resize(
        &img,
        FULL_SIDE as u32,
        FULL_SIDE as u32,
        image::imageops::FilterType::Triangle,
    )
    .into_raw();
    Some((card, full))
}

impl Gallery {
    fn newest_stamp(&self) -> (u128, u64) {
        self.photos.first().map_or((0, 0), |p| p.stamp)
    }

    /// Checks whether a photo listing refresh is due (at most once a second).
    fn needs_refresh(&self, now: u64) -> bool {
        self.checked_ms == 0 || now.saturating_sub(self.checked_ms) >= 1000
    }

    /// Stores a photo list fetched off-lock.
    fn apply_photos(&mut self, now: u64, photos: Vec<Photo>) {
        self.checked_ms = now;
        let same = photos.len() == self.photos.len()
            && photos
                .iter()
                .zip(&self.photos)
                .all(|(a, b)| a.stamp == b.stamp && a.path == b.path);
        if !same {
            self.photos = photos;
            self.decoded = None;
            self.painted = None;
            if self.index >= self.photos.len() {
                self.index = self.photos.len().saturating_sub(1);
            }
        }
    }

    /// Returns `(path, stamp)` if the photo at the current index needs decoding off-lock.
    fn decode_request(&self) -> Option<(PathBuf, (u128, u64))> {
        let index = self.index.min(self.photos.len().checked_sub(1)?);
        let photo = &self.photos[index];
        let need = self.decoded.as_ref().is_none_or(|d| d.stamp != photo.stamp);
        need.then(|| (photo.path.clone(), photo.stamp))
    }

    /// The whole 512x1024 full-screen view: dark background, photo centred.
    fn fullscreen_frame(&self) -> Option<Vec<u8>> {
        let decoded = self.decoded.as_ref()?;
        let mut frame = vec![0u8; SCREEN_W * SCREEN_H * 4];
        frame.as_chunks_mut::<4>().0.fill(BG);
        let row_bytes = FULL_SIDE * 4;
        for y in 0..FULL_SIDE {
            let src = y * row_bytes;
            let dst = ((FULL_Y + y) * SCREEN_W) * 4;
            frame[dst..dst + row_bytes].copy_from_slice(&decoded.full[src..src + row_bytes]);
        }
        Some(frame)
    }

    fn reset_view(&mut self) {
        if self.fullscreen || self.index != 0 {
            self.fullscreen = false;
            self.index = 0;
            self.painted = None;
        }
    }
}

fn near(src: &[u8], x: usize, y: usize, want: [u8; 3]) -> bool {
    let o = (y * SCREEN_W + x) * 4;
    let tol = i32::from(TOLERANCE);
    (0..3).all(|c| (i32::from(src[o + c]) - i32::from(want[c])).abs() <= tol)
}

fn is_placeholder(src: &[u8]) -> bool {
    src.len() == SCREEN_W * SCREEN_H * 4
        && near(src, 100, 200, GREY)
        && near(src, 400, 400, GREY)
        && near(src, 256, 620, WHITE)
}

fn points() -> [ScreenPoint; 2] {
    [
        ScreenPoint {
            x: 100,
            y: 200,
            colour: GREY,
            tolerance: TOLERANCE,
        },
        ScreenPoint {
            x: 400,
            y: 400,
            colour: GREY,
            tolerance: TOLERANCE,
        },
    ]
}

/// Refreshes the photo list and decodes the selected photo off-lock on the encoder thread.
fn refresh_and_decode_off_lock(now: u64, mark_seen: bool) {
    let need_refresh = {
        let mut g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
        if mark_seen {
            g.last_seen_ms = now;
        }
        g.needs_refresh(now)
    };
    if need_refresh {
        let photos = list_photos();
        GALLERY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .apply_photos(now, photos);
    }
    let request = {
        let g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
        if g.last_seen_ms == 0 || now.saturating_sub(g.last_seen_ms) > SEEN_MS {
            None
        } else {
            g.decode_request()
        }
    };
    if let Some((path, stamp)) = request
        && let Some((card, full)) = decode_photo(&path)
    {
        let mut g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
        if g.photos
            .get(g.index.min(g.photos.len().saturating_sub(1)))
            .is_some_and(|p| p.stamp == stamp)
        {
            g.decoded = Some(Decoded { stamp, card, full });
        }
    }
}

/// Ensures the currently selected Gallery photo is decoded on the encoder thread so touch
/// switches update the in-game paint even when the title screen is static.
pub fn prepare_if_needed() {
    let now = now_ms();
    let active = {
        let g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
        g.last_seen_ms != 0 && now.saturating_sub(g.last_seen_ms) <= SEEN_MS
    };
    if active {
        refresh_and_decode_off_lock(now, false);
    }
}

/// Composites the gallery's picture over the title's frame `src` into `dst`: the photo card, or
/// the full-screen photo view. True when the screen is the Gallery placeholder.
/// Runs on the `ifruit-jpeg` encoder thread (never on a title callback).
pub fn overlay(src: &[u8], dst: &mut Vec<u8>) -> bool {
    if !is_placeholder(src) {
        return false;
    }
    let now = now_ms();
    refresh_and_decode_off_lock(now, true);
    let g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
    if g.photos.is_empty() {
        return true;
    }
    let index = g.index.min(g.photos.len() - 1);
    let want_stamp = g.photos[index].stamp;
    let Some(decoded) = g.decoded.as_ref().filter(|d| d.stamp == want_stamp) else {
        return true;
    };
    if g.fullscreen {
        if let Some(frame) = g.fullscreen_frame() {
            dst.clear();
            dst.extend_from_slice(&frame);
        }
    } else {
        dst.clear();
        dst.extend_from_slice(src);
        let (x0, y0, ..) = RECT;
        for row in 0..PH {
            let s = row * PW * 4;
            let d = ((y0 as usize + row) * SCREEN_W + x0 as usize) * 4;
            dst[d..d + PW * 4].copy_from_slice(&decoded.card[s..s + PW * 4]);
        }
    }
    true
}

/// Drop an interrupted gesture without opening a photo or changing the selection.
pub(crate) fn cancel_touch() {
    GALLERY.lock().unwrap_or_else(|e| e.into_inner()).down = None;
}

/// A touch on the phone screen while the Gallery app is up: tap the card for the full-screen
/// photo (tap again to go back), swipe left/right for the next/previous photo. True when the
/// touch was the gallery's (the caller then leaves the widget touch layer alone).
pub fn touch(x: f32, y: f32, down: bool) -> bool {
    let now = now_ms();
    let mut g = GALLERY.lock().unwrap_or_else(|e| e.into_inner());
    // Only once the title has actually drawn the Gallery placeholder (last_seen_ms is 0 until
    // then; now_ms() itself starts near 0, so an unset stamp must not read as "just seen").
    if g.last_seen_ms == 0 || now.saturating_sub(g.last_seen_ms) > SEEN_MS || g.photos.is_empty() {
        return false;
    }
    if down {
        if g.down.is_none() {
            g.down = Some((x, y));
        }
        return true;
    }
    let Some((sx, sy)) = g.down.take() else {
        return true;
    };
    let (dx, dy) = (x - sx, y - sy);
    if dx.abs() >= 0.12 && dx.abs() > dy.abs() {
        // Swipe: left goes to the next (older) photo, right to the previous (newer) one.
        if dx < 0.0 {
            if g.index + 1 < g.photos.len() {
                g.index += 1;
            }
        } else if g.index > 0 {
            g.index -= 1;
        }
        g.decoded = None;
        g.painted = None;
    } else if dx.abs() < 0.10 && dy.abs() < 0.10 {
        if g.fullscreen {
            g.fullscreen = false;
        } else if x >= RECT.0 as f32 / SCREEN_W as f32
            && x <= (RECT.0 + RECT.2) as f32 / SCREEN_W as f32
            && y >= RECT.1 as f32 / SCREEN_H as f32
            && y <= (RECT.1 + RECT.3) as f32 / SCREEN_H as f32
        {
            g.fullscreen = true;
        } else {
            return true;
        }
        g.painted = None;
    }
    true
}

/// Keeps the title's Gallery screen painted with the photo the finger is on (`paint_when` makes
/// it come and go with the placeholder card). Non-blocking on the script thread: never performs
/// filesystem scans or JPEG decoding here.
pub fn paint_if_needed(host: &Host, handle: u64) {
    let now = now_ms();
    let Ok(mut g) = GALLERY.try_lock() else {
        return;
    };
    if g.last_seen_ms == 0 {
        return;
    }
    if now.saturating_sub(g.last_seen_ms) > SEEN_MS {
        g.reset_view();
        return;
    }
    if g.photos.is_empty() {
        return;
    }
    let index = g.index.min(g.photos.len() - 1);
    let want_stamp = g.photos[index].stamp;
    let fullscreen = g.fullscreen;
    let key = (handle, index, fullscreen, g.newest_stamp());
    if g.painted == Some(key) {
        return;
    }
    if !g.decoded.as_ref().is_some_and(|d| d.stamp == want_stamp) {
        return;
    }
    let (rect, pixels) = if fullscreen {
        (
            (0u32, 0u32, SCREEN_W as u32, SCREEN_H as u32),
            g.fullscreen_frame().unwrap_or_default(),
        )
    } else {
        (
            RECT,
            g.decoded
                .as_ref()
                .map(|d| d.card.clone())
                .unwrap_or_default(),
        )
    };
    drop(g);
    let points = points();
    let (x, y, w, h) = rect;
    if host
        .screens()
        .paint_when(handle, 0, (x, y, w, h), &pixels, 0, &points, 2)
        && let Ok(mut g) = GALLERY.try_lock()
        && g.index.min(g.photos.len().saturating_sub(1)) == index
        && g.fullscreen == fullscreen
    {
        g.painted = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_dir_prefers_xdg_data_home_over_home() {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("ifruit-gallery-xdg-{}-{nanos}", std::process::id()));
        let xdg = base.join("xdg");
        let home = base.join("home");
        let xdg_saves = xdg.join("PengVIn/saves");
        let home_saves = home.join(".local/share/PengVIn/saves");
        fs::create_dir_all(&xdg_saves).unwrap();
        fs::create_dir_all(&home_saves).unwrap();

        assert_eq!(saves_dir_from(xdg.to_str(), home.to_str()), Some(xdg_saves));
        assert_eq!(
            saves_dir_from(Some(""), home.to_str()),
            Some(home_saves.clone())
        );
        assert_eq!(saves_dir_from(None, home.to_str()), Some(home_saves));

        let _ = fs::remove_dir_all(&base);
    }
}
