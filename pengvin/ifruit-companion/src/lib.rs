mod camera;
mod gallery;
mod input_queue;
mod jpeg;
mod managed;
mod phone_display;
mod phone_state;
mod phone_touch;
mod server;
mod ws;

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use input_queue::InputQueue;
#[cfg(test)]
use input_queue::{WAIT_AFTER_PRESS, WAIT_AFTER_SAME_KEY};
use pengvin_mod::config::ConfigId;
use pengvin_mod::hooks::Regs;
use pengvin_mod::screens::ScreenWatcher;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use phone_display::{Display, PhoneDisplay};
use phone_state::PhoneStatus;
use server::{Bridge, RunningServer};

// VISE's Apps folder and The Contractor attach a persistent, sprite-drawn
// target to the handset. The ordinary phone keeps drawing underneath.
const APP_WIDTH: u32 = 690;
const APP_HEIGHT: u32 = 1206;
const APP_BYTES: usize = (APP_WIDTH * APP_HEIGHT * 4) as usize;
const WIDTH: u32 = 512;
const HEIGHT: u32 = 1024;
const RGBA_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

/// The host, installed once at init: the HTTP handlers need it (camera keys) off the script thread.
static HOST_HANDLE: OnceLock<Host> = OnceLock::new();

pub(crate) fn host_handle() -> Option<Host> {
    HOST_HANDLE.get().copied()
}
const KEEPALIVE_INTERVAL: Duration = Duration::from_millis(750);

fn mono_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

// Retail GTA VI 1.0.2.1 ViewContext phone-camera request updater (`sub_1420b9640`).
// Sets [ViewContext+0xd6] = 1 (phone 1st-person request), [ViewContext+0xa4] = 2 (1st-person
// target state), and [ViewContext+0xed] = 1 (phone camera up) when the ped holds a phone.
const PHONE_CAM_RVA: usize = 0x020b_9640;
const PHONE_CAM_PROLOGUE: [u8; 13] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0xc6, 0x81, 0xed, 0x00, 0x00, 0x00, 0x00,
];
const PHONE_CAM_TAIL_RVA: usize = 0x020b_96b0;
const PHONE_CAM_TAIL: [u8; 33] = [
    0xf6, 0x80, 0x1f, 0x05, 0x00, 0x00, 0x01, 0x74, 0xdb, 0xb0, 0x01, 0x88, 0x86, 0xd6, 0x00, 0x00,
    0x00, 0xc7, 0x86, 0xa4, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x88, 0x86, 0xed, 0x00, 0x00,
    0x00,
];
const PHONE_CAM_MIN_IMAGE_SIZE: usize = 0x020b_96d5;

const VIEW_CTX_TARGET_STATE: usize = 0xa4;
const VIEW_CTX_PHONE_REQUEST: usize = 0xd6;
const VIEW_CTX_PHONE_UP: usize = 0xed;

// Retail GTA VI 1.0.2.1 `camItemInteractionCondition::Evaluate` (+0x43f71a0).
// Drives the dedicated handheld close-up phone camera in `camGameplayDirector` separately from
// ViewContext's first-person state (+0x20b9640).
const ITEM_CAM_COND_RVA: usize = 0x043f_71a0;
const ITEM_CAM_COND_PROLOGUE: [u8; 13] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xd0,
];
const ITEM_CAM_COND_TAIL_RVA: usize = 0x043f_7291;
const ITEM_CAM_COND_TAIL: [u8; 18] = [
    0x80, 0x7e, 0x18, 0x01, 0x0f, 0x85, 0x67, 0xff, 0xff, 0xff, 0x48, 0x89, 0xf9, 0xe8, 0xcd, 0xa6,
    0x15, 0xfc,
];
const ITEM_CAM_COND_MIN_IMAGE_SIZE: usize = 0x043f_72b0;
const ITEM_CAM_COND_FIELDS_OFF: usize = 0x14;

static PHONE_CAM_SUPPRESSED: AtomicU32 = AtomicU32::new(0);
static ITEM_CAM_SUPPRESSED: AtomicU32 = AtomicU32::new(0);
// Skip the cosmetic fade in third person. Never block the matching exit
// when the camera really entered first person, even if state is already -1.
fn skip_switch(suppress: bool, leaving: bool, first_person: bool) -> bool {
    suppress && !(leaving && first_person)
}

unsafe extern "C" fn before_phone_switch<const LEAVING: bool>(user: usize, regs: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if regs.is_null() {
            return;
        }
        // The skippable call ABI requires an explicit zero to proceed.
        unsafe { (*regs).rax = 0 };
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        let skip = skip_switch(
            this.bridge.should_suppress_third_person(mono_ms()),
            LEAVING,
            this.bridge.first_person_active.load(Ordering::Relaxed),
        );
        unsafe { (*regs).rax = u64::from(skip) };
    }));
}

thread_local! {
    static ITEM_CAM_COND_PTR: Cell<usize> = const { Cell::new(0) };
}

enum FrameKind {
    None,
    Phone,
    App,
    Camera { rgba: Vec<u8>, side: usize },
}

enum TakenFrame {
    Phone,
    App,
    Camera { rgba: Vec<u8>, side: usize },
}

struct RgbaSlots {
    native: Option<Display>,
    app_buf: Vec<u8>,
    app_ready: bool,
    app_active: bool,
    last_app: Option<Instant>,
    ready_buf: Vec<u8>,
    pending: FrameKind,
    stopped: bool,
}

impl RgbaSlots {
    fn clear_app(&mut self) {
        self.app_active = false;
        self.app_ready = false;
        self.last_app = None;
        if matches!(self.pending, FrameKind::App) {
            self.pending = FrameKind::None;
        }
    }
}

/// Zero-allocation double-buffered RGBA mailbox for phone frames, plus O(1) move slot for raw
/// camera viewfinder crops. Heavy Gallery compositing and viewfinder scaling run off the title
/// threads inside `encode_frames`.
struct LatestRgba {
    state: Mutex<RgbaSlots>,
    notify: Condvar,
}

impl LatestRgba {
    fn new() -> Self {
        Self {
            state: Mutex::new(RgbaSlots {
                native: None,
                app_buf: vec![0u8; RGBA_BYTES],
                app_ready: false,
                app_active: false,
                last_app: None,
                ready_buf: vec![0u8; RGBA_BYTES],
                pending: FrameKind::None,
                stopped: false,
            }),
            notify: Condvar::new(),
        }
    }

