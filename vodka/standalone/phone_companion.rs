//! Phone Companion: 1:1 D3D12 render-target capture and fast baseline JPEG
//! frame publisher for streaming the in-game phone screen to a physical phone.
//!
//! Adapted from lethaltoast's FruitBowl iFruit Companion Vodka capture bridge.
//! Original source: <https://github.com/lethaltoast/FruitBowl/blob/1214a97505f573a2695a882b3e421761baaaf127/FruitBowl/vodka-bridge/phone_companion.rs>.
//!
//! Zero-overhead when idle: a single `AtomicBool` check gates render-target
//! observation in `draw.rs` and GPU readback in `host.rs`.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Capture modes selectable from Kerosene or the companion API.
pub const MODE_AUTO_RT: u32 = 0;
pub const MODE_MANUAL_RT: u32 = 1;
pub const MODE_HUD_CROP: u32 = 2;

static UNLOCKED: AtomicBool = AtomicBool::new(false);
static PHONE_VISIBLE: AtomicBool = AtomicBool::new(false);
static VIEWFINDER: AtomicBool = AtomicBool::new(false);
static MANUAL_VIEWFINDER: AtomicBool = AtomicBool::new(false);
static AUTO_VIEWFINDER: AtomicBool = AtomicBool::new(true);
static SHOW_ON_BOTH: AtomicBool = AtomicBool::new(false);
static CAPTURE_MODE: AtomicU32 = AtomicU32::new(MODE_AUTO_RT);
static MANUAL_RT_IDX: AtomicU32 = AtomicU32::new(0);
static LAST_RT_COUNT: AtomicU32 = AtomicU32::new(0);
static ACTIVE_CLIENTS: AtomicU32 = AtomicU32::new(0);
static LAST_W: AtomicU32 = AtomicU32::new(0);
static LAST_H: AtomicU32 = AtomicU32::new(0);
static SEEN_SINCE_UNLOCK: AtomicBool = AtomicBool::new(false);
static FORCE_PUBLISH: AtomicBool = AtomicBool::new(true);

static UNLOCK_MS: AtomicU64 = AtomicU64::new(0);
static LAST_PORTRAIT_DRAW_MS: AtomicU64 = AtomicU64::new(0);
static LAST_SELECT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_BACK_MS: AtomicU64 = AtomicU64::new(0);
static BACK_GRACE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

static DIAG_VF_ACTIVE_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_VF_FAIL_LOGGED: AtomicBool = AtomicBool::new(false);

/// Monotonic milliseconds since first call, always >= 1 (0 means "never").
#[inline]
fn mono_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// Record a Select / A press from the webphone UI.
pub fn notify_select_pressed() {
    LAST_SELECT_MS.store(mono_ms(), Ordering::Relaxed);
}

/// Record a Select / A press from the webphone UI (legacy alias).
pub fn note_select_pressed() {
    notify_select_pressed();
}

/// Record a Back / B press from the webphone UI.
/// If Camera/Waink viewfinder mode is active, exits viewfinder and grants a
/// 1.5s grace period for the portrait phone RT to reappear without locking out.
pub fn notify_back_pressed() {
    let now = mono_ms();
    LAST_BACK_MS.store(now, Ordering::Relaxed);
    if VIEWFINDER.swap(false, Ordering::Relaxed) {
        MANUAL_VIEWFINDER.store(false, Ordering::Relaxed);
        BACK_GRACE_UNTIL_MS.store(now.saturating_add(1500), Ordering::Relaxed);
        PHONE_VISIBLE.store(true, Ordering::Relaxed);
        DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
        tracing::info!("iFruit companion: exiting viewfinder via Back/B (1.5s grace period)");
    }
}

/// Record a Back / B press from the webphone UI (legacy alias).
pub fn note_back_pressed() {
    notify_back_pressed();
}

/// Record a physical controller A (Cross) press edge from `larp-hle::gameinput`.
pub fn notify_controller_a_pressed() {
    notify_select_pressed();
}

/// Record a physical controller B (Circle) press edge from `larp-hle::gameinput`.
pub fn notify_controller_b_pressed() {
    notify_back_pressed();
}

pub fn is_viewfinder_mode() -> bool {
    VIEWFINDER.load(Ordering::Relaxed)
}

pub fn is_viewfinder() -> bool {
    is_viewfinder_mode()
}

pub fn set_viewfinder_mode(v: bool) {
    let now = mono_ms();
    let was = VIEWFINDER.swap(v, Ordering::Relaxed);
    MANUAL_VIEWFINDER.store(v, Ordering::Relaxed);
    if was != v {
        FORCE_PUBLISH.store(true, Ordering::Relaxed);
    }
    if v {
        PHONE_VISIBLE.store(true, Ordering::Relaxed);
        BACK_GRACE_UNTIL_MS.store(0, Ordering::Relaxed);
        if !was {
            DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
        }
    } else if was {
        // Grant a 1.5s grace period when leaving viewfinder so the phone RT can return.
        BACK_GRACE_UNTIL_MS.store(now.saturating_add(1500), Ordering::Relaxed);
        DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
    }
}

pub fn set_viewfinder(v: bool) {
    set_viewfinder_mode(v);
}

pub fn is_auto_viewfinder() -> bool {
    AUTO_VIEWFINDER.load(Ordering::Relaxed)
}

pub fn set_auto_viewfinder(v: bool) {
    AUTO_VIEWFINDER.store(v, Ordering::Relaxed);
}

/// High-level companion mode for `/api/status` and UI contextual controls.
pub fn phone_mode() -> &'static str {
    if !is_unlocked() {
        "locked"
    } else if is_viewfinder_mode() {
        "camera"
    } else {
        "phone"
    }
}

/// Fast check called on every `OMSetRenderTargets` and `present`.
#[inline]
pub fn is_capturing() -> bool {
    UNLOCKED.load(Ordering::Relaxed) && ACTIVE_CLIENTS.load(Ordering::Relaxed) > 0
}

/// True only while the relevant surface is actively being drawn.
pub fn interactive() -> bool {
    if VIEWFINDER.load(Ordering::Relaxed) {
        return true;
    }
    let last = LAST_PORTRAIT_DRAW_MS.load(Ordering::Relaxed);
    last != 0 && mono_ms().saturating_sub(last) < 140
}

pub fn is_unlocked() -> bool {
    UNLOCKED.load(Ordering::Relaxed)
}

pub fn is_phone_visible() -> bool {
    PHONE_VISIBLE.load(Ordering::Relaxed)
}

pub fn set_unlocked(v: bool) {
    UNLOCKED.store(v, Ordering::Relaxed);
    if v {
        FORCE_PUBLISH.store(true, Ordering::Relaxed);
        SEEN_SINCE_UNLOCK.store(false, Ordering::Relaxed);
        VIEWFINDER.store(false, Ordering::Relaxed);
        MANUAL_VIEWFINDER.store(false, Ordering::Relaxed);
        UNLOCK_MS.store(mono_ms(), Ordering::Relaxed);
        LAST_PORTRAIT_DRAW_MS.store(0, Ordering::Relaxed);
        BACK_GRACE_UNTIL_MS.store(0, Ordering::Relaxed);
        DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
        DIAG_VF_FAIL_LOGGED.store(false, Ordering::Relaxed);
    } else {
        PHONE_VISIBLE.store(false, Ordering::Relaxed);
        SEEN_SINCE_UNLOCK.store(false, Ordering::Relaxed);
        VIEWFINDER.store(false, Ordering::Relaxed);
        MANUAL_VIEWFINDER.store(false, Ordering::Relaxed);
        BACK_GRACE_UNTIL_MS.store(0, Ordering::Relaxed);
        DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
    }
}

