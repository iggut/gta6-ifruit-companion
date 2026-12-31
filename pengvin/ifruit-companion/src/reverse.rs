//! Private, single-writer Android display shared by both game ports.
use super::*;
use openh264::{decoder::Decoder, formats::YUVSource};
use std::io::Read as _;
use std::sync::{LazyLock, MutexGuard};

const LEASE: Duration = Duration::from_secs(3);
const QR_LIFE: Duration = Duration::from_secs(60);
const PIXELS: usize = 512 * 1024 * 4;
// Optional notification for a port with persistent mapped upload buffers.
// Only an owner ID crosses this boundary. The consumer rechecks the current
// revision instead of retaining pixels or queuing frames.
pub(crate) static VIDEO_READY: std::sync::OnceLock<fn(u64)> = std::sync::OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);
static TILE: LazyLock<Mutex<Tile>> = LazyLock::new(Default::default);
// Rebuild with rsvg-convert android_setup.svg | ffmpeg -i pipe:0 -pix_fmt rgba
// -f rawvideo pipe:1 and zlib.compress(raw,9).
static IDLE: LazyLock<Arc<[u8]>> = LazyLock::new(|| {
    let mut image = vec![0u8; PIXELS];
    flate2::read::ZlibDecoder::new(&include_bytes!("android_setup.z")[..])
        .read_exact(&mut image)
        .expect("embedded Android setup screen");
    image.into()
});

#[derive(Default)]
struct Tile {
    decoder: Option<Arc<Mutex<Option<Decoder>>>>,
    owner: u64,
    serial: u64,
    qr: u64,
    deadline: Option<Instant>,
    session: String,
    pixels: Option<Arc<[u8]>>,
    // Keep only the displaced picture, never a queue of pictures to present.
    spare: Option<Arc<[u8]>>,
}

impl Tile {
    #[cfg(any(windows, test))]
    fn draw_revision(&self, owner: u64) -> (u64, bool) {
        if owner == 0 || self.owner != owner {
            return (0, true);
        }
        (self.serial, self.pixels.is_none())
    }

    fn advance(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1).max(1);
        self.serial
    }
    fn reset(&mut self) {
        self.advance();
        self.pixels = None;
        self.spare = None;
        self.session.clear();
        self.decoder = None;
        self.deadline = None;
        self.qr = 0;
    }
    fn expire(&mut self, now: Instant) {
        if self.deadline.is_some_and(|t| t <= now) {
            self.reset();
        }
    }
    fn open(&mut self) -> u64 {
        if self.owner != 0 {
            return 0;
        }
        self.reset();
        self.owner = self.serial;
        self.owner
    }
    fn close(&mut self, id: u64) {
        if self.owner == id {
            self.reset();
            self.owner = 0;
        }
    }
    fn setup(&mut self, id: u64, now: Instant) {
        if id != 0 && self.owner == id && self.session.is_empty() {
            self.reset();
            self.qr = self.serial;
            self.deadline = Some(now + QR_LIFE);
        }
    }
    fn set_qr(&mut self, id: u64, pixels: Arc<[u8]>) -> bool {
        if id == 0 || self.qr != id {
            return false;
        }
        self.pixels = Some(pixels);
        self.advance();
        true
    }
    fn start(&mut self, id: &str, now: Instant) -> bool {
        if self.owner == 0 || !self.session.is_empty() {
            return false;
        }
        self.reset();
        self.session = id.to_owned();
        self.deadline = Some(now + LEASE);
        true
    }
    fn write(&mut self, id: &str, pixels: Option<Arc<[u8]>>, now: Instant) -> bool {
        if self.owner == 0 || self.session != id || id.is_empty() {
            return false;
        }
        self.deadline = Some(now + LEASE);
        if let Some(frame) = pixels {
            let displaced = self.pixels.replace(frame);
            self.spare = if self.decoder.is_some() {
                displaced
            } else {
                None
            };
            self.advance();
        }
        true
    }
}

fn tile() -> MutexGuard<'static, Tile> {
    let mut t = TILE.lock().unwrap_or_else(|e| e.into_inner());
    t.expire(Instant::now());
    t
}

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub(crate) fn open() -> u64 {
    let mut t = tile();
    let id = t.open();
    ACTIVE.store(true, Ordering::Release);
    id
}

pub(crate) fn close(id: u64) {
    let mut t = tile();
    t.close(id);
    ACTIVE.store(t.owner != 0, Ordering::Release);
}

pub(crate) fn setup(id: u64) {
    tile().setup(id, Instant::now());
}

pub(super) fn clear() {
    tile().reset();
}

#[cfg(windows)]
pub(crate) fn draw_revision(owner: u64) -> (u64, bool) {
    tile().draw_revision(owner)
}