    fn publish_phone(&self, data: &[u8]) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match data.len() {
            APP_BYTES => {
                // The last batch of sprites can be the last draw for minutes.
                // Resample directly into the stream buffer without allocating.
                for (y, row) in slots
                    .app_buf
                    .as_chunks_mut::<{ WIDTH as usize * 4 }>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    let src_y = y * APP_HEIGHT as usize / HEIGHT as usize;
                    let src = &data[src_y * APP_WIDTH as usize * 4..];
                    for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let i = x * APP_WIDTH as usize / WIDTH as usize * 4;
                        pixel.copy_from_slice(&src[i..i + 4]);
                    }
                }
                // VISE warms the surface before attaching it. Keep even a single
                // draw, but never switch the stream based on dimensions alone.
                slots.app_ready = true;
            }
            RGBA_BYTES if !slots.app_active => {
                slots.ready_buf.copy_from_slice(data);
                slots.pending = FrameKind::Phone;
                drop(slots);
                self.notify.notify_one();
            }
            _ => {}
        }
    }

    fn update_display(&self, display: Option<Display>, fps: u32, now: Instant) -> bool {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // A temporarily missing hand or failed query says nothing about a
        // static app. Only a confirmed return to the native target closes it.
        if let Some(current) = display {
            if slots.native.is_none_or(|old| old.entity != current.entity) {
                slots.native = Some(current);
            }
            if slots.native.is_some_and(|old| old.target == current.target) {
                if slots.app_active {
                    slots.clear_app();
                }
            } else if slots.app_ready {
                slots.app_active = true;
            }
        }
        // Read every draw, coalesce at the viewer rate. The tick still flushes
        // the final buffered draw when the script stops drawing altogether.
        if slots.app_active
            && slots.app_ready
            && slots.last_app.is_none_or(|last| {
                now.duration_since(last) >= Duration::from_secs_f64(1.0 / fps.clamp(10, 60) as f64)
            })
        {
            slots.pending = FrameKind::App;
            slots.app_ready = false;
            slots.last_app = Some(now);
            self.notify.notify_one();
        }
        slots.app_active
    }

    fn publish_camera(&self, rgba: Vec<u8>, side: usize) {
        if side < 64 || rgba.len() < side * side * 4 {
            return;
        }
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        slots.pending = FrameKind::Camera { rgba, side };
        drop(slots);
        self.notify.notify_one();
    }

    fn take_into(&self, dst: &mut Vec<u8>, timeout: Duration) -> Option<TakenFrame> {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(slots.pending, FrameKind::None) && !slots.stopped {
            let (guard, _) = self
                .notify
                .wait_timeout(slots, timeout)
                .unwrap_or_else(|e| e.into_inner());
            slots = guard;
        }
        match std::mem::replace(&mut slots.pending, FrameKind::None) {
            FrameKind::None => None,
            FrameKind::Phone => {
                std::mem::swap(&mut slots.ready_buf, dst);
                Some(TakenFrame::Phone)
            }
            FrameKind::App => {
                std::mem::swap(&mut slots.app_buf, dst);
                slots.app_ready = false;
                Some(TakenFrame::App)
            }
            FrameKind::Camera { rgba, side } => Some(TakenFrame::Camera { rgba, side }),
        }
    }

    fn reset_phone(&self, stowed: bool) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(slots.pending, FrameKind::Phone) {
            slots.pending = FrameKind::None;
        }
        slots.clear_app();
        // A viewer can reconnect while a VISE page is still attached.
        // Keep the original target for the lifetime of the held phone.
        if stowed {
            slots.native = None;
        }
    }

    fn stop(&self) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        slots.stopped = true;
        drop(slots);
        self.notify.notify_all();
    }
}

struct Capture {
    latest: Arc<LatestRgba>,
    visible: Arc<AtomicBool>,
}

unsafe extern "C" fn read_screen(user: usize, _: u64, data: *const u8, size: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || data.is_null() || !matches!(size, RGBA_BYTES | APP_BYTES) {
            return;
        }
        // The watcher is removed before Capture is dropped. The host lends the pixels for this call.
        let capture = unsafe { &*(user as *const Capture) };
        if capture.visible.load(Ordering::Relaxed) {
            let bytes = unsafe { std::slice::from_raw_parts(data, size) };
            capture.latest.publish_phone(bytes);
        }
    }));
}

type PhoneSample = (bool, i32, i32, bool, bool);

/// The phone camera viewfinder's frame grab (read from the game's presented frame).
struct CameraFeed {
    seq: u32,
    pending: Option<(u32, Instant)>,
    last_request: Instant,
    last_frame: Instant,
}

impl CameraFeed {
    fn new() -> Self {
        Self {
            seq: 0,
            pending: None,
            last_request: Instant::now() - Duration::from_secs(1),
            last_frame: Instant::now(),
        }
    }
}

struct Watches {
    phone: u64,
    app: Option<u64>,
    interval: u32,
}

impl Watches {
    fn stop(self, host: Host) {
        host.screens().unwatch(self.phone);
        if let Some(app) = self.app {
            host.screens().unwatch(app);
        }
    }
}

struct Companion {
    host: Host,
    bridge: Arc<Bridge>,
    capture: Capture,
    watch: Mutex<Option<Watches>>,
    camera_feed: Mutex<CameraFeed>,
    input: Mutex<InputQueue>,
    phone_display: Option<PhoneDisplay>,
    phone_active: u64,
    phone_state: u64,
    phone_mode: u64,
    loading_screen: u64,
    can_use_phone: u64,
    faded_in: u64,
    phone_task: u64,
    cell_cam_active: Option<u64>,
    full_first_person_mode: Option<u64>,
    phone_interaction_for_state: Option<u64>,
    get_timecycle_index: Option<u64>,
    clear_timecycle_modifier: Option<u64>,
    pre_phone_timecycle: AtomicI32,
    cleared_phone_dof: AtomicBool,
    phone_cam_ctx: AtomicUsize,
    seen_item_conds: Mutex<Vec<(u32, [u8; 4])>>,
    last_phone_sample: Mutex<Option<PhoneSample>>,
    player_ped: u64,
    server: Mutex<Option<RunningServer>>,
    relay: Mutex<Option<managed::Managed>>,
    encoder: Mutex<Option<JoinHandle<()>>>,
}