pub fn show_on_both() -> bool {
    SHOW_ON_BOTH.load(Ordering::Relaxed)
}

pub fn set_show_on_both(v: bool) {
    SHOW_ON_BOTH.store(v, Ordering::Relaxed);
}

pub fn capture_mode() -> u32 {
    CAPTURE_MODE.load(Ordering::Relaxed)
}

pub fn set_capture_mode(mode: u32) {
    CAPTURE_MODE.store(mode.min(MODE_HUD_CROP), Ordering::Relaxed);
}

pub fn cycle_rt() -> u32 {
    let count = LAST_RT_COUNT.load(Ordering::Relaxed).max(1);
    let prev = MANUAL_RT_IDX.fetch_add(1, Ordering::Relaxed);
    let next = (prev + 1) % count;
    MANUAL_RT_IDX.store(next, Ordering::Relaxed);
    CAPTURE_MODE.store(MODE_MANUAL_RT, Ordering::Relaxed);
    next
}

pub fn rt_info() -> (u32, u32, u32, u32) {
    (
        MANUAL_RT_IDX.load(Ordering::Relaxed),
        LAST_RT_COUNT.load(Ordering::Relaxed),
        LAST_W.load(Ordering::Relaxed),
        LAST_H.load(Ordering::Relaxed),
    )
}

pub fn client_connected() {
    FORCE_PUBLISH.store(true, Ordering::Relaxed);
    ACTIVE_CLIENTS.fetch_add(1, Ordering::Relaxed);
}

pub fn client_disconnected() {
    ACTIVE_CLIENTS
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_sub(1)))
        .ok();
}

pub fn active_clients() -> u32 {
    ACTIVE_CLIENTS.load(Ordering::Relaxed)
}

/// Latest encoded JPEG frame shared with HTTP MJPEG clients.
struct FrameBus {
    state: Mutex<(u64, Arc<Vec<u8>>)>,
    notify: Condvar,
}

fn frame_bus() -> &'static FrameBus {
    static BUS: OnceLock<FrameBus> = OnceLock::new();
    BUS.get_or_init(|| FrameBus {
        state: Mutex::new((0, Arc::new(Vec::new()))),
        notify: Condvar::new(),
    })
}

pub fn publish_jpeg(jpeg: Vec<u8>) {
    {
        static PUBLISHED: AtomicBool = AtomicBool::new(false);
        if !PUBLISHED.swap(true, Ordering::Relaxed) {
            tracing::info!(len = jpeg.len(), "iFruit companion: first JPEG published");
        }
    }
    let bus = frame_bus();
    let mut guard = bus.state.lock().unwrap_or_else(|e| e.into_inner());
    guard.0 = guard.0.wrapping_add(1);
    guard.1 = Arc::new(jpeg);
    bus.notify.notify_all();
}

/// Wait for a frame newer than `last_seq`, timing out after `timeout_ms`.
pub fn wait_frame(last_seq: u64, timeout_ms: u64) -> Option<(u64, Arc<Vec<u8>>)> {
    let bus = frame_bus();
    let guard = bus.state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.0 != last_seq && !guard.1.is_empty() {
        return Some((guard.0, Arc::clone(&guard.1)));
    }
    let (guard, _) = bus
        .notify
        .wait_timeout(guard, std::time::Duration::from_millis(timeout_ms))
        .unwrap_or_else(|e| e.into_inner());
    if guard.0 != last_seq && !guard.1.is_empty() {
        Some((guard.0, Arc::clone(&guard.1)))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PixelFormat {
    Rgba8,
    Bgra8,
    Rgb10A2,
    Rgba16F,
}

/// Candidate 8-bit 2D render target observed during the current frame.
struct CandidateRt {
    resource_ptr: usize,
    copy: Arc<crate::resource::HostTexture>,
    width: u32,
    height: u32,
    format: PixelFormat,
    score: i32,
}

static CANDIDATES: Mutex<Vec<CandidateRt>> = Mutex::new(Vec::new());

fn is_8bit_color(fmt: DXGI_FORMAT) -> Option<PixelFormat> {
    match fmt {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some(PixelFormat::Rgba8),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some(PixelFormat::Bgra8),
        _ => None,
    }
}

fn classify_backbuffer_format(fmt: DXGI_FORMAT) -> Option<PixelFormat> {
    match fmt {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some(PixelFormat::Rgba8),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some(PixelFormat::Bgra8),
        DXGI_FORMAT_R10G10B10A2_UNORM => Some(PixelFormat::Rgb10A2),
        DXGI_FORMAT_R16G16B16A16_FLOAT => Some(PixelFormat::Rgba16F),
        _ => None,
    }
}

fn score_phone_rt(w: u32, h: u32) -> i32 {
    // GTA VI's iFruit phone UI renders to a portrait 8-bit render target (height > width).
    // Strictly reject full-screen framebuffers and non-portrait/square shadow or noise atlases
    // in Auto RT mode so closing the phone never falls back to glitchy internal buffers.
    if w < 180 || h < 300 || w > 1400 || h > 2200 {
        return -1;
    }
    if (w == 1920 && h == 1080) || (w == 3840 && h == 2160) || (w == 2560 && h == 1440) {
        return -1;
    }
    let ratio = h as f32 / w as f32;
    if h > w && (1.35..=2.45).contains(&ratio) {
        let mut score = 300;
        if (256..=1080).contains(&w) && (400..=1920).contains(&h) {
            score += 50;
        }
        return score;
    }
    // Keep non-portrait candidates low-scored only for Manual RT cycling, never Auto RT.
    if w == h && (256..=1024).contains(&w) {
        return 10;
    }
    -1
}

/// Called from `draw.rs` when `is_capturing()` is true.
pub(crate) fn note_rt(resource: crate::object::This, texture: &ID3D12Resource) {
    if resource.is_null() {
        return;
    }
    {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        let n = CALLS.fetch_add(1, Ordering::Relaxed);
        if n < 5 {
            tracing::info!(call = n, "iFruit companion: note_rt called");
        }
    }
    let ptr = resource as usize;
    // Fast check if already recorded this frame.
    {
        let cands = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
        if cands.len() >= 32 || cands.iter().any(|c| c.resource_ptr == ptr) {
            return;
        }
    }
    let d = unsafe { texture.GetDesc() };
    {
        static SEEN: Mutex<Vec<(u32, u32, i32, i32, u32)>> = Mutex::new(Vec::new());
        if let Ok(mut seen) = SEEN.lock() {
            let key = (d.Width as u32, d.Height, d.Format.0, d.Dimension.0, d.SampleDesc.Count);
            if !seen.contains(&key) && seen.len() < 200 {
                seen.push(key);
                tracing::info!(
                    w = d.Width as u32,
                    h = d.Height,
                    format = d.Format.0,
                    dimension = d.Dimension.0,
                    samples = d.SampleDesc.Count,
                    score = score_phone_rt(d.Width as u32, d.Height),
                    "iFruit companion: RT bound"
                );
            }
        }
    }
    if d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || d.SampleDesc.Count > 1 {
        return;
    }
    let Some(format) = is_8bit_color(d.Format) else {
        return;
    };
    let w = d.Width as u32;
    let h = d.Height;
    let score = score_phone_rt(w, h);
    if score < 0 {
        return;
    }
    if score >= 300 {
        LAST_PORTRAIT_DRAW_MS.store(mono_ms(), Ordering::Relaxed);
    }
    let Some(copy) = crate::resource::host_copy(resource) else {
        return;
    };
    let mut cands = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
    if !cands.iter().any(|c| c.resource_ptr == ptr) {
        cands.push(CandidateRt {
            resource_ptr: ptr,
            copy,
            width: w,
            height: h,
            format,
            score,
        });
    }
}

struct ReadbackSlot {
    buffer: ID3D12Resource,
    capacity: u64,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    width: u32,
    height: u32,
    format: PixelFormat,
    crop: Option<(u32, u32, u32, u32)>,
    scale_div: u32,
    viewfinder: bool,
    pending: bool,
}

// SAFETY: D3D12 resources are free-threaded; slot is only accessed under READBACK mutex.
unsafe impl Send for ReadbackSlot {}

struct ReadbackState {
    slots: [Option<ReadbackSlot>; 2],
    next_slot: usize,
    last_capture: Instant,
}

fn readback_state() -> &'static Mutex<ReadbackState> {
    static STATE: OnceLock<Mutex<ReadbackState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(ReadbackState {
            slots: [None, None],
            next_slot: 0,
            last_capture: Instant::now() - std::time::Duration::from_secs(1),
        })
    })
}