pub(crate) fn frame(id: u64, previous: u64) -> Option<(u64, Arc<[u8]>)> {
    let t = tile();
    if id == 0 || t.owner != id || previous == t.serial {
        return None;
    }
    Some((t.serial, t.pixels.clone().unwrap_or_else(|| IDLE.clone())))
}

// A decoder belongs to a single uninterrupted sequence. Never apply the result
// of a slow decode after a close, JPEG fallback, or a new sender taking over.
fn decode(
    slot: &Mutex<Option<Decoder>>,
    body: &[u8],
    spare: Option<Arc<[u8]>>,
) -> Option<Arc<[u8]>> {
    let mut slot = slot.try_lock().ok()?;
    if slot.is_none() {
        *slot = Some(Decoder::new().ok()?);
    }
    let image = slot.as_mut()?.decode(body).ok()??;
    if image.dimensions() != (512, 1024) {
        return None;
    }
    // The previous upload may still hold a snapshot. Never overwrite its
    // pixels or wait for the script thread. Allocate on the decoder worker.
    let mut rgba = spare.unwrap_or_default();
    if rgba.len() != PIXELS || Arc::get_mut(&mut rgba).is_none() {
        rgba = std::iter::repeat_n(0u8, PIXELS).collect();
    }
    image.write_rgba8(Arc::get_mut(&mut rgba)?);
    Some(rgba)
}