fn verify_phone_cam_site(host: Host) -> bool {
    let base = host.title_base();
    if base == 0 || (host.title_image_size() as usize) < PHONE_CAM_MIN_IMAGE_SIZE {
        return false;
    }
    let mut prologue = [0u8; PHONE_CAM_PROLOGUE.len()];
    let mut tail = [0u8; PHONE_CAM_TAIL.len()];
    if !host.memory().read(base + PHONE_CAM_RVA, &mut prologue)
        || !host.memory().read(base + PHONE_CAM_TAIL_RVA, &mut tail)
    {
        return false;
    }
    check_phone_cam_bytes(&prologue, &tail)
}

fn check_phone_cam_bytes(prologue: &[u8], tail: &[u8]) -> bool {
    prologue == PHONE_CAM_PROLOGUE && tail == PHONE_CAM_TAIL
}

fn verify_item_cam_cond_site(host: Host) -> bool {
    let base = host.title_base();
    if base == 0 || (host.title_image_size() as usize) < ITEM_CAM_COND_MIN_IMAGE_SIZE {
        return false;
    }
    let mut prologue = [0u8; ITEM_CAM_COND_PROLOGUE.len()];
    let mut tail = [0u8; ITEM_CAM_COND_TAIL.len()];
    if !host.memory().read(base + ITEM_CAM_COND_RVA, &mut prologue)
        || !host.memory().read(base + ITEM_CAM_COND_TAIL_RVA, &mut tail)
    {
        return false;
    }
    check_item_cam_cond_bytes(&prologue, &tail)
}

fn check_item_cam_cond_bytes(prologue: &[u8], tail: &[u8]) -> bool {
    prologue == ITEM_CAM_COND_PROLOGUE && tail == ITEM_CAM_COND_TAIL
}

fn is_phone_cam_condition(
    target_hash: u32,
    include_phone: u8,
    check_51f_20: u8,
    active_phone_hash: u32,
) -> bool {
    include_phone == 1
        || check_51f_20 == 1
        || (active_phone_hash != 0 && target_hash == active_phone_hash)
}

unsafe extern "C" fn before_phone_cam(user: usize, regs: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || regs.is_null() {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        let ctx = unsafe { (*regs).rcx as usize };
        this.phone_cam_ctx.store(ctx, Ordering::Relaxed);
    }));
}

unsafe extern "C" fn after_phone_cam(user: usize, _: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        let ctx = this.phone_cam_ctx.swap(0, Ordering::Relaxed);
        if ctx == 0 {
            return;
        }
        if !this.bridge.should_suppress_third_person(mono_ms()) {
            return;
        }
        let mem = this.host.memory();
        let mut phone_up = [0u8; 1];
        if !mem.read(ctx + VIEW_CTX_PHONE_UP, &mut phone_up) || phone_up[0] != 1 {
            return;
        }
        // Clear the phone's 1st-person camera request while keeping the ped's mobile phone task
        // active so the character still holds and looks at the phone in 3rd person.
        let zero_u8 = [0u8; 1];
        let none_state = (-1i32).to_le_bytes();
        unsafe {
            let _ = mem.write(ctx + VIEW_CTX_PHONE_REQUEST, &zero_u8);
            let _ = mem.write(ctx + VIEW_CTX_TARGET_STATE, &none_state);
            let _ = mem.write(ctx + VIEW_CTX_PHONE_UP, &zero_u8);
        }
        if PHONE_CAM_SUPPRESSED.fetch_add(1, Ordering::Relaxed) < 4 {
            this.host.log(
                LogLevel::Info,
                &format!(
                    "iFruit Companion: suppressed ViewContext phone 1P request (ctx={ctx:#x})"
                ),
            );
        }
    }));
}

unsafe extern "C" fn before_item_cam_cond(user: usize, regs: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || regs.is_null() {
            return;
        }
        let cond = unsafe { (*regs).rcx as usize };
        ITEM_CAM_COND_PTR.set(cond);
    }));
}

unsafe extern "C" fn after_item_cam_cond(user: usize, regs: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let cond = ITEM_CAM_COND_PTR.replace(0);
        if user == 0 || cond == 0 || regs.is_null() {
            return;
        }
        if unsafe { (*regs).rax & 0xff } == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        // Suppress the handheld item-interaction camera from the moment the phone opens.
        // Waiting for the script tick to publish `visible` lets the camera director start
        // the close-up camera for a frame first, which plays its black switch fade and
        // leaves the 3rd-person view briefly off.
        if !this.bridge.should_suppress_third_person(mono_ms()) {
            return;
        }
        let mut b = [0u8; 8];
        if !this
            .host
            .memory()
            .read(cond + ITEM_CAM_COND_FIELDS_OFF, &mut b)
        {
            return;
        }
        let target_hash = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let flags = [b[4], b[5], b[6], b[7]];
        if let Ok(mut seen) = this.seen_item_conds.try_lock()
            && seen.len() < 8
            && !seen.contains(&(target_hash, flags))
        {
            seen.push((target_hash, flags));
            this.host.log(
                LogLevel::Info,
                &format!(
                    "iFruit item cam cond true (visible={}): hash={target_hash:#010x} include_phone={} check_state={} check_51f_20={} check_task_14b={}",
                    this.bridge.visible.load(Ordering::Relaxed),
                    flags[0], flags[1], flags[2], flags[3]
                ),
            );
        }
        let active_phone_hash = this.bridge.phone_interaction_hash.load(Ordering::Relaxed);
        if is_phone_cam_condition(target_hash, flags[0], flags[2], active_phone_hash) {
            unsafe {
                (*regs).rax = 0;
            }
            if ITEM_CAM_SUPPRESSED.fetch_add(1, Ordering::Relaxed) < 4 {
                this.host.log(
                    LogLevel::Info,
                    &format!(
                        "iFruit Companion: suppressed handheld phone close-up camera (hash={target_hash:#010x}, include_phone={}, check_51f_20={}, active_hash={active_phone_hash:#010x})",
                        flags[0], flags[2]
                    ),
                );
            }
        }
    }));
}