/// Target capture rate (10-60 FPS), initialized from LARP_PHONE_FPS (default 60) and updatable
/// live via `/api/config` or WebSocket control messages.
fn fps_atomic() -> &'static AtomicU32 {
    static FPS: OnceLock<AtomicU32> = OnceLock::new();
    FPS.get_or_init(|| {
        let initial = std::env::var("LARP_PHONE_FPS")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(60)
            .clamp(10, 60);
        AtomicU32::new(initial)
    })
}

pub fn fps_limit() -> u32 {
    fps_atomic().load(Ordering::Relaxed)
}

pub fn set_fps_limit(fps: u32) {
    fps_atomic().store(fps.clamp(10, 60), Ordering::Relaxed);
}

static JPEG_QUALITY: AtomicU32 = AtomicU32::new(62);

pub fn jpeg_quality() -> u8 {
    JPEG_QUALITY.load(Ordering::Relaxed).clamp(35, 90) as u8
}

pub fn set_jpeg_quality(quality: u8) {
    let clamped = u32::from(quality.clamp(35, 90));
    if JPEG_QUALITY.swap(clamped, Ordering::Relaxed) != clamped {
        FORCE_PUBLISH.store(true, Ordering::Relaxed);
    }
}

fn capture_interval_us() -> u128 {
    let fps = fps_limit();
    if fps >= 60 {
        12_000
    } else {
        (1_000_000 / u128::from(fps)).saturating_sub(2_000).max(8_000)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FrameMeta {
    len: usize,
    pitch: usize,
    crop: (u32, u32, u32, u32),
    format: PixelFormat,
    scale: u32,
    viewfinder: bool,
}

struct EncodeMailbox {
    write_buf: Vec<u8>,
    ready_buf: Vec<u8>,
    ready: Option<FrameMeta>,
}

fn encode_mailbox() -> &'static Mutex<EncodeMailbox> {
    static BOX: OnceLock<Mutex<EncodeMailbox>> = OnceLock::new();
    BOX.get_or_init(|| {
        Mutex::new(EncodeMailbox {
            write_buf: Vec::new(),
            ready_buf: Vec::new(),
            ready: None,
        })
    })
}

static ENCODER_WAKE: Condvar = Condvar::new();

fn submit_encode_frame(src: &[u8], meta: FrameMeta) {
    let mut mb = encode_mailbox().lock().unwrap_or_else(|e| e.into_inner());
    if mb.write_buf.len() < meta.len {
        mb.write_buf.resize(meta.len, 0);
    }
    mb.write_buf[..meta.len].copy_from_slice(&src[..meta.len]);
    let EncodeMailbox {
        write_buf,
        ready_buf,
        ready,
    } = &mut *mb;
    std::mem::swap(write_buf, ready_buf);
    *ready = Some(meta);
    drop(mb);
    ENCODER_WAKE.notify_one();
}

const VF_SIDE: usize = 512;
const VF_OUT_W: usize = 512;
const VF_OUT_H: usize = 1024;

pub fn start_encoder() -> std::io::Result<()> {
    std::thread::Builder::new().name("ifruit-jpeg".into()).spawn(|| {
        let mut work = Vec::new();
        let mut previous = Vec::new();
        let mut prev_meta: Option<FrameMeta> = None;
        let mut prev_quality = 0u8;
        let mut q_tables = QuantTables::for_quality(jpeg_quality());
        let mut vf_rgba = vec![0u8; VF_OUT_W * VF_OUT_H * 4];
        loop {
            let mut mb = encode_mailbox().lock().unwrap_or_else(|e| e.into_inner());
            while mb.ready.is_none() {
                mb = ENCODER_WAKE.wait(mb).unwrap_or_else(|e| e.into_inner());
            }
            let meta = mb.ready.take().unwrap();
            std::mem::swap(&mut mb.ready_buf, &mut work);
            drop(mb);
            if !is_capturing() {
                continue;
            }
            let quality = jpeg_quality();
            if quality != prev_quality {
                q_tables = QuantTables::for_quality(quality);
            }
            let frame_bytes = &work[..meta.len];
            let forced = FORCE_PUBLISH.swap(false, Ordering::Relaxed);
            if !forced
                && prev_quality == quality
                && prev_meta == Some(meta)
                && previous.len() == meta.len
                && previous == frame_bytes
            {
                continue;
            }
            let jpeg = if meta.viewfinder {
                compose_viewfinder_rgba(frame_bytes, meta.pitch, meta.crop.2, meta.crop.3, meta.format, &mut vf_rgba);
                encode_jpeg_420(&vf_rgba, VF_OUT_W * 4, 0, 0, VF_OUT_W as u32, VF_OUT_H as u32, PixelFormat::Rgba8, 1, true, &q_tables)
            } else {
                let (x, y, w, h) = meta.crop;
                encode_jpeg_420(frame_bytes, meta.pitch, x, y, w, h, meta.format, meta.scale, false, &q_tables)
            };
            publish_jpeg(jpeg);
            std::mem::swap(&mut previous, &mut work);
            prev_meta = Some(meta);
            prev_quality = quality;
        }
    }).map(|_| ())
}

fn ensure_readback_buffer<'a>(
    device: &ID3D12Device,
    slot: &'a mut Option<ReadbackSlot>,
    needed: u64,
) -> Option<&'a mut ReadbackSlot> {
    let recreate = match slot {
        Some(s) => s.capacity < needed,
        None => true,
    };
    if recreate {
        let alloc_size = needed.next_power_of_two().max(1024 * 1024);
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: alloc_size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut buf: Option<ID3D12Resource> = None;
        unsafe {
            device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut buf,
                )
                .ok()?;
        }
        *slot = Some(ReadbackSlot {
            buffer: buf?,
            capacity: alloc_size,
            footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(),
            width: 0,
            height: 0,
            format: PixelFormat::Rgba8,
            crop: None,
            scale_div: 1,
            viewfinder: false,
            pending: false,
        });
    }
    slot.as_mut()
}