async fn video(id: &str, body: Bytes) -> StatusCode {
    if body.is_empty() || body.len() > 512 * 1024 {
        return StatusCode::BAD_REQUEST;
    }
    let (decoder, spare) = {
        let mut t = tile();
        if id.is_empty() || t.session != id {
            return StatusCode::CONFLICT;
        }
        (
            t.decoder.get_or_insert_with(Default::default).clone(),
            t.spare.take(),
        )
    };
    let worker = decoder.clone();
    let result = tokio::task::spawn_blocking(move || decode(&worker, &body, spare)).await;
    let mut t = tile();
    if !t.decoder.as_ref().is_some_and(|d| Arc::ptr_eq(d, &decoder)) {
        return StatusCode::CONFLICT;
    }
    let Ok(Some(pixels)) = result else {
        t.decoder = None;
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    if t.write(id, Some(pixels), Instant::now()) {
        let owner = t.owner;
        drop(t);
        if let Some(notify) = VIDEO_READY.get() {
            notify(owner);
        }
        StatusCode::NO_CONTENT
    } else {
        StatusCode::CONFLICT
    }
}

// Only the embedded relay can reach this path via the private game socket.
// QR generations are local to one opening, never part of public status.
pub(super) async fn pending(State(bridge): State<Arc<Bridge>>, headers: HeaderMap) -> Response {
    if !bridge.raw_authorized(&headers, None) {
        return rejected();
    }
    tile().qr.to_string().into_response()
}

pub(super) async fn receive(
    State(bridge): State<Arc<Bridge>>,
    axum::extract::Path(action): axum::extract::Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !bridge.raw_authorized(&headers, None) {
        return rejected();
    }
    let id = headers
        .get("x-ifruit-share")
        .and_then(|s| s.to_str().ok())
        .unwrap_or("");
    if action == "avc" {
        return video(id, body).await.into_response();
    }
    if action == "paired" {
        // Check and remove the exact QR in one operation. Late redemption
        // cannot clear another pairing prompt or an active upload.
        let mut t = tile();
        if t.qr == 0 || id.parse::<u64>() != Ok(t.qr) || t.pixels.is_none() {
            return StatusCode::CONFLICT.into_response();
        }
        t.reset();
        return StatusCode::NO_CONTENT.into_response();
    }
    if action == "qr" {
        if body.len() != 432 * 432 {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let mut image = IDLE.to_vec();
        for (line, row) in body.as_chunks::<432>().0.iter().enumerate() {
            let start = ((line + 216) * 512 + 40) * 4;
            for (pixel, &value) in image[start..start + 432 * 4]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row)
            {
                pixel.copy_from_slice(&[value, value, value, 255]);
            }
        }
        return if tile().set_qr(id.parse().unwrap_or(0), image.into()) {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::CONFLICT
        }
        .into_response();
    }
    if !body.is_empty() && body.len() != PIXELS {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // Copy outside the mutex on the HTTP thread, never on a game tick.
    let pixels = (!body.is_empty()).then(|| Arc::<[u8]>::from(&body[..]));
    let mut t = tile();
    let now = Instant::now();
    let ok = if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        match action.as_str() {
            "start" if pixels.is_none() => t.start(id, now),
            "frame" => {
                if pixels.is_some() && t.session == id {
                    t.decoder = None;
                }
                t.write(id, pixels, now)
            }
            "stop" if t.session == id => {
                t.reset();
                true
            }
            _ => false,
        }
    } else {
        false
    };
    if ok && action == "start" {
        return (StatusCode::NO_CONTENT, [("x-ifruit-avc", "1")]).into_response();
    }
    if ok {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::CONFLICT
    }
    .into_response()
}

pub(super) async fn block_input(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if active() && req.method() == axum::http::Method::POST {
        return StatusCode::CONFLICT.into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avc_uses_reference_frames_and_checks_the_output_geometry() {
        use openh264::{encoder::Encoder, formats::YUVBuffer};
        let slot = Mutex::new(None);
        assert!(decode(&slot, b"not a frame", None).is_none());
        for width in [512, 256] {
            let mut encoder = Encoder::new().unwrap();
            for _ in 0..2 {
                let frame = encoder
                    .encode(&YUVBuffer::new(width, 1024))
                    .unwrap()
                    .to_vec();
                assert_eq!(
                    decode(&slot, &frame, None).map(|p| p.len()),
                    (width == 512).then_some(PIXELS)
                );
            }
        }
    }

    #[test]
    fn avc_reuses_only_exclusive_buffers_and_drops_them_at_close() {
        use openh264::{encoder::Encoder, formats::YUVBuffer};
        let slot = Mutex::new(None);
        let mut encoder = Encoder::new().unwrap();
        let mut next = || encoder.encode(&YUVBuffer::new(512, 1024)).unwrap().to_vec();
        let mut tile = Tile::default();
        let now = Instant::now();
        let owner = tile.open();
        assert!(tile.start("a", now));
        tile.decoder = Some(Default::default());
        let retained = decode(&slot, &next(), None).unwrap();
        assert!(tile.write("a", Some(retained.clone()), now));
        assert!(tile.write("a", decode(&slot, &next(), None), now));
        let fresh = decode(&slot, &next(), tile.spare.take()).unwrap();
        assert!(!Arc::ptr_eq(&retained, &fresh));
        let ptr = fresh.as_ptr();
        assert_eq!(decode(&slot, &next(), Some(fresh)).unwrap().as_ptr(), ptr);
        assert!(tile.write("a", Some(retained), now));
        assert!(tile.spare.is_some());
        tile.close(owner);
        assert!(tile.spare.is_none());
    }

    #[test]
    fn stop_and_expiry_advance_to_idle_without_closing_the_tile() {
        let mut tile = Tile::default();
        let now = Instant::now();
        let owner = tile.open();
        for expire in [false, true] {
            assert!(tile.start("a", now));
            assert!(tile.write("a", Some(Arc::from([1])), now));
            let (video, idle) = tile.draw_revision(owner);
            assert!(!idle);
            assert_ne!(video, 0);
            if expire {
                tile.expire(now + LEASE);
            } else {
                tile.reset();
            }
            let (cleared, idle) = tile.draw_revision(owner);
            assert!(idle);
            assert_ne!(cleared, video);
            assert_ne!(cleared, 0);
            assert_eq!(tile.draw_revision(owner + 1), (0, true));
        }
        tile.close(owner);
        assert_eq!(tile.draw_revision(owner), (0, true));
    }

    #[test]
    fn sessions_cannot_outlive_a_tile_or_replace_another_writer() {
        let mut tile = Tile::default();
        let now = Instant::now();
        assert!(!tile.start("a", now));
        let first = tile.open();
        assert_ne!(first, 0);
        assert_eq!(tile.open(), 0);
        assert!(tile.start("a", now));
        assert!(!tile.start("b", now));
        assert!(!tile.write("b", None, now));
        assert!(tile.write("a", Some(Arc::from([1])), now));
        tile.expire(now + LEASE);
        assert!(tile.pixels.is_none());
        assert!(!tile.write("a", None, now + LEASE));
        assert!(tile.start("b", now + LEASE));
        tile.close(first);
        let second = tile.open();
        tile.close(first);
        assert_ne!(second, first);
        assert_eq!(tile.owner, second);
        assert!(!tile.write("b", None, now + LEASE));
    }
    #[test]
    fn qr_and_share_are_mutually_exclusive() {
        let mut tile = Tile::default();
        let now = Instant::now();
        let owner = tile.open();
        tile.setup(owner, now);
        let id = tile.qr;
        assert_ne!(id, 0);
        assert!(tile.start("a", now));
        assert_eq!(tile.qr, 0);
        tile.setup(owner, now);
        assert_eq!(tile.qr, 0);
        assert!(!tile.set_qr(id, Arc::from([1])));
    }
}