unsafe extern "C" fn on_stay_third_person(user: usize, _: ConfigId, value: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        this.bridge
            .stay_third_person
            .store(value, Ordering::Relaxed);
        this.bridge.notify_status();
    }));
}

unsafe extern "C" fn on_stream_fps(user: usize, _: ConfigId, value: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        this.bridge
            .stream_fps
            .store(value.clamp(10, 60) as u32, Ordering::Relaxed);
        this.bridge.notify_status();
    }));
}

unsafe extern "C" fn on_jpeg_quality(user: usize, _: ConfigId, value: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        this.bridge
            .jpeg_quality
            .store(value.clamp(35, 90) as u8, Ordering::Relaxed);
        this.bridge.notify_status();
    }));
}

/// Capture/request interval with a small jitter allowance so display frames slightly shorter than
/// `1000 / target_fps` are never skipped by beat-frequency rounding.
fn frame_interval_ms(target_fps: u32) -> u32 {
    let fps = target_fps.clamp(10, 60);
    if fps >= 60 {
        8
    } else {
        (1000 / fps).saturating_sub(2).max(8)
    }
}

impl Companion {
    /// While the phone camera's viewfinder is up, the title does not draw the phone screen:
    /// read the centre square of the game's presented frame and stream it instead.
    fn pump_camera(&self, camera_mode: bool, interval_ms: u32) {
        let mut feed = self.camera_feed.lock().unwrap_or_else(|e| e.into_inner());
        if !camera_mode || !self.bridge.has_viewer() {
            feed.pending = None;
            return;
        }
        let gpu = self.host.gpu_ext();
        if gpu.card_grab_has_ready() {
            if let Some((_seq, w, h, _crop, rgba)) = gpu.card_grab_take_cropped() {
                let side = w.min(h) as usize;
                if side >= 64 && w == h && rgba.len() >= side * side * 4 {
                    self.capture.latest.publish_camera(rgba, side);
                    feed.last_frame = Instant::now();
                }
            }
            feed.pending = None;
        }
        if let Some((_, at)) = feed.pending {
            if at.elapsed() < Duration::from_millis(200) {
                return;
            }
            feed.pending = None;
        }
        let now = Instant::now();
        if feed.last_request.elapsed() < Duration::from_millis(u64::from(interval_ms)) {
            return;
        }
        if let Some((fw, fh)) = gpu.card_grab_last_extent() {
            let side = fw.min(fh);
            if side < 64 {
                return;
            }
            let rect = [(fw - side) / 2, (fh - side) / 2, side, side];
            feed.seq = feed.seq.wrapping_add(1);
            gpu.card_grab_request_cropped(feed.seq, Some(rect));
            feed.pending = Some((feed.seq, now));
            feed.last_request = now;
        }
    }
}