/// Called from `Host::present` right before closing the present command list.
/// Pipelined: reads back the *previous* slot (already completed on the GPU)
/// and records a copy for the *current* slot on `list`.
pub(crate) fn on_present(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back_buffer: &ID3D12Resource,
    back_state: &mut D3D12_RESOURCE_STATES,
) {
    {
        static LAST_CAP: AtomicU32 = AtomicU32::new(u32::MAX);
        let cap_now = u32::from(is_capturing());
        if LAST_CAP.swap(cap_now, Ordering::Relaxed) != cap_now {
            let queued = CANDIDATES.lock().map(|c| c.len()).unwrap_or(0);
            tracing::info!(
                capturing = cap_now,
                candidates = queued,
                direct_unlocked = UNLOCKED.load(Ordering::Relaxed),
                active_clients = ACTIVE_CLIENTS.load(Ordering::Relaxed),
                "iFruit companion: capture state"
            );
        }
        if cap_now == 0 {
            return;
        }
    }

    let mut rb = readback_state().lock().unwrap_or_else(|e| e.into_inner());

    // 1. Harvest the completed previous slot (~1 frame ago, already finished on GPU).
    let prev_idx = 1 - rb.next_slot;
    if let Some(prev) = rb.slots[prev_idx].as_mut()
        && prev.pending
    {
        prev.pending = false;
        let f = prev.footprint.Footprint;
        let mut ptr = std::ptr::null_mut();
        unsafe {
            if prev.buffer.Map(0, None, Some(&mut ptr)).is_ok() {
                let pitch = f.RowPitch as usize;
                let total_bytes = pitch * f.Height as usize;
                let rows = std::slice::from_raw_parts(ptr.cast::<u8>(), total_bytes);
                let (cx, cy, cw, ch) = prev.crop.unwrap_or((0, 0, prev.width, prev.height));
                let cw = cw.min(prev.width.saturating_sub(cx));
                let ch = ch.min(prev.height.saturating_sub(cy));
                if cw >= 16 && ch >= 16 {
                    let step = prev.scale_div.max(1);
                    submit_encode_frame(
                        rows,
                        FrameMeta {
                            len: total_bytes,
                            pitch,
                            crop: (cx, cy, cw, ch),
                            format: prev.format,
                            scale: step,
                            viewfinder: prev.viewfinder,
                        },
                    );
                }
                prev.buffer.Unmap(0, None);
            }
        }
    }

    // Microsecond pacing with 2 ms jitter allowance avoids beat-frequency frame drops.
    let now = Instant::now();
    if now.duration_since(rb.last_capture).as_micros() < capture_interval_us() {
        return;
    }
    rb.last_capture = now;

    // Take the render targets only on a frame that is actually captured, so
    // candidates seen while throttled survive to the next captured frame.
    let candidates = std::mem::take(&mut *CANDIDATES.lock().unwrap_or_else(|e| e.into_inner()));

    // 2. Select source texture: Auto RT, Manual RT, or HUD Crop Fallback.
    LAST_RT_COUNT.store(candidates.len() as u32, Ordering::Relaxed);
    let mode = capture_mode();

    // Detect whether the genuine portrait iFruit phone render target is active this frame.
    let now_ms = mono_ms();
    let portrait_rt = candidates.iter().filter(|c| c.score >= 300).max_by_key(|c| c.score);
    {
        static LOGGED_CANDS: AtomicBool = AtomicBool::new(false);
        if !candidates.is_empty() && !LOGGED_CANDS.swap(true, Ordering::Relaxed) {
            tracing::info!(count = candidates.len(), "iFruit companion: RT candidates collected");
        }
        static LOGGED_PORTRAIT: AtomicBool = AtomicBool::new(false);
        if portrait_rt.is_some() && !LOGGED_PORTRAIT.swap(true, Ordering::Relaxed) {
            tracing::info!("iFruit companion: portrait RT matched");
        }
    }
    let mut capture_viewfinder = false;
    if portrait_rt.is_some() {
        LAST_PORTRAIT_DRAW_MS.store(now_ms, Ordering::Relaxed);
        PHONE_VISIBLE.store(true, Ordering::Relaxed);
        SEEN_SINCE_UNLOCK.store(true, Ordering::Relaxed);
        BACK_GRACE_UNTIL_MS.store(0, Ordering::Relaxed);
        if MANUAL_VIEWFINDER.load(Ordering::Relaxed) && VIEWFINDER.load(Ordering::Relaxed) {
            // Respect explicit manual viewfinder toggle even while portrait RT is still bound.
            capture_viewfinder = true;
        } else {
            if VIEWFINDER.swap(false, Ordering::Relaxed) {
                DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
                tracing::info!("iFruit companion: portrait RT returned, exiting viewfinder mode");
            }
        }
    } else if mode == MODE_AUTO_RT {
        let seen = SEEN_SINCE_UNLOCK.load(Ordering::Relaxed);
        let unlock_ms = UNLOCK_MS.load(Ordering::Relaxed);
        let last_portrait = LAST_PORTRAIT_DRAW_MS.load(Ordering::Relaxed);
        let last_select = LAST_SELECT_MS.load(Ordering::Relaxed);
        let last_back = LAST_BACK_MS.load(Ordering::Relaxed);
        let grace_until = BACK_GRACE_UNTIL_MS.load(Ordering::Relaxed);

        let portrait_absent_ms = if last_portrait > 0 {
            now_ms.saturating_sub(last_portrait)
        } else {
            u64::MAX
        };
        let since_unlock_ms = if unlock_ms > 0 {
            now_ms.saturating_sub(unlock_ms)
        } else {
            u64::MAX
        };
        let since_select_ms = if last_select > 0 {
            now_ms.saturating_sub(last_select)
        } else {
            u64::MAX
        };
        let in_back_grace = grace_until > 0 && now_ms < grace_until;

        if VIEWFINDER.load(Ordering::Relaxed) {
            capture_viewfinder = true;
            PHONE_VISIBLE.store(true, Ordering::Relaxed);
        } else if seen
            && AUTO_VIEWFINDER.load(Ordering::Relaxed)
            && !in_back_grace
            && portrait_absent_ms > 250
            && since_select_ms <= 3000
            && last_select > last_back
        {
            // Portrait RT vanished right after pressing Select/A (webphone OR physical controller):
            // user opened Camera / Waink!
            VIEWFINDER.store(true, Ordering::Relaxed);
            PHONE_VISIBLE.store(true, Ordering::Relaxed);
            capture_viewfinder = true;
        } else if in_back_grace {
            // Waiting for portrait RT to return after exiting Camera/Waink via Back/B.
            PHONE_VISIBLE.store(true, Ordering::Relaxed);
            return;
        } else if (seen && portrait_absent_ms > 350) || (!seen && since_unlock_ms >= 2500) {
            // Phone genuinely closed (e.g. Back from home screen) -> auto-lock cleanly!
            PHONE_VISIBLE.store(false, Ordering::Relaxed);
            VIEWFINDER.store(false, Ordering::Relaxed);
            MANUAL_VIEWFINDER.store(false, Ordering::Relaxed);
            UNLOCKED.store(false, Ordering::Relaxed);
            DIAG_VF_ACTIVE_LOGGED.store(false, Ordering::Relaxed);
            return;
        } else {
            return;
        }
    } else if mode == MODE_HUD_CROP {
        PHONE_VISIBLE.store(true, Ordering::Relaxed);
    }

    let chosen_rt: Option<&CandidateRt> = if capture_viewfinder {
        None
    } else {
        match mode {
            MODE_AUTO_RT => portrait_rt,
            MODE_MANUAL_RT => {
                if candidates.is_empty() {
                    None
                } else {
                    let idx = (MANUAL_RT_IDX.load(Ordering::Relaxed) as usize) % candidates.len();
                    Some(&candidates[idx])
                }
            }
            _ => None,
        }
    };

    let cur_idx = rb.next_slot;
    if let Some(rt) = chosen_rt {
        LAST_W.store(rt.width, Ordering::Relaxed);
        LAST_H.store(rt.height, Ordering::Relaxed);
        let tex = &rt.copy.texture;
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut total = 0u64;
        unsafe {
            let desc = tex.GetDesc();
            device.GetCopyableFootprints(&desc, 0, 1, 0, Some(&mut footprint), None, None, Some(&mut total));
        }
        if total == 0 {
            return;
        }
        if let Some(slot) = ensure_readback_buffer(device, &mut rb.slots[cur_idx], total) {
            let (there, back) = crate::barriers::bracket(&rt.copy, crate::barriers::ACCESS_COPY_SOURCE);
            crate::barriers::record_textures(list, &there);
            unsafe {
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&slot.buffer),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                };
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(tex),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            }
            crate::barriers::record_textures(list, &back);
            slot.footprint = footprint;
            slot.width = rt.width;
            slot.height = rt.height;
            slot.format = rt.format;
            slot.crop = None;
            slot.scale_div = 1;
            slot.viewfinder = false;
            slot.pending = true;
            rb.next_slot = 1 - cur_idx;
        }
    } else {
        // Live Camera/Waink Viewfinder OR HUD Crop Fallback from swap-chain back buffer.
        let desc = unsafe { back_buffer.GetDesc() };
        let Some(fmt) = classify_backbuffer_format(desc.Format) else {
            if !DIAG_VF_FAIL_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    format = desc.Format.0,
                    width = desc.Width,
                    height = desc.Height,
                    viewfinder = capture_viewfinder,
                    "iFruit companion: backbuffer capture skipped (unsupported DXGI_FORMAT)"
                );
            }
            return;
        };
        let bw = desc.Width as u32;
        let bh = desc.Height;
        let side = bw.min(bh);
        let (copy_desc, src_box, copy_w, copy_h) = if capture_viewfinder {
            let src_x = (bw - side) / 2;
            let src_y = (bh - side) / 2;
            let sub_desc = D3D12_RESOURCE_DESC {
                Width: u64::from(side),
                Height: side,
                MipLevels: 1,
                DepthOrArraySize: 1,
                ..desc
            };
            let boxed = D3D12_BOX {
                left: src_x,
                top: src_y,
                front: 0,
                right: src_x + side,
                bottom: src_y + side,
                back: 1,
            };
            (sub_desc, Some(boxed), side, side)
        } else {
            (desc, None, bw, bh)
        };
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut total = 0u64;
        unsafe {
            device.GetCopyableFootprints(&copy_desc, 0, 1, 0, Some(&mut footprint), None, None, Some(&mut total));
        }
        if total == 0 {
            if !DIAG_VF_FAIL_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    format = desc.Format.0,
                    width = copy_w,
                    height = copy_h,
                    "iFruit companion: backbuffer GetCopyableFootprints returned 0 bytes"
                );
            }
            return;
        }
        let Some(slot) = ensure_readback_buffer(device, &mut rb.slots[cur_idx], total) else {
            if !DIAG_VF_FAIL_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    bytes = total,
                    width = copy_w,
                    height = copy_h,
                    "iFruit companion: failed to allocate readback buffer for backbuffer capture"
                );
            }
            return;
        };
        if *back_state != D3D12_RESOURCE_STATE_COPY_SOURCE {
            let barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                        pResource: unsafe { std::mem::transmute_copy(back_buffer) },
                        Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                        StateBefore: *back_state,
                        StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                    }),
                },
            };
            unsafe { list.ResourceBarrier(&[barrier]) };
            *back_state = D3D12_RESOURCE_STATE_COPY_SOURCE;
        }
        unsafe {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&slot.buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back_buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let box_ptr = src_box.as_ref().map(|b| b as *const D3D12_BOX);
            list.CopyTextureRegion(&to, 0, 0, 0, &from, box_ptr);
        }
        if capture_viewfinder {
            if !DIAG_VF_ACTIVE_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::info!(
                    width = bw,
                    height = bh,
                    crop_side = side,
                    out_w = VF_OUT_W,
                    out_h = VF_OUT_H,
                    format = desc.Format.0,
                    pixel_fmt = ?fmt,
                    "iFruit companion: center-square 512x1024 Camera viewfinder capture active"
                );
            }
            LAST_W.store(VF_OUT_W as u32, Ordering::Relaxed);
            LAST_H.store(VF_OUT_H as u32, Ordering::Relaxed);
            slot.crop = Some((0, 0, side, side));
            slot.scale_div = 1;
            slot.viewfinder = true;
        } else {
            // HUD Crop Fallback: bottom-right phone quadrant
            let cw = ((bw as f32 * 0.21) as u32).max(160);
            let ch = ((bh as f32 * 0.56) as u32).max(280);
            let cx = bw.saturating_sub(cw + (bw as f32 * 0.035) as u32);
            let cy = bh.saturating_sub(ch + (bh as f32 * 0.04) as u32);
            LAST_W.store(cw, Ordering::Relaxed);
            LAST_H.store(ch, Ordering::Relaxed);
            slot.crop = Some((cx, cy, cw, ch));
            slot.scale_div = 1;
            slot.viewfinder = false;
        }
        slot.footprint = footprint;
        slot.width = copy_w;
        slot.height = copy_h;
        slot.format = fmt;
        slot.pending = true;
        rb.next_slot = 1 - cur_idx;
    }
}

// ---------------------------------------------------------------------------
// Minimal, fast, zero-dependency pure-Rust Baseline JPEG Encoder (4:2:0 YCbCr)
// ---------------------------------------------------------------------------

const ZIGZAG: [usize; 64] = [
    0, 1, 5, 6, 14, 15, 27, 28, 2, 4, 7, 13, 16, 26, 29, 42, 3, 8, 12, 17, 25, 30, 41, 43, 9, 11,
    18, 24, 31, 40, 44, 53, 10, 19, 23, 32, 39, 45, 52, 54, 20, 22, 33, 38, 46, 51, 55, 60, 21, 34,
    37, 47, 50, 56, 59, 61, 35, 36, 48, 49, 57, 58, 62, 63,
];

// Standard JPEG Annex-K base quantization tables (scaled dynamically per IJG quality formula).
const BASE_Y_QT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const BASE_UV_QT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

struct QuantTables {
    y_qt: [u8; 64],
    uv_qt: [u8; 64],
    fdtbl_y: [f32; 64],
    fdtbl_uv: [f32; 64],
}

impl QuantTables {
    fn for_quality(quality: u8) -> Self {
        const AASF: [f32; 8] = [
            1.0, 1.387039845, 1.306562965, 1.175875602, 1.0, 0.785694958, 0.541196100, 0.275899379,
        ];
        let q = u32::from(quality.clamp(1, 100));
        let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
        let mut y_qt = [0u8; 64];
        let mut uv_qt = [0u8; 64];
        for i in 0..64 {
            let zz = ZIGZAG[i];
            y_qt[zz] = ((u32::from(BASE_Y_QT[i]) * scale + 50) / 100).clamp(1, 255) as u8;
            uv_qt[zz] = ((u32::from(BASE_UV_QT[i]) * scale + 50) / 100).clamp(1, 255) as u8;
        }
        let mut fdtbl_y = [0.0f32; 64];
        let mut fdtbl_uv = [0.0f32; 64];
        for row in 0..8 {
            for col in 0..8 {
                let i = row * 8 + col;
                let s = AASF[row] * AASF[col] * 8.0;
                fdtbl_y[i] = 1.0 / (y_qt[ZIGZAG[i]] as f32 * s);
                fdtbl_uv[i] = 1.0 / (uv_qt[ZIGZAG[i]] as f32 * s);
            }
        }
        Self {
            y_qt,
            uv_qt,
            fdtbl_y,
            fdtbl_uv,
        }
    }
}