impl NativeMod for Companion {
    fn init(host: Host) -> Result<Self, String> {
        let config_path = Path::new(host.data_dir()).join("companion.json");
        let (config, created) = server::Config::load_or_create(&config_path)?;
        if created {
            host.log(
                LogLevel::Info,
                &format!(
                    "iFruit Companion: created pairing credentials at {} (match Vodka's ifruit_companion.json to share one pairing)",
                    config_path.display()
                ),
            );
        }
        let natives = host.natives();
        let player_ped = natives
            .resolve("PLAYER::PLAYER_PED_ID")
            .ok_or("player native unavailable")?;
        let phone_active = natives
            .resolve("MOBILE::_IS_PED_MOBILE_PHONE_ACTIVE")
            .ok_or("phone native unavailable")?;
        let phone_state = natives
            .resolve("MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED")
            .ok_or("phone state unavailable")?;
        let phone_mode = natives
            .resolve("MOBILE::_GET_PLAYER_MOBILE_PHONE_MODE")
            .ok_or("phone mode unavailable")?;
        let loading_screen = natives
            .resolve("DLC::GET_IS_LOADING_SCREEN_ACTIVE")
            .ok_or("loading screen native unavailable")?;
        let can_use_phone = natives
            .resolve("MOBILE::_CAN_PED_USE_MOBILE_PHONE")
            .ok_or("phone permission native unavailable")?;
        let faded_in = natives
            .resolve("CAMERA::IS_SCREEN_FADED_IN")
            .ok_or("screen fade native unavailable")?;
        let phone_task = natives
            .resolve("PED::IS_PED_RUNNING_MOBILE_PHONE_TASK")
            .ok_or("phone task native unavailable")?;
        let cell_cam_active = natives.resolve("MOBILE::_IS_CELL_CAM_ACTIVE_FOR_PED");
        let full_first_person_mode = natives.resolve("CAMERA::_IS_IN_FULL_FIRST_PERSON_MODE");
        let phone_interaction_for_state =
            natives.resolve("MOBILE::_GET_MOBILE_PHONE_ITEM_INTERACTION_FOR_STATE");
        let get_timecycle_index = natives.resolve("GRAPHICS::GET_TIMECYCLE_MODIFIER_INDEX");
        let clear_timecycle_modifier = natives.resolve("GRAPHICS::CLEAR_TIMECYCLE_MODIFIER");

        let bridge = Arc::new(Bridge::new(config));
        let server = RunningServer::start(Arc::clone(&bridge))?;
        let latest = Arc::new(LatestRgba::new());
        let encoder = thread::Builder::new()
            .name("ifruit-jpeg".into())
            .spawn({
                let bridge = Arc::clone(&bridge);
                let latest = Arc::clone(&latest);
                move || encode_frames(host, &bridge, &latest)
            })
            .map_err(|error| error.to_string())?;

        Ok(Self {
            host,
            capture: Capture {
                latest,
                visible: Arc::clone(&bridge.visible),
            },
            bridge,
            watch: Mutex::new(None),
            camera_feed: Mutex::new(CameraFeed::new()),
            input: Mutex::new(InputQueue::new(Instant::now())),
            phone_display: PhoneDisplay::resolve(&natives),
            phone_active,
            phone_state,
            phone_mode,
            loading_screen,
            can_use_phone,
            faded_in,
            phone_task,
            cell_cam_active,
            full_first_person_mode,
            phone_interaction_for_state,
            get_timecycle_index,
            clear_timecycle_modifier,
            pre_phone_timecycle: AtomicI32::new(-1),
            cleared_phone_dof: AtomicBool::new(false),
            phone_cam_ctx: AtomicUsize::new(0),
            seen_item_conds: Mutex::new(Vec::new()),
            last_phone_sample: Mutex::new(None),
            player_ped,
            server: Mutex::new(Some(server)),
            relay: Mutex::new(managed::pengvin(host, &config_path)),
            encoder: Mutex::new(Some(encoder)),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = host.config();
        if let Some(id) = cfg.register_bool(
            "stay_third_person",
            "Keep 3rd-person camera on phone",
            "Prevents switching into first-person zoom when the in-game phone is open with an active companion viewer (Camera/Waink viewfinder still switches normally).",
            true,
            Some(on_stay_third_person),
            user,
        ) {
            self.bridge
                .stay_third_person
                .store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_int(
            "stream_fps",
            "Companion stream FPS",
            "Target capture rate for the paired Android app (10-60 FPS); 60 keeps scroll/typing lag down.",
            60,
            10,
            60,
            5,
            Some(on_stream_fps),
            user,
        ) {
            self.bridge
                .stream_fps
                .store(cfg.get_int(id).clamp(10, 60) as u32, Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_int(
            "jpeg_quality",
            "Companion JPEG quality",
            "JPEG encoding quality for streamed phone frames (35-90).",
            62,
            35,
            90,
            5,
            Some(on_jpeg_quality),
            user,
        ) {
            self.bridge
                .jpeg_quality
                .store(cfg.get_int(id).clamp(35, 90) as u8, Ordering::Relaxed);
        }

        let hooked_view = if verify_phone_cam_site(host) {
            let hooked = unsafe {
                host.hooks().stage_entry(
                    host.title_base() + PHONE_CAM_RVA,
                    &PHONE_CAM_PROLOGUE,
                    Some(before_phone_cam),
                    Some(after_phone_cam),
                    user,
                    None,
                )
            };
            host.log(
                if hooked {
                    LogLevel::Info
                } else {
                    LogLevel::Warn
                },
                if hooked {
                    "iFruit Companion: 3rd-person ViewContext hook staged at +0x20b9640"
                } else {
                    "iFruit Companion: failed to stage 3rd-person ViewContext hook at +0x20b9640"
                },
            );
            hooked
        } else {
            host.log(
                LogLevel::Warn,
                "iFruit Companion: title bytes differ at +0x20b9640; ViewContext hook skipped",
            );
            false
        };

        let hooked_item = if verify_item_cam_cond_site(host) {
            let hooked = unsafe {
                host.hooks().stage_entry(
                    host.title_base() + ITEM_CAM_COND_RVA,
                    &ITEM_CAM_COND_PROLOGUE,
                    Some(before_item_cam_cond),
                    Some(after_item_cam_cond),
                    user,
                    None,
                )
            };
            host.log(
                if hooked {
                    LogLevel::Info
                } else {
                    LogLevel::Warn
                },
                if hooked {
                    "iFruit Companion: 3rd-person handheld phone camera hook staged at +0x43f71a0"
                } else {
                    "iFruit Companion: failed to stage handheld phone camera hook at +0x43f71a0"
                },
            );
            hooked
        } else {
            host.log(
                LogLevel::Warn,
                "iFruit Companion: title bytes differ at +0x43f71a0; handheld phone camera hook skipped",
            );
            false
        };

        self.bridge
            .third_person_hooked
            .store(hooked_view && hooked_item, Ordering::Relaxed);

        // The phone's 1P view switch only plays the switch's fade effect; skip that call while
        // staying in third person so the phone opens without the black fade flash.
        let base = self.host.title_base();
        let hooked_fade_in = unsafe {
            self.host.hooks().stage_call(
                base + 0x1bb_d909,
                base + 0x420_f3e0,
                Some(before_phone_switch::<false>),
                None,
                user,
                None,
                true,
            )
        };
        let hooked_fade_out = unsafe {
            self.host.hooks().stage_call(
                base + 0x1bb_d87e,
                base + 0x420_f460,
                Some(before_phone_switch::<true>),
                None,
                user,
                None,
                true,
            )
        };
        if !(hooked_fade_in && hooked_fade_out) {
            self.host.log(
                LogLevel::Warn,
                &format!(
                    "iFruit Companion: phone switch fade hook failed (in={hooked_fade_in}, out={hooked_fade_out})"
                ),
            );
        }

        // Real positional touch for the phone apps (fwuiWidget focus), ported from
        // jf-pc-native-controls. Optional: everything else works without it.
        let _ = HOST_HANDLE.set(self.host);
        let touch_hooked =
            unsafe { phone_touch::install_phone(self.host, Arc::clone(&self.bridge)) };
        if !touch_hooked {
            self.host.log(
                LogLevel::Warn,
                "iFruit Companion: phone touch hooks unavailable; companion app falls back to gesture input",
            );
        }
        Ok(())
    }

    fn tick(&self, _: u32, _: f64, player_ready: bool) {
        if self.bridge.has_viewer() {
            self.bridge
                .viewer_last_ms
                .store(mono_ms(), Ordering::Relaxed);
        }
        let sample = if player_ready {
            let natives = self.host.natives();
            // The host calls tick on the script thread. PengVIn ped handles occupy two cells.
            unsafe {
                natives.call::<2>(self.player_ped, &[]).and_then(|ped| {
                    let active = natives.call::<1>(self.phone_active, &ped)?[0] as u8 != 0;
                    let state = natives.call::<1>(self.phone_state, &ped)?[0] as u32 as i32;
                    let mode = natives.call::<1>(self.phone_mode, &ped)?[0] as u32 as i32;
                    let cell_cam = self
                        .cell_cam_active
                        .and_then(|id| natives.call::<1>(id, &ped))
                        .is_some_and(|r| r[0] as u8 != 0);
                    let fp_cam = self
                        .full_first_person_mode
                        .and_then(|id| natives.call::<1>(id, &[]))
                        .is_some_and(|r| r[0] as u8 != 0);
                    Some((ped, active, state, mode, cell_cam, fp_cam))
                })
            }
        } else {
            None
        };
        let state_sample = sample.map(|(_, a, s, m, c, f)| (a, s, m, c, f));
        let mut last = self.last_phone_sample.lock().unwrap();
        if state_sample != *last {
            *last = state_sample;
            if let Some((active, state, mode, cell_cam, fp_cam)) = state_sample {
                self.host.log(
                    LogLevel::Info,
                    &format!(
                        "iFruit phone state active={active}, state={state}, mode={mode}, cell_cam={cell_cam}, fp={fp_cam}"
                    ),
                );
            }
        }
        drop(last);
        let PhoneStatus {
            visible,
            interactive: interactive_open,
            ready,
        } = sample
            .map(|(ped, active, state, ..)| self.phone_status(&ped, active, state))
            .unwrap_or_default();
        self.bridge.ready.store(ready, Ordering::Relaxed);
        let cell_cam = state_sample.is_some_and(|(_, _, _, cell_cam, _)| cell_cam);
        let fp_cam = state_sample.is_some_and(|(_, _, _, _, fp_cam)| fp_cam);
        // The phone camera's viewfinder (Camera app, selfie prompts) is not drawn on the phone
        // screen; the title switches the whole view to the square viewfinder and reports phone
        // state 13 (rear camera) or 14 (selfie) — cell_cam is not raised in this build. Stream
        // the game frame instead.
        let camera_mode = interactive_open
            && state_sample
                .is_some_and(|(_, state, _, cell_cam, _)| cell_cam || state == 13 || state == 14);
        self.bridge
            .camera_active
            .store(camera_mode, Ordering::Relaxed);
        self.bridge
            .cell_cam_active
            .store(interactive_open && cell_cam, Ordering::Relaxed);
        self.bridge
            .first_person_active
            .store(fp_cam, Ordering::Relaxed);

        let now_ms = mono_ms();
        let was_visible = self.bridge.visible.swap(visible, Ordering::Relaxed);
        if visible && self.bridge.has_viewer() {
            self.bridge.suppress_latch.store(true, Ordering::Relaxed);
            self.bridge
                .suppress_until_ms
                .store(now_ms.saturating_add(2500), Ordering::Relaxed);
        } else if !visible && was_visible {
            self.bridge.suppress_latch.store(false, Ordering::Relaxed);
            self.bridge
                .suppress_until_ms
                .store(now_ms.saturating_add(450), Ordering::Relaxed);
            self.bridge.stow_active.store(false, Ordering::Relaxed);
        } else if !visible && !self.bridge.has_viewer() {
            self.bridge.suppress_latch.store(false, Ordering::Relaxed);
        }

        if player_ready {
            let natives = self.host.natives();
            if !visible {
                if let Some(id) = self.get_timecycle_index
                    && let Some(r) = unsafe { natives.call::<1>(id, &[]) }
                {
                    self.pre_phone_timecycle
                        .store(r[0] as u32 as i32, Ordering::Relaxed);
                }
                self.cleared_phone_dof.store(false, Ordering::Relaxed);
            } else if self.bridge.should_suppress_third_person(now_ms) {
                if let Some((ped, _, state, _, _, _)) = sample
                    && state >= 0
                    && let Some(id) = self.phone_interaction_for_state
                    && let Some(r) =
                        unsafe { natives.call::<1>(id, &[ped[0], ped[1], state as u32 as u64]) }
                {
                    let hash = r[0] as u32;
                    if hash != 0 {
                        let prev = self
                            .bridge
                            .phone_interaction_hash
                            .swap(hash, Ordering::Relaxed);
                        if prev != hash {
                            self.host.log(
                                LogLevel::Info,
                                &format!(
                                    "iFruit phone interaction hash={hash:#010x} (state={state})"
                                ),
                            );
                        }
                    }
                }
                if let (Some(get_id), Some(clear_id)) =
                    (self.get_timecycle_index, self.clear_timecycle_modifier)
                    && let Some(r) = unsafe { natives.call::<1>(get_id, &[]) }
                {
                    let tc = r[0] as u32 as i32;
                    let pre = self.pre_phone_timecycle.load(Ordering::Relaxed);
                    if tc >= 0 && tc != pre {
                        let _ = unsafe { natives.call::<0>(clear_id, &[]) };
                        if !self.cleared_phone_dof.swap(true, Ordering::Relaxed) {
                            self.host.log(
                                LogLevel::Info,
                                &format!(
                                    "iFruit Companion: cleared phone DOF timecycle modifier (tc={tc}, pre={pre})"
                                ),
                            );
                        }
                    }
                }
            }
        }

        if visible != was_visible {
            if !visible {
                self.bridge.latest.send_replace(None);
            }
            self.host.log(
                LogLevel::Info,
                if visible {
                    "iFruit Companion: phone opened"
                } else {
                    "iFruit Companion: phone stowed"
                },
            );
        }

        let target_fps = self.bridge.stream_fps.load(Ordering::Relaxed).clamp(10, 60);
        let target_every_ms = frame_interval_ms(target_fps);
        let mut watch = self.watch.lock().unwrap();
        let watching = visible && self.bridge.has_viewer() && !camera_mode;
        if watching {
            let needs_restart = match *watch {
                Some(ref handles) => handles.interval != target_every_ms,
                None => true,
            };
            if needs_restart {
                if let Some(handles) = watch.take() {
                    handles.stop(self.host);
                }
                let watcher = ScreenWatcher {
                    size: ScreenWatcher::SIZE_V1_4,
                    width: WIDTH,
                    height: HEIGHT,
                    read_x: 0,
                    read_y: 0,
                    read_width: WIDTH,
                    read_height: HEIGHT,
                    read_every_ms: target_every_ms,
                    on_read: Some(read_screen),
                };
                let user = &self.capture as *const Capture as usize;
                *watch = self.host.screens().watch(&watcher, user).map(|phone| {
                    let app = self.host.screens().watch(
                        &ScreenWatcher {
                            width: APP_WIDTH,
                            height: APP_HEIGHT,
                            read_width: APP_WIDTH,
                            read_height: APP_HEIGHT,
                            // Some apps only draw a batch three times, then idle.
                            read_every_ms: 1,
                            ..watcher
                        },
                        user,
                    );
                    Watches {
                        phone,
                        app,
                        interval: target_every_ms,
                    }
                });
            }
        } else if let Some(handles) = watch.take() {
            handles.stop(self.host);
            self.capture.latest.reset_phone(!visible);
            self.bridge.latest.send_replace(None);
        } else if was_visible && !visible {
            self.capture.latest.reset_phone(true);
        }
        let app = if visible && !camera_mode {
            let display = sample.and_then(|(ped, ..)| {
                self.phone_display
                    .as_ref()?
                    .sample(&self.host.natives(), &ped)
            });
            self.capture
                .latest
                .update_display(display, target_fps, Instant::now())
        } else {
            false
        };
        self.bridge.app_screen.store(app, Ordering::Relaxed);
        if !app && let Some(handles) = watch.as_ref() {
            gallery::paint_if_needed(&self.host, handles.phone);
        }
        drop(watch);
        self.pump_camera(camera_mode, target_every_ms);

        let touch_active = visible && interactive_open && !camera_mode;
        self.bridge
            .interactive
            .store(touch_active, Ordering::Relaxed);
        phone_touch::set_active(touch_active && !app);

        let focused =
            ready && self.host.input().window_focused() && !self.host.input_ext().focus_held();
        self.bridge.window_focused.store(focused, Ordering::Relaxed);
        if camera_mode && focused {
            self.bridge.camera.prewarm(&self.bridge);
        } else {
            self.bridge.camera.clear_pending();
        }
        if let Ok(mut input) = self.input.try_lock() {
            input.tick(
                Instant::now(),
                |key, down| self.host.input_ext().inject_key(key, down),
                &self.bridge,
                visible,
                interactive_open,
                focused,
            );
        }
        self.bridge.notify_status();
    }

    fn shutdown(&self) {
        drop(self.relay.lock().unwrap().take());
        if let Some(handles) = self.watch.lock().unwrap().take() {
            handles.stop(self.host);
        }
        self.bridge.window_focused.store(false, Ordering::Relaxed);
        self.bridge.camera_active.store(false, Ordering::Relaxed);
        self.bridge.camera.shutdown();
        phone_touch::disarm();
        self.bridge.stopping.store(true, Ordering::Relaxed);
        self.capture.latest.stop();
        if let Some(server) = self.server.lock().unwrap().take() {
            drop(server);
        }
        if let Some(encoder) = self.encoder.lock().unwrap().take() {
            let _ = encoder.join();
        }
        if let Ok(input) = self.input.lock()
            && let Some((key, _, _)) = input.held
        {
            self.host.input_ext().inject_key(key, false);
        }
    }
}

struct FrameEncoder {
    turbo: Option<jpeg::Turbo>,
    previous: Vec<u8>,
    previous_quality: u8,
    rgb: Vec<u8>,
    jpeg: Vec<u8>,
}

impl FrameEncoder {
    fn new() -> Self {
        Self {
            turbo: jpeg::Turbo::new(),
            previous: vec![0; RGBA_BYTES],
            previous_quality: 0,
            rgb: Vec::with_capacity((WIDTH * HEIGHT * 3) as usize),
            jpeg: Vec::with_capacity(48 * 1024),
        }
    }

    fn compress(&mut self, rgba: &[u8], quality: u8) -> Option<&[u8]> {
        if let Some(turbo) = &mut self.turbo
            && let Some(bytes) = turbo.encode(rgba, quality)
        {
            return Some(bytes);
        }
        self.rgb.clear();
        for pixel in rgba.as_chunks::<4>().0 {
            self.rgb.extend_from_slice(&pixel[..3]);
        }
        self.jpeg.clear();
        JpegEncoder::new_with_quality(&mut self.jpeg, quality)
            .encode(&self.rgb, WIDTH, HEIGHT, ExtendedColorType::Rgb8)
            .ok()?;
        Some(&self.jpeg)
    }

    fn encode(&mut self, bridge: &Bridge, rgba: &mut Vec<u8>) -> bool {
        let quality = bridge.jpeg_quality.load(Ordering::Relaxed).clamp(35, 90);
        // A sampled hash misses narrow changes like cursors and text strokes.
        // Swap buffers after encoding so exact comparison needs no new copies.
        if self.previous_quality == quality
            && self.previous == *rgba
            && bridge.latest.borrow().is_some()
        {
            return false;
        }
        let Some(bytes) = self.compress(rgba, quality) else {
            return false;
        };
        if !bridge.publish(bytes) {
            return false;
        }
        std::mem::swap(&mut self.previous, rgba);
        self.previous_quality = quality;
        true
    }
}

fn encode_frames(host: Host, bridge: &Bridge, latest: &LatestRgba) {
    let mut rgba = vec![0u8; RGBA_BYTES];
    let mut gallery_buf = Vec::with_capacity(RGBA_BYTES);
    let mut encoder = FrameEncoder::new();
    host.log(
        LogLevel::Info,
        if encoder.turbo.is_some() {
            "iFruit JPEG encoder: TurboJPEG"
        } else {
            "iFruit JPEG encoder: image"
        },
    );
    let mut last_push = Instant::now();

    while !bridge.stopping.load(Ordering::Relaxed) {
        let taken = latest.take_into(&mut rgba, Duration::from_millis(200));
        if bridge.stopping.load(Ordering::Relaxed) {
            break;
        }
        if !bridge.visible.load(Ordering::Relaxed) || !bridge.has_viewer() {
            continue;
        }
        gallery::prepare_if_needed();
        let encoded = match taken {
            Some(TakenFrame::Phone) => {
                if gallery::overlay(&rgba, &mut gallery_buf) && gallery_buf.len() == RGBA_BYTES {
                    encoder.encode(bridge, &mut gallery_buf)
                } else {
                    encoder.encode(bridge, &mut rgba)
                }
            }
            Some(TakenFrame::App) => encoder.encode(bridge, &mut rgba),
            Some(TakenFrame::Camera {
                rgba: cam_rgba,
                side,
            }) => {
                camera::compose_frame(&cam_rgba, side, &mut rgba);
                encoder.encode(bridge, &mut rgba)
            }
            None => false,
        };
        if encoded {
            last_push = Instant::now();
        } else if last_push.elapsed() >= KEEPALIVE_INTERVAL {
            bridge.latest.send_if_modified(|frame| frame.is_some());
            last_push = Instant::now();
        }
    }
}

declare_mod!(Companion);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_cam_byte_verification_matches_expected() {
        assert!(check_phone_cam_bytes(&PHONE_CAM_PROLOGUE, &PHONE_CAM_TAIL));
        let mut bad = PHONE_CAM_PROLOGUE;
        bad[0] ^= 1;
        assert!(!check_phone_cam_bytes(&bad, &PHONE_CAM_TAIL));
        let mut bad_tail = PHONE_CAM_TAIL;
        bad_tail[12] ^= 1;
        assert!(!check_phone_cam_bytes(&PHONE_CAM_PROLOGUE, &bad_tail));
    }

    #[test]
    fn item_cam_cond_byte_verification_matches_expected() {
        assert!(check_item_cam_cond_bytes(
            &ITEM_CAM_COND_PROLOGUE,
            &ITEM_CAM_COND_TAIL
        ));
        let mut bad = ITEM_CAM_COND_PROLOGUE;
        bad[0] ^= 1;
        assert!(!check_item_cam_cond_bytes(&bad, &ITEM_CAM_COND_TAIL));
        let mut bad_tail = ITEM_CAM_COND_TAIL;
        bad_tail[4] ^= 1;
        assert!(!check_item_cam_cond_bytes(
            &ITEM_CAM_COND_PROLOGUE,
            &bad_tail
        ));
    }

    #[test]
    fn phone_cam_condition_matches_flags_or_active_hash() {
        assert!(is_phone_cam_condition(0x1111_2222, 1, 0, 0));
        assert!(is_phone_cam_condition(0x1111_2222, 0, 1, 0));
        assert!(is_phone_cam_condition(0xabcd_1234, 0, 0, 0xabcd_1234));
        assert!(!is_phone_cam_condition(0x1111_2222, 0, 0, 0xabcd_1234));
        assert!(!is_phone_cam_condition(0, 0, 0, 0));
    }

    #[test]
    fn real_first_person_exit_is_never_suppressed() {
        assert!(!skip_switch(true, true, true));
        assert!(skip_switch(true, false, true));
        assert!(skip_switch(true, true, false));
        assert!(!skip_switch(false, false, false));
    }

    #[test]
    fn repeat_key_gap_exceeds_distinct_key_gap() {
        assert!(WAIT_AFTER_SAME_KEY > WAIT_AFTER_PRESS);
    }

    fn display(target: i32) -> Option<Display> {
        Some(Display {
            entity: [123, 456],
            target,
        })
    }

    #[test]
    fn vise_page_survives_background_phone_redraws() {
        let mailbox = LatestRgba::new();
        let mut app = vec![0u8; 690 * 1206 * 4];
        for pixel in app.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[4, 6, 5, 255]);
        }
        app[690 * 603 * 4..].fill(200);
        let now = Instant::now();
        assert!(!mailbox.update_display(display(7), 60, now));
        mailbox.publish_phone(&app);
        assert!(!mailbox.update_display(display(7), 60, now));
        assert!(mailbox.update_display(display(9), 60, now));
        mailbox.publish_phone(&vec![99; RGBA_BYTES]);
        let mut out = vec![0; RGBA_BYTES];
        assert!(matches!(
            mailbox.take_into(&mut out, Duration::ZERO),
            Some(TakenFrame::App)
        ));
        assert_eq!(out.len(), RGBA_BYTES);
        assert_eq!(&out[..4], &[4, 6, 5, 255]);
        assert_eq!(out[RGBA_BYTES - 1], 200);

        mailbox.publish_phone(&app);
        mailbox.reset_phone(false);
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.publish_phone(&app);
        assert!(mailbox.update_display(display(9), 60, now));
        mailbox.reset_phone(true);
        assert!(!mailbox.update_display(display(9), 60, now));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.publish_phone(&vec![99; RGBA_BYTES]);
        assert!(matches!(
            mailbox.take_into(&mut out, Duration::ZERO),
            Some(TakenFrame::Phone)
        ));
        assert_eq!(out[0], 99);
    }

    #[test]
    fn vise_close_resumes_phone_without_stopping_watchers() {
        let mailbox = LatestRgba::new();
        let mut out = vec![0; RGBA_BYTES];
        let phone = vec![99; RGBA_BYTES];
        let now = Instant::now();
        assert!(!mailbox.update_display(display(0), 30, now));
        let app = vec![42; APP_BYTES];
        mailbox.publish_phone(&app);
        assert!(mailbox.update_display(display(12), 30, now));
        mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        assert_eq!(out[0], 42);
        for _ in 0..600 {
            mailbox.publish_phone(&phone);
        }
        let later = now + Duration::from_secs(300);
        assert!(mailbox.update_display(None, 30, later));
        assert!(mailbox.update_display(display(12), 30, later));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        // An in-flight draw must neither survive close nor reactivate the app.
        mailbox.publish_phone(&app);
        assert!(mailbox.update_display(display(12), 30, later));
        assert!(!mailbox.update_display(display(0), 30, later));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.publish_phone(&app);
        assert!(!mailbox.update_display(display(0), 30, later));
        mailbox.publish_phone(&phone);
        assert!(matches!(
            mailbox.take_into(&mut out, Duration::ZERO),
            Some(TakenFrame::Phone)
        ));
        assert_eq!(out[0], 99);
    }

    #[test]
    fn vise_last_draw_is_sent_at_viewer_rate_without_another_draw() {
        let mailbox = LatestRgba::new();
        let mut out = vec![0; RGBA_BYTES];
        let now = Instant::now();
        mailbox.update_display(display(7), 10, now);
        mailbox.publish_phone(&vec![1; APP_BYTES]);
        mailbox.update_display(display(8), 10, now);
        mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        assert_eq!(out[0], 1);
        mailbox.publish_phone(&vec![2; APP_BYTES]);
        mailbox.publish_phone(&vec![3; APP_BYTES]);
        mailbox.update_display(display(8), 10, now + Duration::from_millis(99));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.update_display(display(8), 10, now + Duration::from_millis(100));
        mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        assert_eq!(out[0], 3);
    }

    #[test]
    fn latest_rgba_keeps_freshest_frame() {
        let mailbox = LatestRgba::new();
        let mut f1 = vec![1u8; RGBA_BYTES];
        let mut f2 = vec![2u8; RGBA_BYTES];
        f1[0] = 0x11;
        f2[0] = 0x22;
        mailbox.publish_phone(&f1);
        mailbox.publish_phone(&f2);
        let mut out = vec![0u8; RGBA_BYTES];
        assert!(matches!(
            mailbox.take_into(&mut out, Duration::from_millis(50)),
            Some(TakenFrame::Phone)
        ));
        assert_eq!(out[0], 0x22);
    }
}