const STD_DC_LUM_NRCODES: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const STD_DC_LUM_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const STD_AC_LUM_NRCODES: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const STD_AC_LUM_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];
const STD_DC_CHR_NRCODES: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const STD_DC_CHR_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const STD_AC_CHR_NRCODES: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const STD_AC_CHR_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0,
    0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
    0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
    0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
    0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

struct HuffTables {
    ydc: [(u16, u8); 12],
    yac: [(u16, u8); 256],
    uvdc: [(u16, u8); 12],
    uvac: [(u16, u8); 256],
}

fn build_huff<const N: usize>(nrcodes: &[u8; 16], values: &[u8]) -> [(u16, u8); N] {
    let mut table = [(0u16, 0u8); N];
    let mut code = 0u16;
    let mut k = 0usize;
    for bits in 1..=16 {
        for _ in 0..nrcodes[bits - 1] {
            let sym = values[k] as usize;
            if sym < N {
                table[sym] = (code, bits as u8);
            }
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    table
}

fn huff_tables() -> &'static HuffTables {
    static T: OnceLock<HuffTables> = OnceLock::new();
    T.get_or_init(|| HuffTables {
        ydc: build_huff(&STD_DC_LUM_NRCODES, &STD_DC_LUM_VALUES),
        yac: build_huff(&STD_AC_LUM_NRCODES, &STD_AC_LUM_VALUES),
        uvdc: build_huff(&STD_DC_CHR_NRCODES, &STD_DC_CHR_VALUES),
        uvac: build_huff(&STD_AC_CHR_NRCODES, &STD_AC_CHR_VALUES),
    })
}

struct BitWriter {
    out: Vec<u8>,
    buf: u32,
    bits: u32,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self { out: Vec::with_capacity(cap), buf: 0, bits: 0 }
    }

    #[inline]
    fn put_bits(&mut self, code: u16, len: u8) {
        self.buf = (self.buf << len) | u32::from(code);
        self.bits += u32::from(len);
        while self.bits >= 8 {
            self.bits -= 8;
            let b = ((self.buf >> self.bits) & 0xFF) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn flush(&mut self) {
        if self.bits > 0 {
            let pad = (8 - self.bits) as u8;
            self.put_bits((1u16 << pad) - 1, pad);
        }
    }
}

fn fdct_quant(data: &mut [f32; 64], fdtbl: &[f32; 64]) -> [i16; 64] {
    for row in 0..8 {
        let i = row * 8;
        let tmp0 = data[i] + data[i + 7];
        let tmp7 = data[i] - data[i + 7];
        let tmp1 = data[i + 1] + data[i + 6];
        let tmp6 = data[i + 1] - data[i + 6];
        let tmp2 = data[i + 2] + data[i + 5];
        let tmp5 = data[i + 2] - data[i + 5];
        let tmp3 = data[i + 3] + data[i + 4];
        let tmp4 = data[i + 3] - data[i + 4];

        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;

        data[i] = tmp10 + tmp11;
        data[i + 4] = tmp10 - tmp11;
        let z1 = (tmp12 + tmp13) * 0.707106781;
        data[i + 2] = tmp13 + z1;
        data[i + 6] = tmp13 - z1;

        let tmp10 = tmp4 + tmp5;
        let tmp11 = tmp5 + tmp6;
        let tmp12 = tmp6 + tmp7;
        let z5 = (tmp10 - tmp12) * 0.382683433;
        let z2 = 0.541196100 * tmp10 + z5;
        let z4 = 1.306562965 * tmp12 + z5;
        let z3 = tmp11 * 0.707106781;
        let z11 = tmp7 + z3;
        let z13 = tmp7 - z3;
        data[i + 5] = z13 + z2;
        data[i + 3] = z13 - z2;
        data[i + 1] = z11 + z4;
        data[i + 7] = z11 - z4;
    }
    for col in 0..8 {
        let tmp0 = data[col] + data[col + 56];
        let tmp7 = data[col] - data[col + 56];
        let tmp1 = data[col + 8] + data[col + 48];
        let tmp6 = data[col + 8] - data[col + 48];
        let tmp2 = data[col + 16] + data[col + 40];
        let tmp5 = data[col + 16] - data[col + 40];
        let tmp3 = data[col + 24] + data[col + 32];
        let tmp4 = data[col + 24] - data[col + 32];

        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;

        data[col] = tmp10 + tmp11;
        data[col + 32] = tmp10 - tmp11;
        let z1 = (tmp12 + tmp13) * 0.707106781;
        data[col + 16] = tmp13 + z1;
        data[col + 48] = tmp13 - z1;

        let tmp10 = tmp4 + tmp5;
        let tmp11 = tmp5 + tmp6;
        let tmp12 = tmp6 + tmp7;
        let z5 = (tmp10 - tmp12) * 0.382683433;
        let z2 = 0.541196100 * tmp10 + z5;
        let z4 = 1.306562965 * tmp12 + z5;
        let z3 = tmp11 * 0.707106781;
        let z11 = tmp7 + z3;
        let z13 = tmp7 - z3;
        data[col + 40] = z13 + z2;
        data[col + 24] = z13 - z2;
        data[col + 8] = z11 + z4;
        data[col + 56] = z11 - z4;
    }
    let mut du = [0i16; 64];
    for i in 0..64 {
        let v = data[i] * fdtbl[i];
        du[ZIGZAG[i]] = (if v >= 0.0 { v + 0.5 } else { v - 0.5 }) as i16;
    }
    du
}

#[inline]
fn bit_code(val: i16) -> (u16, u8) {
    let abs = val.unsigned_abs();
    let bits = (16 - abs.leading_zeros()) as u8;
    let code = if val < 0 {
        ((val as i32 + (1 << bits) - 1) & 0xFFFF) as u16
    } else {
        abs
    };
    (code, bits)
}

fn encode_du(
    bw: &mut BitWriter,
    du: &[i16; 64],
    prev_dc: i16,
    dc_tbl: &[(u16, u8); 12],
    ac_tbl: &[(u16, u8); 256],
) -> i16 {
    let diff = du[0] - prev_dc;
    if diff == 0 {
        let (c, l) = dc_tbl[0];
        bw.put_bits(c, l);
    } else {
        let (code, bits) = bit_code(diff);
        let (hc, hl) = dc_tbl[bits as usize];
        bw.put_bits(hc, hl);
        bw.put_bits(code, bits);
    }
    let mut end = 63usize;
    while end > 0 && du[end] == 0 {
        end -= 1;
    }
    if end == 0 {
        let (c, l) = ac_tbl[0x00];
        bw.put_bits(c, l);
        return du[0];
    }
    let mut i = 1usize;
    while i <= end {
        let start = i;
        while du[i] == 0 && i <= end {
            i += 1;
        }
        let mut nrzeroes = i - start;
        while nrzeroes >= 16 {
            let (c, l) = ac_tbl[0xF0];
            bw.put_bits(c, l);
            nrzeroes -= 16;
        }
        let (code, bits) = bit_code(du[i]);
        let sym = (nrzeroes << 4) | (bits as usize);
        let (hc, hl) = ac_tbl[sym];
        bw.put_bits(hc, hl);
        bw.put_bits(code, bits);
        i += 1;
    }
    if end != 63 {
        let (c, l) = ac_tbl[0x00];
        bw.put_bits(c, l);
    }
    du[0]
}

fn write_dht(out: &mut Vec<u8>, id: u8, nrcodes: &[u8; 16], values: &[u8]) {
    let len = (2 + 1 + 16 + values.len()) as u16;
    out.extend_from_slice(&[0xFF, 0xC4, (len >> 8) as u8, len as u8, id]);
    out.extend_from_slice(nrcodes);
    out.extend_from_slice(values);
}

#[inline]
fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1F) as u32;
    let mant = (h & 0x3FF) as u32;
    let bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3FF;
            (sign << 31) | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xFF << 23) | (mant << 13)
    } else {
        (sign << 31) | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(bits)
}

#[inline]
fn linear_to_srgb_255(v: f32) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return 0.0;
    }
    let mapped = if v > 1.0 { v / (1.0 + v) * 2.0 } else { v };
    mapped.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0
}

#[inline]
fn decode_pixel(rows: &[u8], off: usize, fmt: PixelFormat) -> (i32, i32, i32) {
    match fmt {
        PixelFormat::Rgba8 => (rows[off] as i32, rows[off + 1] as i32, rows[off + 2] as i32),
        PixelFormat::Bgra8 => (rows[off + 2] as i32, rows[off + 1] as i32, rows[off] as i32),
        PixelFormat::Rgb10A2 => {
            let px = u32::from_le_bytes([rows[off], rows[off + 1], rows[off + 2], rows[off + 3]]);
            (
                (((px & 0x3FF) * 255 + 511) / 1023) as i32,
                ((((px >> 10) & 0x3FF) * 255 + 511) / 1023) as i32,
                ((((px >> 20) & 0x3FF) * 255 + 511) / 1023) as i32,
            )
        }
        PixelFormat::Rgba16F => {
            let rh = u16::from_le_bytes([rows[off], rows[off + 1]]);
            let gh = u16::from_le_bytes([rows[off + 2], rows[off + 3]]);
            let bh = u16::from_le_bytes([rows[off + 4], rows[off + 5]]);
            (
                linear_to_srgb_255(f16_to_f32(rh)).round() as i32,
                linear_to_srgb_255(f16_to_f32(gh)).round() as i32,
                linear_to_srgb_255(f16_to_f32(bh)).round() as i32,
            )
        }
    }
}

/// Scales the center-square readback into the top 512x512 of a 512x1024 RGBA frame and fills
/// the bottom 512x512 with the dark button panel `[10, 10, 14, 255]`.
fn compose_viewfinder_rgba(
    src: &[u8],
    pitch: usize,
    sw: u32,
    sh: u32,
    fmt: PixelFormat,
    out: &mut [u8],
) {
    let top_bytes = VF_SIDE * VF_OUT_W * 4;
    let total_bytes = VF_OUT_W * VF_OUT_H * 4;
    if sw == 0 || sh == 0 {
        for px in out[..total_bytes].chunks_exact_mut(4) {
            px.copy_from_slice(&[10, 10, 14, 255]);
        }
        return;
    }
    for px in out[top_bytes..total_bytes].chunks_exact_mut(4) {
        px.copy_from_slice(&[10, 10, 14, 255]);
    }
    let side = sw.min(sh) as usize;
    let bpp: usize = if fmt == PixelFormat::Rgba16F { 8 } else { 4 };
    let scale = side as f32 / VF_SIDE as f32;
    let max_idx = side - 1;
    let mut x_lut = [(0usize, 0usize, 0i32); VF_SIDE];
    for (x, entry) in x_lut.iter_mut().enumerate() {
        let fx = ((x as f32 + 0.5) * scale - 0.5).clamp(0.0, max_idx as f32);
        let x0 = fx.floor() as usize;
        let x1 = (x0 + 1).min(max_idx);
        let wx = ((fx - x0 as f32) * 256.0 + 0.5) as i32;
        *entry = (x0 * bpp, x1 * bpp, wx);
    }
    for y in 0..VF_SIDE {
        let fy = ((y as f32 + 0.5) * scale - 0.5).clamp(0.0, max_idx as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(max_idx);
        let wy = ((fy - y0 as f32) * 256.0 + 0.5) as i32;
        let inv_wy = 256 - wy;
        let row0 = y0 * pitch;
        let row1 = y1 * pitch;
        let dst_row = y * VF_OUT_W * 4;
        for (x, &(ox0, ox1, wx)) in x_lut.iter().enumerate() {
            let inv_wx = 256 - wx;
            let o = dst_row + x * 4;
            let (r00, g00, b00) = if row0 + ox0 + bpp <= src.len() { decode_pixel(src, row0 + ox0, fmt) } else { (0, 0, 0) };
            let (r10, g10, b10) = if row0 + ox1 + bpp <= src.len() { decode_pixel(src, row0 + ox1, fmt) } else { (0, 0, 0) };
            let (r01, g01, b01) = if row1 + ox0 + bpp <= src.len() { decode_pixel(src, row1 + ox0, fmt) } else { (0, 0, 0) };
            let (r11, g11, b11) = if row1 + ox1 + bpp <= src.len() { decode_pixel(src, row1 + ox1, fmt) } else { (0, 0, 0) };
            let rt = r00 * inv_wx + r10 * wx;
            let rb = r01 * inv_wx + r11 * wx;
            let gt = g00 * inv_wx + g10 * wx;
            let gb = g01 * inv_wx + g11 * wx;
            let bt = b00 * inv_wx + b10 * wx;
            let bb = b01 * inv_wx + b11 * wx;
            out[o] = ((rt * inv_wy + rb * wy + 32_768) >> 16) as u8;
            out[o + 1] = ((gt * inv_wy + gb * wy + 32_768) >> 16) as u8;
            out[o + 2] = ((bt * inv_wy + bb * wy + 32_768) >> 16) as u8;
            out[o + 3] = 255;
        }
    }
}

#[inline]
fn encode_dc_only(
    bw: &mut BitWriter,
    dc_val: i16,
    prev_dc: i16,
    dc_tbl: &[(u16, u8); 12],
    ac_tbl: &[(u16, u8); 256],
) -> i16 {
    let diff = dc_val - prev_dc;
    if diff == 0 {
        let (c, l) = dc_tbl[0];
        bw.put_bits(c, l);
    } else {
        let (code, bits) = bit_code(diff);
        let (hc, hl) = dc_tbl[bits as usize];
        bw.put_bits(hc, hl);
        bw.put_bits(code, bits);
    }
    let (c, l) = ac_tbl[0x00];
    bw.put_bits(c, l);
    dc_val
}

pub fn encode_jpeg_rgba_scaled(
    rows: &[u8],
    pitch: usize,
    cx: u32,
    cy: u32,
    w: u32,
    h: u32,
    bgra: bool,
    step: u32,
) -> Vec<u8> {
    let fmt = if bgra { PixelFormat::Bgra8 } else { PixelFormat::Rgba8 };
    let q = QuantTables::for_quality(jpeg_quality());
    encode_jpeg_420(rows, pitch, cx, cy, w, h, fmt, step, false, &q)
}

#[inline]
fn rgb_to_ycbcr_fixed(r: i32, g: i32, b: i32) -> (f32, f32, f32) {
    // Integer fixed-point RGB -> YCbCr (scale 2^10 = 1024), shifted into [-128, 127].
    let y = ((306 * r + 601 * g + 117 * b + 512) >> 10) - 128;
    let cb = (-173 * r - 339 * g + 512 * b + 512) >> 10;
    let cr = (512 * r - 429 * g - 83 * b + 512) >> 10;
    (y as f32, cb as f32, cr as f32)
}

fn encode_jpeg_420(
    rows: &[u8],
    pitch: usize,
    cx: u32,
    cy: u32,
    w: u32,
    h: u32,
    fmt: PixelFormat,
    step: u32,
    dark_bottom_half: bool,
    q: &QuantTables,
) -> Vec<u8> {
    let step = step.max(1);
    let out_w = (w / step).max(8);
    let out_h = (h / step).max(8);
    let t = huff_tables();
    let mut bw = BitWriter::new((out_w * out_h / 6) as usize + 1024);

    // SOI + APP0 (JFIF)
    bw.out.extend_from_slice(&[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00,
    ]);
    // DQT (Y and UV)
    bw.out.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
    bw.out.extend_from_slice(&q.y_qt);
    bw.out.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x01]);
    bw.out.extend_from_slice(&q.uv_qt);
    // SOF0 (Baseline 4:2:0: Y=2x2, Cb=1x1, Cr=1x1)
    bw.out.extend_from_slice(&[
        0xFF, 0xC0, 0x00, 0x11, 0x08, (out_h >> 8) as u8, out_h as u8, (out_w >> 8) as u8,
        out_w as u8, 0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01,
    ]);
    // DHT
    write_dht(&mut bw.out, 0x00, &STD_DC_LUM_NRCODES, &STD_DC_LUM_VALUES);
    write_dht(&mut bw.out, 0x10, &STD_AC_LUM_NRCODES, &STD_AC_LUM_VALUES);
    write_dht(&mut bw.out, 0x01, &STD_DC_CHR_NRCODES, &STD_DC_CHR_VALUES);
    write_dht(&mut bw.out, 0x11, &STD_AC_CHR_NRCODES, &STD_AC_CHR_VALUES);
    // SOS
    bw.out.extend_from_slice(&[
        0xFF, 0xDA, 0x00, 0x0C, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00,
    ]);

    let (mut dc_y, mut dc_cb, mut dc_cr) = (0i16, 0i16, 0i16);
    let mut y_blks = [[0.0f32; 64]; 4];
    let bpp: usize = if fmt == PixelFormat::Rgba16F { 8 } else { 4 };

    // Precompute DC-only values for the constant dark panel `[10, 10, 14]`.
    let (dy_dc, dcb_dc, dcr_dc) = rgb_to_ycbcr_fixed(10, 10, 14);
    let dark_y_dc = (dy_dc * 64.0 * q.fdtbl_y[0]).round() as i16;
    let dark_cb_dc = (dcb_dc * 64.0 * q.fdtbl_uv[0]).round() as i16;
    let dark_cr_dc = (dcr_dc * 64.0 * q.fdtbl_uv[0]).round() as i16;

    for my in (0..out_h).step_by(16) {
        if dark_bottom_half && my >= VF_SIDE as u32 {
            for _mx in (0..out_w).step_by(16) {
                for _ in 0..4 {
                    dc_y = encode_dc_only(&mut bw, dark_y_dc, dc_y, &t.ydc, &t.yac);
                }
                dc_cb = encode_dc_only(&mut bw, dark_cb_dc, dc_cb, &t.uvdc, &t.uvac);
                dc_cr = encode_dc_only(&mut bw, dark_cr_dc, dc_cr, &t.uvdc, &t.uvac);
            }
            continue;
        }
        for mx in (0..out_w).step_by(16) {
            let mut cb_blk = [0.0f32; 64];
            let mut cr_blk = [0.0f32; 64];
            match fmt {
                PixelFormat::Rgba8 => {
                    for ly in 0..16u32 {
                        let sy = cy + ((my + ly).min(out_h - 1) * step).min(h - 1);
                        let row_off = sy as usize * pitch;
                        let yb = (ly >> 3) as usize;
                        let iy = (ly & 7) as usize;
                        let cy_i = (ly >> 1) as usize;
                        for lx in 0..16u32 {
                            let sx = cx + ((mx + lx).min(out_w - 1) * step).min(w - 1);
                            let off = row_off + sx as usize * 4;
                            let (r, g, b) = if off + 4 <= rows.len() {
                                (rows[off] as i32, rows[off + 1] as i32, rows[off + 2] as i32)
                            } else {
                                (0, 0, 0)
                            };
                            let (yv, cbv, crv) = rgb_to_ycbcr_fixed(r, g, b);
                            let bi = (yb << 1) | (lx >> 3) as usize;
                            y_blks[bi][iy * 8 + (lx & 7) as usize] = yv;
                            let ci = cy_i * 8 + (lx >> 1) as usize;
                            cb_blk[ci] += cbv;
                            cr_blk[ci] += crv;
                        }
                    }
                }
                PixelFormat::Bgra8 => {
                    for ly in 0..16u32 {
                        let sy = cy + ((my + ly).min(out_h - 1) * step).min(h - 1);
                        let row_off = sy as usize * pitch;
                        let yb = (ly >> 3) as usize;
                        let iy = (ly & 7) as usize;
                        let cy_i = (ly >> 1) as usize;
                        for lx in 0..16u32 {
                            let sx = cx + ((mx + lx).min(out_w - 1) * step).min(w - 1);
                            let off = row_off + sx as usize * 4;
                            let (r, g, b) = if off + 4 <= rows.len() {
                                (rows[off + 2] as i32, rows[off + 1] as i32, rows[off] as i32)
                            } else {
                                (0, 0, 0)
                            };
                            let (yv, cbv, crv) = rgb_to_ycbcr_fixed(r, g, b);
                            let bi = (yb << 1) | (lx >> 3) as usize;
                            y_blks[bi][iy * 8 + (lx & 7) as usize] = yv;
                            let ci = cy_i * 8 + (lx >> 1) as usize;
                            cb_blk[ci] += cbv;
                            cr_blk[ci] += crv;
                        }
                    }
                }
                _ => {
                    for ly in 0..16u32 {
                        let sy = cy + ((my + ly).min(out_h - 1) * step).min(h - 1);
                        let row_off = sy as usize * pitch;
                        let yb = (ly >> 3) as usize;
                        let iy = (ly & 7) as usize;
                        let cy_i = (ly >> 1) as usize;
                        for lx in 0..16u32 {
                            let sx = cx + ((mx + lx).min(out_w - 1) * step).min(w - 1);
                            let off = row_off + sx as usize * bpp;
                            let (r, g, b) = if off + bpp <= rows.len() {
                                decode_pixel(rows, off, fmt)
                            } else {
                                (0, 0, 0)
                            };
                            let (yv, cbv, crv) = rgb_to_ycbcr_fixed(r, g, b);
                            let bi = (yb << 1) | (lx >> 3) as usize;
                            y_blks[bi][iy * 8 + (lx & 7) as usize] = yv;
                            let ci = cy_i * 8 + (lx >> 1) as usize;
                            cb_blk[ci] += cbv;
                            cr_blk[ci] += crv;
                        }
                    }
                }
            }
            for i in 0..64 {
                cb_blk[i] *= 0.25;
                cr_blk[i] *= 0.25;
            }
            for y_blk in &mut y_blks {
                let du_y = fdct_quant(y_blk, &q.fdtbl_y);
                dc_y = encode_du(&mut bw, &du_y, dc_y, &t.ydc, &t.yac);
            }
            let du_cb = fdct_quant(&mut cb_blk, &q.fdtbl_uv);
            let du_cr = fdct_quant(&mut cr_blk, &q.fdtbl_uv);
            dc_cb = encode_du(&mut bw, &du_cb, dc_cb, &t.uvdc, &t.uvac);
            dc_cr = encode_du(&mut bw, &du_cr, dc_cr, &t.uvdc, &t.uvac);
        }
    }
    bw.flush();
    bw.out.extend_from_slice(&[0xFF, 0xD9]);
    bw.out
}

/// Suppress unused warning for monotonic counter if needed later.
#[allow(dead_code)]
static _RESERVED: AtomicU64 = AtomicU64::new(0);
