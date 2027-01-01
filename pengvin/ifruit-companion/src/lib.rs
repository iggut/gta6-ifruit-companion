mod android_tile;
mod camera;
mod forward_video;
mod forward_video_enc;
mod gallery;
mod grid;
mod input_queue;
mod jpeg;
mod managed;
mod mirror;
#[allow(dead_code)]
mod mod_manifest;
mod navigation;
mod phone_audio;
mod phone_display;
mod phone_kit;
mod phone_state;
mod phone_touch;
mod phone_view;
mod phone_weapon;
mod preview;
mod provider;
mod server;
mod story_call_audio;
use server::cues;
mod vise;
mod wake;
mod ws;

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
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
use phone_display::PhoneDisplay;
use phone_state::PhoneStatus;
use server::{Bridge, RunningServer};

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

#[derive(Clone, Copy)]
struct FrameStamp {
    epoch: u64,
    route: u32,
}

struct RgbaSlots {
    phone_route: u32,
    app_route: u32,
    buffered_app: Option<u64>,
    rejected: Option<u64>,
    app_buf: Vec<u8>,
    app_ready: bool,
    attached: Option<u64>,
    last_app: Option<(Instant, u32)>,
    app_interval: Duration,
    ready_buf: Vec<u8>,
    pending: FrameKind,
    stopped: bool,
}

/// Zero-allocation double-buffered RGBA mailbox for phone frames, plus O(1) move slot for raw
/// camera viewfinder crops. Heavy Gallery compositing and viewfinder scaling run off the title
/// threads inside `encode_frames`.
struct LatestRgba {
    cadence: CaptureCadence,
    route: Arc<AtomicU32>,
    epoch: AtomicU64,
    state: Mutex<RgbaSlots>,
    notify: Condvar,
}

impl LatestRgba {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_route(Arc::new(AtomicU32::new(1)))
    }

    fn current(&self, stamp: FrameStamp) -> bool {
        stamp.epoch == self.epoch.load(Ordering::Acquire)
            && stamp.route == self.route.load(Ordering::Acquire)
    }

    fn with_route(route: Arc<AtomicU32>) -> Self {
        Self {
            cadence: CaptureCadence::default(),
            route,
            epoch: AtomicU64::new(0),
            state: Mutex::new(RgbaSlots {
                phone_route: 0,
                app_route: 0,
                buffered_app: None,
                rejected: None,
                app_buf: vec![0u8; RGBA_BYTES],
                app_ready: false,
                attached: None,
                last_app: None,
                app_interval: Duration::ZERO,
                ready_buf: vec![0u8; RGBA_BYTES],
                pending: FrameKind::None,
                stopped: false,
            }),
            notify: Condvar::new(),
        }
    }

    // The encoder may be finishing a JPEG from the old app while the
    // script thread changes screens. Invalidate it before clearing the cache.
    fn invalidate(&self) {
        self.retire(false);
    }

    fn retire(&self, protect: bool) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // A native callback racing the switch must not enter the new epoch
        // while the target watcher is still being reconfigured.
        if protect {
            slots.attached = Some(0);
        }
        self.epoch.fetch_add(1, Ordering::Release);
        self.cadence.reset();
        slots.pending = FrameKind::None;
    }

    // Retire in-flight encoding before emptying the cache a new viewer sees.
    fn switch_route(&self, bridge: &Bridge, route: mirror::Route) -> bool {
        self.retire(matches!(
            route,
            mirror::Route::Attached(_)
                | mirror::Route::Protected
                | mirror::Route::Provider(_)
                | mirror::Route::Direct { .. }
                | mirror::Route::Layer
        ));
        let left_list = bridge.switch_route(route);
        bridge.clear_frames();
        left_list
    }

    fn publish_phone(&self, data: &[u8]) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if data.len() == RGBA_BYTES && slots.attached.is_none() {
            slots.phone_route = self.route.load(Ordering::Acquire);
            slots.ready_buf.copy_from_slice(data);
            slots.pending = FrameKind::Phone;
            drop(slots);
            self.notify.notify_one();
        }
    }

    fn rejected(&self, generation: u64) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .rejected
            == Some(generation)
    }

    fn forget_app(&self) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        slots.buffered_app = None;
        slots.app_ready = false;
    }

    fn reject(&self, generation: u64) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if slots.attached == Some(generation) && slots.rejected != Some(generation) {
            // A read can already be encoding when a second GPU image
            // reveals that this attachment is ambiguous.
            self.epoch.fetch_add(1, Ordering::Release);
        }
        slots.rejected = Some(generation);
        if slots.buffered_app == Some(generation) {
            slots.buffered_app = None;
            slots.app_ready = false;
            if matches!(slots.pending, FrameKind::App) {
                slots.pending = FrameKind::None;
            }
        }
    }

    fn publish_app(&self, data: &[u8], generation: u64, width: usize, height: usize) {
        self.publish_on_route(
            data,
            generation,
            width,
            height,
            self.route.load(Ordering::Acquire),
            false,
        );
    }

    fn publish_on_route(
        &self,
        data: &[u8],
        generation: u64,
        width: usize,
        height: usize,
        route: u32,
        known_target: bool,
    ) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if slots.rejected == Some(generation) || slots.attached.is_some_and(|id| id != generation) {
            return;
        }
        if route != self.route.load(Ordering::Acquire) {
            return;
        }
        slots.app_route = route;
        if data.len() == RGBA_BYTES && width == WIDTH as usize && height == HEIGHT as usize {
            slots.app_buf.copy_from_slice(data);
        } else {
            // The wire and phone clients use a portrait canvas. Pack a landscape
            // surface clockwise just as PengVIn does for its rotated apps.
            for (y, row) in slots
                .app_buf
                .as_chunks_mut::<{ WIDTH as usize * 4 }>()
                .0
                .iter_mut()
                .enumerate()
            {
                for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (sx, sy) = if width > height {
                        (
                            y * width / HEIGHT as usize,
                            height - 1 - x * height / WIDTH as usize,
                        )
                    } else {
                        (x * width / WIDTH as usize, y * height / HEIGHT as usize)
                    };
                    let i = (sy * width + sx) * 4;
                    pixel.copy_from_slice(&data[i..i + 4]);
                }
            }
        }
        slots.buffered_app = Some(generation);
        slots.app_ready = true;
        // A page change suspends input until we publish its own pixels.
        // A route-bound read of the same GPU image need not wait for
        // another title tick. Keep first attachments on the normal path.
        if known_target && slots.last_app.is_some_and(|(_, old)| old != route) {
            self.schedule_app(&mut slots, Instant::now());
        }
    }

    fn update_display(&self, attached: Option<u64>, fps: u32, now: Instant) -> bool {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if slots.attached != attached {
            slots.attached = attached;
            slots.last_app = None;
            if matches!(slots.pending, FrameKind::Phone | FrameKind::App) {
                slots.pending = FrameKind::None;
            }
            // Re-send the last complete image after a viewer reconnects. An
            // allocation generation prevents reusing a closed folder's frame.
            slots.app_ready = attached.is_some() && slots.buffered_app == attached;
        }
        slots.app_interval = Duration::from_millis(frame_interval_ms(fps).max(15).into());
        self.schedule_app(&mut slots, now);
        // Block native frames as soon as a custom surface attaches.
        attached.is_some()
    }

    fn schedule_app(&self, slots: &mut RgbaSlots, now: Instant) {
        if slots.attached.is_some()
            && slots.buffered_app == slots.attached
            && slots.app_ready
            && slots.app_route == self.route.load(Ordering::Acquire)
            && slots
                .last_app
                .is_none_or(|(last, _)| now.duration_since(last) >= slots.app_interval)
        {
            slots.pending = FrameKind::App;
            slots.app_ready = false;
            slots.last_app = Some((now, slots.app_route));
            self.notify.notify_one();
        }
    }

    fn publish_camera(&self, rgba: Vec<u8>, side: usize) {
        if side < 64 || rgba.len() < side * side * 4 {
            return;
        }
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        slots.phone_route = self.route.load(Ordering::Acquire);
        slots.pending = FrameKind::Camera { rgba, side };
        drop(slots);
        self.notify.notify_one();
    }

    fn take_into(&self, dst: &mut Vec<u8>, timeout: Duration) -> Option<(TakenFrame, FrameStamp)> {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(slots.pending, FrameKind::None) && !slots.stopped {
            let (guard, _) = self
                .notify
                .wait_timeout(slots, timeout)
                .unwrap_or_else(|e| e.into_inner());
            slots = guard;
        }
        // A menu may change after the read but before this frame is encoded.
        // Do not lend an earlier paint the controls of a new page.
        let stamp = FrameStamp {
            epoch: self.epoch.load(Ordering::Acquire),
            route: if matches!(slots.pending, FrameKind::App) {
                slots.app_route
            } else {
                slots.phone_route
            },
        };
        match std::mem::replace(&mut slots.pending, FrameKind::None) {
            FrameKind::None => None,
            FrameKind::Phone => {
                std::mem::swap(&mut slots.ready_buf, dst);
                Some(TakenFrame::Phone)
            }
            FrameKind::App => {
                if slots.buffered_app != slots.attached {
                    return None;
                }
                dst.copy_from_slice(&slots.app_buf);
                slots.app_ready = false;
                Some(TakenFrame::App)
            }
            FrameKind::Camera { rgba, side } => Some(TakenFrame::Camera { rgba, side }),
        }
        .map(|frame| (frame, stamp))
    }

    fn reset_phone(&self) {
        let mut slots = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(slots.pending, FrameKind::Phone | FrameKind::App) {
            slots.pending = FrameKind::None;
        }
        slots.attached = None;
        slots.last_app = None;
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
    paint: mirror::Paint,
}

unsafe extern "C" fn read_screen(user: usize, _: u64, data: *const u8, size: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || data.is_null() || size != RGBA_BYTES {
            return;
        }
        // The watcher is removed before Capture is dropped. The host lends the pixels for this call.
        let capture = unsafe { &*(user as *const Capture) };
        if capture.visible.load(Ordering::Relaxed) && !server::reverse::active() {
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
    owner: (u32, bool),
    phone: u64,
    target: Option<mirror::TargetWatch>,
    composed: bool,
    interval: u32,
}

impl Watches {
    fn stop(self, host: Host) {
        host.screens().unwatch(self.phone);
        drop(self.target);
    }
}

struct RouteState {
    private: bool,
    previous: mirror::Route,
    pending: Option<cues::Repaint>,
    listening: mirror::Listener,
}

struct Companion {
    android: Option<android_tile::Tile>,
    audio: phone_audio::PhoneAudio,
    host: Host,
    bridge: Arc<Bridge>,
    capture: Capture,
    watch: Mutex<Option<Watches>>,
    route: Mutex<RouteState>,
    camera_feed: Mutex<CameraFeed>,
    phone_view: phone_view::PhoneView,
    input: Mutex<InputQueue>,
    local_input: AtomicBool,
    direction: navigation::Direction,
    pause_flags: Option<u64>,
    phone_display: Option<PhoneDisplay>,
    phone_weapon: phone_weapon::PhoneWeapon,
    phone_active: u64,
    phone_state: u64,
    phone_mode: u64,
    loading_screen: u64,
    wake: Option<wake::Wake>,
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
    phone_history: Mutex<(Option<PhoneSample>, phone_state::Opening)>,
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

unsafe extern "C" fn on_phone_weapon(user: usize, _: ConfigId, value: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 {
            return;
        }
        let this = unsafe { &*(user as *const Companion) };
        this.bridge
            .phone_weapon_enabled
            .store(value, Ordering::Relaxed);
        if !value {
            this.bridge.weapon.reset();
        }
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

// The Screens ABI sets read_every_ms at registration. Change it only
// after a sustained run of exact repeats, never for a single quiet frame.
#[derive(Default)]
struct CaptureCadence {
    still_since_ms: AtomicU64,
}

impl CaptureCadence {
    fn reset(&self) {
        self.still_since_ms.store(0, Ordering::Relaxed);
    }

    fn observe(&self, result: FrameResult, now_ms: u64) {
        if result != FrameResult::Unchanged {
            self.reset();
        } else if self.still_since_ms.load(Ordering::Relaxed) == 0 {
            self.still_since_ms.store(now_ms, Ordering::Relaxed);
        }
    }

    fn interval(&self, fps: u32, native_idle: bool, now_ms: u64) -> u32 {
        let since = self.still_since_ms.load(Ordering::Relaxed);
        if since != 0 {
            if !native_idle {
                self.reset();
            } else if now_ms.saturating_sub(since) >= 1200 {
                // Still sample at 20 FPS for unsolicited changes (clock,
                // messages). Respect a lower user-selected rate.
                return frame_interval_ms(fps.min(20));
            }
        }
        frame_interval_ms(fps)
    }
}

fn take_app_action(
    bridge: &Bridge,
    route: mirror::Route,
    input: &InputQueue,
    active: bool,
) -> Option<u8> {
    // Keep a request behind a held key only while the app is active.
    // Taking it later still checks the original ticket, age and idle state.
    if route.ticket() == 0 || (active && input.held.is_some()) {
        return None;
    }
    bridge.take_app_action(route).filter(|_| active)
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
        if gpu.card_grab_has_ready()
            && let Some((seq, w, h, _crop, rgba)) = gpu.card_grab_take_cropped()
            && feed.pending.is_some_and(|(requested, _)| requested == seq)
        {
            let side = w.min(h) as usize;
            if side >= 64 && w == h && rgba.len() >= side * side * 4 {
                self.capture.latest.publish_camera(rgba, side);
                feed.last_frame = Instant::now();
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
    // A press can begin and end between game ticks. Keep only an activity
    // bit and directional timestamps, never a key identity.
    const HAS_KEY_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;

    fn on_key(&self, key: u8, down: bool, repeats: u16, modifiers: u8) -> bool {
        if navigation::arrow(key) {
            self.direction.key(down, mono_ms());
        }
        if down {
            self.local_input.store(true, Ordering::Release);
        }
        down && repeats == 0 && modifiers == 0 && self.bridge.gps.confirm_exit(self.host, key)
    }

    fn on_mouse(&self, buttons: u8, _: i32, _: i32, wheel: i32) -> bool {
        if buttons != 0 || wheel != 0 {
            self.local_input.store(true, Ordering::Release);
        }
        false
    }

    fn on_gamepad(&self, _: u32, connected: bool, p: &mut pengvin_mod::input::Pad) -> u32 {
        if connected && navigation::steering(p) {
            self.direction.note(mono_ms());
        }
        if connected
            && (p.buttons != 0
                || p.left_trigger > 0.2
                || p.right_trigger > 0.2
                || [p.left_x, p.left_y, p.right_x, p.right_y]
                    .into_iter()
                    .any(|v| v.abs() > 0.25))
        {
            self.local_input.store(true, Ordering::Release);
        }
        0
    }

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

        let bridge = Arc::new(Bridge::with_config_path(config, config_path.clone()));
        if let Some(id) = natives.resolve("PAD::SET_CONTROL_VALUE_NEXT_FRAME") {
            bridge.camera.bind(id);
        } else {
            host.log(
                LogLevel::Warn,
                "iFruit Companion: native camera aiming unavailable",
            );
        }
        let server = RunningServer::start(Arc::clone(&bridge))?;
        let latest = Arc::new(LatestRgba::with_route(bridge.capture_route()));
        let encoder = thread::Builder::new()
            .name("ifruit-jpeg".into())
            .spawn({
                let bridge = Arc::clone(&bridge);
                let latest = Arc::clone(&latest);
                move || encode_frames(host, &bridge, &latest)
            })
            .map_err(|error| error.to_string())?;

        provider::connect(&bridge);
        Ok(Self {
            host,
            capture: Capture {
                latest,
                visible: Arc::clone(&bridge.visible),
                paint: mirror::Paint::default(),
            },
            android: android_tile::Tile::install(host),
            audio: phone_audio::PhoneAudio::install(host),
            bridge,
            watch: Mutex::new(None),
            route: Mutex::new(RouteState {
                private: false,
                previous: mirror::Route::Native,
                pending: None,
                listening: mirror::Listener::default(),
            }),
            camera_feed: Mutex::new(CameraFeed::new()),
            phone_view: phone_view::PhoneView::default(),
            input: Mutex::new(InputQueue::new(Instant::now())),
            local_input: AtomicBool::new(false),
            direction: navigation::Direction::default(),
            pause_flags: (host.title_timestamp() == 0x6af783d4)
                .then(|| natives.resolve("MISC::_GET_PAUSE_STATE_FLAGS"))
                .flatten(),
            phone_display: PhoneDisplay::resolve(&natives),
            phone_weapon: phone_weapon::PhoneWeapon::resolve(&natives),
            phone_active,
            phone_state,
            phone_mode,
            loading_screen,
            wake: wake::Wake::resolve(host, &natives),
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
            phone_history: Mutex::default(),
            player_ped,
            server: Mutex::new(Some(server)),
            relay: Mutex::new(managed::pengvin(host, &config_path)),
            encoder: Mutex::new(Some(encoder)),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let observing = self
            .phone_display
            .as_ref()
            .is_some_and(|display| display.install(host));
        host.log(
            if observing {
                LogLevel::Info
            } else {
                LogLevel::Warn
            },
            if observing {
                "iFruit handset attachment observers enabled"
            } else {
                "iFruit separate texture observers unavailable"
            },
        );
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
        if let Some(id) = cfg.register_bool(
            "phone_weapon",
            "Gyro phone weapon mode",
            "Lets you tilt the held in-game phone with your real phone's gyro and automatically swing it as a melee weapon when swung fast.",
            false,
            Some(on_phone_weapon),
            user,
        ) {
            self.bridge
                .phone_weapon_enabled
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
        vise::register(host, &self.bridge);
        let weapon_hooked = self
            .phone_weapon
            .install(self.host, Arc::clone(&self.bridge.weapon));
        self.bridge
            .phone_weapon_hooked
            .store(weapon_hooked, Ordering::Relaxed);
        let touch_hooked =
            unsafe { phone_touch::install_phone(self.host, Arc::clone(&self.bridge)) };
        if !touch_hooked {
            self.host.log(
                LogLevel::Warn,
                "iFruit Companion: phone touch hooks unavailable; companion app falls back to gesture input",
            );
        }
        if self.pause_flags.is_some() {
            self.host.input_ext().set_pad_keys(true);
        }
        self.bridge.gps.start_atlas(self.host);
        if story_call_audio::install_pengvin(self.host) {
            story_call_audio::spawn_forwarder(Arc::clone(&self.bridge));
        }
        Ok(())
    }

    fn tick(&self, _: u32, _: f64, player_ready: bool) {
        if player_ready {
            self.bridge.gps.pressure_notice(self.host, self.pause_flags);
        }
        vise::phone_kit_tick(self.host);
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
        let mut history = self.phone_history.lock().unwrap();
        let (last, opening) = &mut *history;
        // Publish the selected tone in the same tick as the title ring
        // notice, even if we just sampled the inbox. Retire it promptly too.
        let ring_transition =
            matches!(state_sample, Some((_, 15, ..))) != matches!(*last, Some((_, 15, ..)));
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
        let PhoneStatus {
            visible,
            interactive: interactive_open,
            ready,
        } = if let Some((ped, active, state, ..)) = sample {
            self.phone_status(&ped, active, state, opening)
        } else {
            *opening = phone_state::Opening::default();
            PhoneStatus::default()
        };
        drop(history);
        // The GPS tick must validate writes against this frame's handset access.
        self.bridge.ready.store(ready, Ordering::Relaxed);
        phone_touch::observer::sample(
            &self.bridge,
            sample.is_some(),
            self.host.input().window_focused() && !self.host.input_ext().focus_held(),
            ring_transition,
            &|hash, args| {
                // SAFETY: script tick, guarded handset reads and confirmed map-pin commands. At most two result cells.
                unsafe { self.host.natives().call::<2>(hash, args) }
            },
        );
        let cell_cam = state_sample.is_some_and(|(_, _, _, cell_cam, _)| cell_cam);
        let fp_cam = state_sample.is_some_and(|(_, _, _, _, fp_cam)| fp_cam);
        let phone = if visible {
            self.host.phone().state()
        } else {
            Default::default()
        };
        // Query the real owner without requiring a forward stream. The
        // opening and closing callbacks may lag a host ownership change.
        let private = self
            .android
            .as_ref()
            .is_some_and(|tile| tile.private(phone.open));
        // The phone camera's viewfinder (Camera app, selfie prompts) is not drawn on the phone
        // screen; the title switches the whole view to the square viewfinder and reports phone
        // state 13 (rear camera) or 14 (selfie) — cell_cam is not raised in this build. Stream
        // the game frame instead.
        let camera_mode = !private
            && interactive_open
            && state_sample
                .is_some_and(|(_, state, _, cell_cam, _)| cell_cam || state == 13 || state == 14);
        let camera_changed = self
            .bridge
            .set_camera_mode(camera_mode, &self.capture.latest);
        if camera_changed {
            self.bridge.clear_frames();
        }
        self.bridge
            .cell_cam_active
            .store(interactive_open && cell_cam, Ordering::Relaxed);
        self.bridge
            .first_person_active
            .store(fp_cam, Ordering::Relaxed);

        let now_ms = mono_ms();
        let was_visible = self.bridge.set_visible(visible);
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
                self.capture.latest.invalidate();
                self.bridge.clear_frames();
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
        let mut watch = self.watch.lock().unwrap();
        let viewer = self.bridge.has_viewer();
        let watching = visible && viewer && !camera_mode && !private;
        let phone = if watching || private {
            phone
        } else {
            Default::default()
        };
        let owner = mirror::watched_app(phone);
        // Keep camera and app observers at the selected rate. An app may
        // need its watcher even while the displayed pixels are unchanged.
        let native_idle = watching
            && interactive_open
            && owner.0 == 0
            && !self.bridge.app_screen.load(Ordering::Acquire)
            && !self.bridge.stow_active.load(Ordering::Relaxed)
            && self.capture.paint.screen() == 0
            && !self.local_input.load(Ordering::Acquire)
            && !phone_touch::capture_input();
        let target_every_ms = self
            .capture
            .latest
            .cadence
            .interval(target_fps, native_idle, now_ms);
        let disconnect = watch.is_some() && !viewer;
        if watching {
            let needs_restart = match *watch {
                // A new app or orientation may reuse the same GPU screen.
                // Retire queued callbacks before accepting its first paint.
                Some(ref handles) => handles.interval != target_every_ms || handles.owner != owner,
                None => true,
            };
            if needs_restart {
                let same_owner = watch.as_ref().is_some_and(|w| w.owner == owner);
                if let Some(handles) = watch.take() {
                    handles.stop(self.host);
                }
                // An interval change alone must not uncover the native grid
                // underneath a composed page while its next read is pending.
                if !same_owner {
                    self.capture.paint.clear();
                }
                *watch = mirror::phone(self.host, &self.capture, target_every_ms).map(
                    |(phone, composed)| {
                        self.host.log(
                            LogLevel::Info,
                            if composed {
                                "iFruit observing composed phone frames"
                            } else {
                                "iFruit stock renderer, pre-paint frames only"
                            },
                        );
                        Watches {
                            owner,
                            phone,
                            target: None,
                            composed,
                            interval: target_every_ms,
                        }
                    },
                );
            }
        } else if let Some(handles) = watch.take() {
            handles.stop(self.host);
            self.capture.paint.clear();
            self.capture.latest.invalidate();
            self.capture.latest.reset_phone();
            self.bridge.clear_frames();
        }
        let mut display = if watching {
            sample.and_then(|(ped, ..)| {
                self.phone_display
                    .as_ref()?
                    .sample(&self.host.natives(), &ped)
            })
        } else {
            None
        };
        if let Some(d) = display.as_mut()
            && self.capture.latest.rejected(d.generation)
        {
            d.readable = false;
        }
        let painted = self.capture.paint.screen();
        let composed = watch.as_ref().is_some_and(|w| w.composed);
        let observed = if private {
            mirror::Route::Protected
        } else {
            mirror::Route::select(display, phone, painted, composed)
        };
        let base = self.capture.paint.direct(observed);
        let (route, pixels, predecessor, repainting, layer) = {
            let mut surface = self
                .bridge
                .surface
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            surface.sample_layer(
                (watching && composed && display.is_none()).then_some(&self.capture.paint),
            );
            let (route, pixels) = surface.route(
                base,
                watching,
                self.bridge.vise_overlay.load(Ordering::Acquire),
                Instant::now(),
            );
            (
                route,
                pixels,
                surface.predecessor(),
                surface.repainting(),
                surface.layer_revision(),
            )
        };
        let app = route != mirror::Route::Native;
        let mut state = self.route.lock().unwrap();
        let RouteState {
            private: was_private,
            previous,
            pending,
            listening,
        } = &mut *state;
        // Even a transition from another protected surface must retire
        // frames, pending navigation and input belonging to the old app.
        let changed = *previous != route || *was_private != private;
        // Keep only the cue while the same owner is repainting. Input and
        // video still switch to Protected immediately on the first frame.
        let gap = watching
            && !disconnect
            && route == mirror::Route::Protected
            && (repainting || (base == mirror::Route::Protected && layer == 0));
        let waiting = !changed
            && gap
            && pending
                .as_ref()
                .is_some_and(|p| p.waiting_for_paint(observed, Instant::now()));
        let repaint = if waiting { None } else { pending.take() };
        let mut feedback = None;
        if changed && !disconnect && watching {
            let now = Instant::now();
            feedback = if let Some(receipt) = repaint {
                // A private provider returning from a gap needs an actual
                // matching layer. The ordinary layerless path is insufficient.
                receipt.finish(
                    route,
                    predecessor.filter(|_| layer != 0 && layer != u64::MAX),
                    now,
                )
            } else if matches!(*previous, mirror::Route::Editor { .. }) {
                self.bridge.editor_cue(route, now).map(|cue| (cue, None))
            } else {
                self.bridge
                    .provider_feedback(*previous, route, predecessor, now)
            };
            if gap {
                *pending = self.bridge.wait_for_paint(*previous, observed, now);
            }
        }

        if (changed || waiting)
            && std::env::var_os("IFRUIT_TRACE_PHONE_CUES").is_some_and(|v| v == "1")
        {
            let pending = pending.is_some();
            let cue = feedback.map(|f| f.0);
            self.host.log(
                LogLevel::Info,
                &format!(
                    "iFruit feedback layer={layer} waiting={waiting} pending={pending} cue={cue:?}"
                ),
            );
        }
        let mut left_list = false;
        if changed || disconnect {
            self.host
                .log(LogLevel::Info, &format!("iFruit phone source {route:?}"));
            left_list = self.capture.latest.switch_route(&self.bridge, route) && !disconnect;
        }
        // Observed title and VISE call states are not launcher pages. They
        // can suppress stale input, never authorize an answer or a decline.
        let native_call = !app
            && state_sample
                .is_some_and(|(_, state, ..)| phone_touch::observer::game_call_state(state));
        // An attached phone mod can keep drawing over a real PhoneComms
        // call. A title state alone cannot interrupt an attached display.
        let call_only = !camera_mode
            && (native_call
                || ((!app || route.readable_attachment())
                    && self.bridge.calls.protected(Instant::now())));
        self.bridge.protect_call(call_only);
        if watching {
            // Reconfigure the mailbox before registering a new callback.
            // Never hold its lock while waiting for an old callback to stop.
            // Generation zero is reserved for a protected, unobservable
            // display. Never relay the live native grid behind it.
            let active = match route {
                mirror::Route::Protected => Some(0),
                mirror::Route::Provider(id) => Some(id),
                mirror::Route::Direct { stamp, .. } => {
                    if changed {
                        self.capture.latest.forget_app();
                    }
                    Some(mirror::DIRECT | stamp)
                }
                mirror::Route::Layer => {
                    if changed {
                        self.capture.latest.forget_app();
                    }
                    Some(1 << 62)
                }
                mirror::Route::Attached(d) if !d.readable => {
                    if changed {
                        self.capture.latest.forget_app();
                    }
                    Some(0)
                }
                _ => display.map(|d| d.generation),
            };
            self.capture
                .latest
                .update_display(active, target_fps, Instant::now());
            if let (Some(id), Some(rgba)) = (active, pixels) {
                self.capture
                    .latest
                    .publish_app(&rgba, id, WIDTH as usize, HEIGHT as usize);
                self.capture
                    .latest
                    .update_display(Some(id), target_fps, Instant::now());
            }
        }
        if let Some(handles) = watch.as_mut() {
            mirror::TargetWatch::sync(
                &mut handles.target,
                self.host,
                &self.capture.latest,
                display,
            );
            if !app {
                gallery::paint_if_needed(
                    &self.bridge.gallery,
                    self.capture.latest.route.load(Ordering::Acquire),
                    &self.host,
                    handles.phone,
                );
            }
        }
        drop(watch);
        self.pump_camera(camera_mode, target_every_ms);
        let window = self.host.input().window_focused();
        if private && let Some(tile) = &self.android {
            // No observer, camera readback or cached MJPEG may see this
            // paint. Closing on loss of focus also clears the host picture.
            tile.paint(phone.open, visible && window);
        }

        let focused = self
            .bridge
            .update_phone_focus(ready, window && !self.host.input_ext().focus_held());
        vise::alert_tick(
            self.host,
            &self.bridge,
            focused && sample.is_some() && !private && !cell_cam && !visible,
        );
        let phone_active = visible && interactive_open && !camera_mode && !private;
        let touch_active = phone_active && !call_only;
        // Palmshift reads the physical keys directly via VISE. Keep the
        // editor alphabet out of title shortcuts (M opens the map, P pauses).
        // A page must renew on every draw, even when no viewer is connected.
        if self.bridge.palmshift_search.swap(false, Ordering::AcqRel)
            && phone_active
            && focused
            && !self.bridge.vise_overlay.load(Ordering::Acquire)
        {
            let input = self.host.input_ext();
            for vk in (b'A'..=b'Z').chain(b'0'..=b'9').chain([0x20, 0xbd]) {
                input.block_key(vk);
            }
        }
        let previous_touch = self.bridge.set_interactive(touch_active);
        if !app
            && (previous_touch != touch_active || visible != was_visible)
            && std::env::var_os("IFRUIT_TRACE_PHONE_CUES").is_some_and(|v| v == "1")
        {
            self.host.log(LogLevel::Info, &format!(
                "iFruit native controls active={touch_active} visible={visible} focused={focused} viewer={viewer} home={} flags={:#x}",
                grid::home(phone), phone.flags
            ));
        }
        phone_touch::set_active(touch_active && !app && watching && focused);
        if !focused {
            *pending = None;
        }
        let repainting_app = gap
            && layer == 0
            && base == mirror::Route::Protected
            && !self.bridge.vise_overlay.load(Ordering::Acquire);
        let editor = matches!(route, mirror::Route::Editor { .. });
        let navigation = self.capture.paint.navigation_cue(
            listening,
            route,
            repainting_app.then_some(observed),
            watching
                && ready
                && window
                && !call_only
                && !self.bridge.stow_active.load(Ordering::Acquire),
            !focused,
        );
        if let Some((cue, socket)) = feedback {
            self.bridge.phone_sound_to(cue, socket);
        } else if let Some(cue) = navigation {
            if editor && cue == cues::Cue::Select {
                self.bridge.editor_open_sound(window);
            } else {
                self.bridge.phone_sound(cue);
            }
        }
        let mut call_cue = None;
        self.audio.drain(|cue| {
            if matches!(cue, cues::Cue::Ring | cues::Cue::End) {
                call_cue = Some(cue);
            }
            self.bridge.phone_sound(cue);
        });
        self.bridge.notices.title_ring(
            state_sample
                .filter(|_| focused && !camera_mode)
                .map(|s| s.1),
            call_cue,
            Instant::now(),
        );
        // The title's ringtone can arrive a tick before any state change.
        // Check it before consuming a queued standby reply.
        self.bridge.deliver_standby(self.host);
        // Set the preference before the input queue can wake the phone.
        self.phone_view.update(self.host, &self.bridge);
        if camera_mode && focused {
            self.bridge.camera.tick(self.host, &self.bridge);
        } else {
            self.bridge.camera.clear_pending();
        }
        let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
        if changed || disconnect {
            if previous.managed() == 0
                && let Some((key, _, _)) = input.held
                && !self.host.input_ext().inject_key(key, false)
            {
                // Retry a failed key-up before changing destinations.
                return;
            }
            *input = InputQueue::new(Instant::now());
        } else if camera_changed && let Some((_, release, _)) = &mut input.held {
            // Let tick retry a failed release without losing a stow request.
            *release = Instant::now();
        }
        *previous = route;
        *was_private = private;
        let managed = route.managed();
        if matches!(route, mirror::Route::Editor { .. }) {
            self.bridge.dispatch_editor(route, |action, text| {
                ready
                    && watching
                    && !changed
                    && !disconnect
                    && self.host.input().window_focused()
                    && self.host.input_ext().focus_held()
                    && self.capture.paint.edit(route, action, text)
            });
        }
        if let Some(action) = take_app_action(&self.bridge, route, &input, focused && watching) {
            self.capture.paint.app_action(route, action);
        }
        let native = touch_active && !app && watching && focused && !changed;
        let (moved, on_grid) = {
            let mut grid = self.bridge.grid.lock().unwrap_or_else(|e| e.into_inner());
            let state = if native { phone } else { Default::default() };
            grid.row = self.capture.paint.home_row();
            grid.update(state, || self.host.phone().tiles());
            let now = Instant::now();
            let local = self.local_input.swap(false, Ordering::AcqRel);
            if left_list && !local && self.bridge.accepts_native_touch() {
                grid.after_list(phone, now);
            } else {
                grid.check_return(state, now, || {
                    !self.bridge.accepts_native_touch() || input.held.is_some() || local
                });
            }
            (grid.focus_changed(state), grid.tracks_focus())
        };
        let direction = self.direction.take();
        let observe =
            native && !on_grid && input.held.is_none() && self.bridge.accepts_native_touch();
        let selected = if observe {
            phone_touch::visible_selection()
        } else {
            None
        };
        let local_move = input
            .navigation
            .update(observe, direction, mono_ms(), selected, || {
                use pengvin_mod::input::{VK_DOWN, VK_LEFT};
                let keys = self.host.input();
                (VK_LEFT..=VK_DOWN).any(|key| keys.is_key_down(key))
            });
        if local_move {
            self.bridge.selection_sound();
        } else if moved {
            self.bridge.phone_sound(cues::Cue::Move);
        }
        let backs = self.bridge.back_presses.load(Ordering::Relaxed);
        let now = Instant::now();
        let mobile = if focused && !private && !camera_mode {
            phone_touch::observer::last_mobile_state()
        } else {
            -1
        };
        if let Some((key, down)) = self.bridge.story_call.poll_key_edge(
            (focused && !private && !camera_mode)
                .then(|| self.bridge.events.call_snapshot(now))
                .flatten(),
            mobile,
            now,
        ) {
            let accepted = self.host.input_ext().inject_key(key, down);
            if story_call_audio::trace_enabled() {
                self.host.log(LogLevel::Info,&format!("iFruit call-audio input mobile={mobile} key={key} down={down} accepted={accepted}"));
            }
            if !accepted {
                self.bridge.story_call.key_failed(key, down);
            }
        }
        input.tick(
            Instant::now(),
            |key, down| {
                if managed != 0 {
                    if down
                        && let mirror::Route::Managed { screen, .. } = route
                        && self.capture.paint.press_needs_click(
                            screen,
                            managed,
                            route.ticket(),
                            key,
                        )
                    {
                        self.bridge.phone_key_sound(key);
                    }
                    // Consume renderer rejections silently. Never retry them
                    // against another app or pass them on to gameplay.
                    true
                } else {
                    if down {
                        self.capture.latest.cadence.reset();
                    }
                    self.host.input_ext().inject_key(key, down)
                }
            },
            &self.bridge,
            visible,
            interactive_open || managed != 0,
            focused && (!visible || viewer) && (!app || (watching && managed != 0)),
        );
        drop(input);
        drop(state);
        if !app
            && !camera_mode
            && visible
            && focused
            && watching
            && self.bridge.back_presses.load(Ordering::Relaxed) != backs
        {
            vise::native_back(self.host);
        }
        let can_control = watching && focused;
        let target = match route {
            mirror::Route::Provider(id) => Some(id),
            mirror::Route::Direct { stamp, .. } => Some(mirror::DIRECT | stamp),
            _ => None,
        };
        if let Some(id) = target {
            let enabled = can_control
                && self.bridge.menu_ready()
                && self
                    .bridge
                    .picture_current(self.capture.latest.route.load(Ordering::Acquire))
                    == Some(true);
            let now = Instant::now();
            let mut handset = self
                .bridge
                .handset
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            handset.refresh_provider(enabled.then_some((id, route.landscape())), now);
            if let mirror::Route::Direct {
                app, screen, stamp, ..
            } = route
            {
                let action = handset.poll_registered(id, app, !enabled, now);
                drop(handset);
                if action != 0 && !self.capture.paint.send(screen, app, stamp, action) {
                    self.bridge
                        .handset
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .reject_feedback(id);
                }
            }
        } else {
            self.bridge.pump_handset(
                self.host,
                display
                    .filter(|d| d.readable && can_control && route == mirror::Route::Attached(*d)),
            );
        }
        let ped_for_weapon = sample.map(|(ped, ..)| ped);
        self.phone_weapon.tick(
            self.host,
            &self.bridge,
            ped_for_weapon,
            visible && !private,
            camera_mode,
            cell_cam,
        );
        self.bridge.notify_status();
    }

    fn shutdown(&self) {
        if let Some(tile) = &self.android {
            tile.remove();
        }
        self.audio.shutdown();
        story_call_audio::remove_pengvin(self.host);
        self.bridge.story_call.fail_open();
        provider::disconnect(&self.bridge);
        vise::shutdown(self.host);
        self.phone_weapon.remove(self.host);
        if let Some(display) = &self.phone_display {
            display.remove(self.host);
        }
        drop(self.relay.lock().unwrap().take());
        if let Some(handles) = self.watch.lock().unwrap().take() {
            handles.stop(self.host);
        }
        self.bridge.update_phone_focus(false, false);
        self.bridge.camera_active.store(false, Ordering::Relaxed);
        self.bridge.camera.clear_pending();
        if self.pause_flags.is_some() {
            self.host.input_ext().set_pad_keys(false);
        }
        self.bridge.gps.stop_atlas();
        phone_touch::disarm();
        self.bridge.stopping.store(true, Ordering::Relaxed);
        self.phone_view.update(self.host, &self.bridge);
        self.capture.latest.stop();
        if let Some(server) = self.server.lock().unwrap().take() {
            drop(server);
        }
        if let Some(encoder) = self.encoder.lock().unwrap().take() {
            let _ = encoder.join();
        }
        if let Ok(input) = self.input.lock()
            && !self.bridge.app_screen.load(Ordering::Acquire)
            && let Some((key, _, _)) = input.held
        {
            self.host.input_ext().inject_key(key, false);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FrameResult {
    Sent,
    Unchanged,
    Skipped,
}

struct FrameEncoder {
    turbo: Option<jpeg::Turbo>,
    previous: Vec<u8>,
    previous_quality: u8,
    previous_route: u32,
    rgb: Vec<u8>,
    jpeg: Vec<u8>,
    h264: Option<forward_video_enc::ForwardH264Encoder>,
    codec_policy: forward_video::CodecPolicy,
    last_ifv1_codec: Option<forward_video::ForwardCodec>,
    last_ifv1_route: u32,
    motion_window_start: Instant,
    motion_frames: u32,
    motion_fps: u32,
    ifv1_start: Instant,
}

impl FrameEncoder {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            turbo: jpeg::Turbo::new(),
            previous: vec![0; RGBA_BYTES],
            previous_quality: 0,
            previous_route: 0,
            rgb: Vec::with_capacity((WIDTH * HEIGHT * 3) as usize),
            jpeg: Vec::with_capacity(48 * 1024),
            h264: None,
            codec_policy: forward_video::CodecPolicy::default(),
            last_ifv1_codec: None,
            last_ifv1_route: 0,
            motion_window_start: now,
            motion_frames: 0,
            motion_fps: 0,
            ifv1_start: now,
        }
    }

    fn compress(&mut self, rgba: &[u8], quality: u8, camera: bool) -> Option<&[u8]> {
        if let Some(turbo) = &mut self.turbo
            && let Some(bytes) = turbo.encode(rgba, quality, camera)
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

    #[cfg(test)]
    fn encode(&mut self, bridge: &Bridge, rgba: &mut Vec<u8>) -> bool {
        self.encode_if(
            bridge,
            rgba,
            bridge.capture_route().load(Ordering::Acquire),
            || true,
        ) == FrameResult::Sent
    }

    fn encode_if(
        &mut self,
        bridge: &Bridge,
        rgba: &mut Vec<u8>,
        route: u32,
        current: impl FnOnce() -> bool,
    ) -> FrameResult {
        let quality = bridge.jpeg_quality.load(Ordering::Relaxed).clamp(35, 90);
        let jpeg_viewer = bridge.latest.receiver_count() > 0;
        let avc_viewer = bridge.has_avc_viewer();
        let camera = route != 0 && bridge.camera_active.load(Ordering::Acquire);
        let pixels_same = self.previous_route == route
            && self.previous_quality == quality
            && self.previous == *rgba;
        let idr_due = avc_viewer
            && (bridge.idr_requested.load(Ordering::Acquire)
                || bridge.latest_ifv1.borrow().is_none());
        // A sampled hash misses narrow changes like cursors and text strokes.
        // Swap buffers after encoding so exact comparison needs no new copies.
        if pixels_same
            && !idr_due
            && (!jpeg_viewer || bridge.latest.borrow().is_some())
            && (!avc_viewer || bridge.latest_ifv1.borrow().is_some())
        {
            return FrameResult::Unchanged;
        }
        if !current() {
            return FrameResult::Skipped;
        }

        let mut sent = false;
        let mut jpeg_ok = false;
        if jpeg_viewer
            && (!pixels_same || bridge.latest.borrow().is_none())
            && let Some(bytes) = self.compress(rgba, quality, camera)
        {
            jpeg_ok = true;
            sent |= bridge.publish_if(bytes, route, || true);
        }

        if avc_viewer {
            if !pixels_same {
                self.motion_frames = self.motion_frames.saturating_add(1);
            }
            let elapsed = self.motion_window_start.elapsed();
            if elapsed >= Duration::from_millis(500) {
                let secs = elapsed.as_secs_f32().max(0.001);
                self.motion_fps = (self.motion_frames as f32 / secs).round() as u32;
                self.motion_frames = 0;
                self.motion_window_start = Instant::now();
            }
            let mut codec = self
                .codec_policy
                .select_codec(camera, self.motion_fps, true, 0);
            if codec == forward_video::ForwardCodec::H264 && self.h264.is_none() {
                self.h264 =
                    forward_video_enc::ForwardH264Encoder::new(WIDTH as usize, HEIGHT as usize);
                if self.h264.is_none() {
                    codec = forward_video::ForwardCodec::Jpeg;
                }
            }
            let pts_us = self.ifv1_start.elapsed().as_micros() as u64;
            let cam_flag = if camera {
                forward_video::FLAG_CAMERA_MODE
            } else {
                0
            };
            let force_idr = bridge.idr_requested.swap(false, Ordering::AcqRel)
                || self.last_ifv1_codec != Some(forward_video::ForwardCodec::H264)
                || self.last_ifv1_route != route;
            if codec == forward_video::ForwardCodec::H264
                && let Some(enc) = self.h264.as_mut()
                && let Some((annex_b, is_kf)) = enc.encode_rgba(rgba, force_idr)
            {
                let mut flags = forward_video::FLAG_ANNEX_B | cam_flag;
                if is_kf {
                    flags |= forward_video::FLAG_KEYFRAME;
                }
                let hdr = forward_video::Ifv1Header {
                    flags,
                    codec: forward_video::ForwardCodec::H264,
                    route_id: route,
                    pts_us,
                    payload_len: annex_b.len() as u32,
                };
                if bridge.publish_ifv1_if(hdr, annex_b, || true) {
                    self.last_ifv1_codec = Some(forward_video::ForwardCodec::H264);
                    self.last_ifv1_route = route;
                    sent = true;
                }
            } else {
                let maybe_jpeg = if jpeg_ok && self.turbo.is_none() {
                    Some(self.jpeg.as_slice())
                } else {
                    self.compress(rgba, quality, camera)
                };
                if let Some(bytes) = maybe_jpeg {
                    let hdr = forward_video::Ifv1Header {
                        flags: forward_video::FLAG_KEYFRAME | cam_flag,
                        codec: forward_video::ForwardCodec::Jpeg,
                        route_id: route,
                        pts_us,
                        payload_len: bytes.len() as u32,
                    };
                    if bridge.publish_ifv1_if(hdr, bytes, || true) {
                        self.last_ifv1_codec = Some(forward_video::ForwardCodec::Jpeg);
                        self.last_ifv1_route = route;
                        sent = true;
                    }
                }
            }
        }

        if !sent {
            return FrameResult::Skipped;
        }
        if !pixels_same {
            std::mem::swap(&mut self.previous, rgba);
            self.previous_quality = quality;
            self.previous_route = route;
        }
        FrameResult::Sent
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
        bridge.encode_preview(Instant::now());
        if bridge.stopping.load(Ordering::Relaxed) {
            break;
        }
        if !bridge.visible.load(Ordering::Relaxed)
            || !bridge.has_viewer()
            || server::reverse::active()
        {
            continue;
        }
        gallery::prepare_if_needed(&bridge.gallery);
        let route = taken.as_ref().map_or(0, |(_, stamp)| stamp.route);
        let current = || {
            taken
                .as_ref()
                .is_some_and(|(_, stamp)| latest.current(*stamp))
        };
        let encoded = match taken.as_ref().map(|(frame, _)| frame) {
            Some(TakenFrame::Phone) => {
                if !bridge.app_screen.load(Ordering::Acquire)
                    && gallery::overlay(&bridge.gallery, route, &rgba, &mut gallery_buf)
                {
                    encoder.encode_if(bridge, &mut gallery_buf, route, current)
                } else {
                    encoder.encode_if(bridge, &mut rgba, route, current)
                }
            }
            Some(TakenFrame::App) => encoder.encode_if(bridge, &mut rgba, route, current),
            Some(TakenFrame::Camera {
                rgba: cam_rgba,
                side,
            }) => {
                camera::compose_frame(cam_rgba, *side, &mut rgba);
                encoder.encode_if(bridge, &mut rgba, route, current)
            }
            None => FrameResult::Skipped,
        };
        if matches!(taken, Some((TakenFrame::Phone, _))) && current() {
            latest.cadence.observe(encoded, mono_ms());
        }
        if encoded == FrameResult::Sent {
            last_push = Instant::now();
        } else if last_push.elapsed() >= KEEPALIVE_INTERVAL {
            bridge.replay_frames();
            last_push = Instant::now();
        }
    }
}

declare_mod!(Companion);

#[cfg(test)]
mod tests {
    use super::*;
    const APP_BYTES: usize = 690 * 1206 * 4;

    #[test]
    fn frame_encoder_skips_h264_without_avc_viewer() {
        let bridge = Bridge::new(server::Config::test_config());
        let _jpeg_viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.camera_active.store(true, Ordering::Release);
        let mut enc = FrameEncoder::new();
        let mut rgba = vec![128u8; RGBA_BYTES];
        assert!(enc.encode(&bridge, &mut rgba));
        assert!(enc.h264.is_none());
        assert!(bridge.latest.borrow().is_some());
        assert!(bridge.latest_ifv1.borrow().is_none());
    }

    #[test]
    fn app_action_waits_for_key_release_and_expires_on_handoff() {
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        let page = mirror::Route::Managed {
            app: 123,
            screen: 99,
            landscape: false,
            ticket: 8 | 1,
        };
        bridge.switch_route(page);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        let id = Some(bridge.status_snapshot().route_id);
        let hold = Duration::from_millis(55);
        let send = |key| bridge.try_button(key, hold, false, id);
        let now = Instant::now();
        let mut input = InputQueue::new(now);
        bridge.commands.lock().unwrap().ready = true;
        assert!(send("DOWN").is_ok());
        let mut keys = Vec::new();
        let mut inject = |key, down| {
            keys.push((key, down));
            true
        };
        input.tick(now, &mut inject, &bridge, true, true, true);
        assert!(send("APP_FIRST").is_ok());
        assert_eq!(take_app_action(&bridge, page, &input, true), None);
        assert!(send("APP_SECOND").is_err());
        input.tick(now + hold, inject, &bridge, true, true, true);
        assert_eq!(keys, [(0x28, true), (0x28, false)]);
        assert_eq!(take_app_action(&bridge, page, &input, true), Some(1));
        assert_eq!(take_app_action(&bridge, page, &input, true), None);

        input.held = Some((0x28, now, false));
        assert!(send("APP_SECOND").is_ok());
        assert_eq!(take_app_action(&bridge, page, &input, false), None);
        input.held = None;
        assert_eq!(take_app_action(&bridge, page, &input, true), None);

        input.held = Some((0x28, now, false));
        assert!(send("APP_SECOND").is_ok());
        assert_eq!(take_app_action(&bridge, page, &input, true), None);
        bridge.switch_route(page);
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        input.held = None;
        assert_eq!(take_app_action(&bridge, page, &input, true), None);
    }

    #[test]
    fn native_cadence_requires_repeats_and_resumes_on_input_or_handoff() {
        let mailbox = LatestRgba::new();
        let cadence = &mailbox.cadence;
        assert_eq!(cadence.interval(60, true, 5000), 8);
        cadence.observe(FrameResult::Unchanged, 5100);
        cadence.observe(FrameResult::Unchanged, 6000);
        assert_eq!(cadence.interval(60, true, 6299), 8);
        assert_eq!(cadence.interval(60, true, 6300), 48);
        assert_eq!(cadence.interval(10, true, 6301), 98);
        assert_eq!(cadence.interval(60, false, 6302), 8);
        assert_eq!(cadence.interval(60, true, 9000), 8);
        cadence.observe(FrameResult::Unchanged, 9100);
        mailbox.invalidate();
        assert_eq!(cadence.interval(60, true, 12000), 8);
        cadence.observe(FrameResult::Unchanged, 12100);
        cadence.observe(FrameResult::Skipped, 13300);
        assert_eq!(cadence.interval(60, true, 13400), 8);
    }

    #[test]
    fn native_cadence_detects_single_pixel_changes_and_empty_cache() {
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        let mut encoder = FrameEncoder::new();
        let mut pixels = vec![0; RGBA_BYTES];
        let cadence = CaptureCadence::default();
        let mut observe = |pixels: &mut Vec<u8>, now| {
            let result = encoder.encode_if(&bridge, pixels, 1, || true);
            cadence.observe(result, now);
            result
        };
        assert_eq!(observe(&mut pixels, 10), FrameResult::Sent);
        assert_eq!(observe(&mut pixels, 20), FrameResult::Unchanged);
        assert_eq!(cadence.interval(60, true, 1230), 48);
        pixels[RGBA_BYTES - 4] = 1;
        assert_eq!(observe(&mut pixels, 1240), FrameResult::Sent);
        assert_eq!(cadence.interval(60, true, 1240), 8);
        pixels[RGBA_BYTES - 4] = 1;
        assert_eq!(observe(&mut pixels, 1250), FrameResult::Unchanged);
        bridge.latest.send_replace(None);
        assert_eq!(observe(&mut pixels, 2600), FrameResult::Sent);
        assert_eq!(cadence.interval(60, true, 2600), 8);
    }

    #[test]
    fn android_tile_retires_forward_frames_and_input_until_native_resume() {
        let bridge = Bridge::new(server::Config::test_config());
        let viewer = bridge.latest.subscribe();
        let mailbox = LatestRgba::with_route(bridge.capture_route());
        bridge.visible.store(true, Ordering::Release);
        bridge.ready.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        bridge.set_interactive(true);
        let mut frame = vec![77; RGBA_BYTES];
        mailbox.publish_phone(&frame);
        let (_, old) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert!(bridge.publish(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(viewer.borrow().is_some());

        mailbox.switch_route(&bridge, mirror::Route::Protected);
        assert!(!mailbox.current(old));
        assert!(viewer.borrow().is_none());
        let joined = bridge.latest.subscribe();
        assert!(joined.borrow().is_none());
        assert!(bridge.status_snapshot().view_only);
        assert!(!bridge.accepts_native_touch());
        assert!(
            bridge
                .try_button("A", Duration::from_millis(55), false, Some(old.route))
                .is_err()
        );
        // A composed callback racing the privacy boundary must not deliver
        // Android pixels, even with more than one viewer subscribed.
        mailbox.publish_phone(&frame);
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        mailbox.switch_route(&bridge, mirror::Route::Native);
        mailbox.update_display(None, 60, Instant::now());
        mailbox.publish_phone(&frame);
        let (_, new) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert_ne!(old.route, new.route);
        assert!(mailbox.current(new));
    }

    #[test]
    fn a_native_frame_during_handoff_cannot_cover_a_private_app() {
        let mailbox = LatestRgba::new();
        let mut frame = vec![1; RGBA_BYTES];
        mailbox.retire(true);
        mailbox.publish_phone(&frame);
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        let now = Instant::now();
        mailbox.update_display(Some(5), 60, now);
        mailbox.publish_app(&vec![2; RGBA_BYTES], 5, 512, 1024);
        mailbox.update_display(Some(5), 60, now);
        assert!(matches!(
            mailbox.take_into(&mut frame, Duration::ZERO),
            Some((TakenFrame::App, _))
        ));
        assert!(frame.iter().all(|v| *v == 2));
    }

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

    #[test]
    fn vise_page_survives_idle_reconnect_and_brief_stow() {
        let mailbox = LatestRgba::new();
        let mut app = vec![42; APP_BYTES];
        app[APP_BYTES / 2..].fill(200);
        let now = Instant::now();
        let mut out = vec![0; RGBA_BYTES];
        mailbox.publish_app(&app, 1, 690, 1206);
        assert!(!mailbox.update_display(None, 60, now));
        for _ in 0..3 {
            assert!(mailbox.update_display(Some(1), 60, now));
            mailbox.publish_phone(&vec![99; RGBA_BYTES]);
            assert!(matches!(
                mailbox.take_into(&mut out, Duration::ZERO),
                Some((TakenFrame::App, _))
            ));
            assert_eq!(out[0], 42);
            assert_eq!(out[RGBA_BYTES - 1], 200);
            mailbox.reset_phone();
        }
        // A new page must suppress native input before it paints, without
        // replaying the last page just because the title reused a target ID.
        assert!(mailbox.update_display(Some(2), 60, now));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
    }

    #[test]
    fn stale_buffer_cannot_spend_the_next_menu_pages_frame_budget() {
        let mailbox = LatestRgba::new();
        let mut frame = vec![0; RGBA_BYTES];
        let tick = Instant::now() - Duration::from_secs(1);
        mailbox.update_display(Some(7), 10, tick);
        mailbox.publish_on_route(&[1; 32], 7, 2, 4, 1, false);
        mailbox.update_display(Some(7), 10, tick);
        mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        mailbox.publish_on_route(&[2; 32], 7, 2, 4, 1, true);
        mailbox.route.store(2, Ordering::Release);
        mailbox.update_display(Some(7), 10, Instant::now());
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        mailbox.publish_on_route(&[3; 32], 7, 2, 4, 2, true);
        let (_, stamp) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert_eq!(stamp.route, 2);
        assert!(frame.iter().all(|v| *v == 3));
    }

    #[test]
    fn route_changes_still_obey_the_configured_menu_rate() {
        let mailbox = LatestRgba::new();
        let mut frame = vec![0; RGBA_BYTES];
        // Use a future clock origin to keep the callback inside the rate
        // limit regardless of how long the test worker is descheduled.
        let tick = Instant::now() + Duration::from_secs(60);
        mailbox.update_display(Some(7), 10, tick);
        mailbox.publish_on_route(&[1; 32], 7, 2, 4, 1, false);
        mailbox.update_display(Some(7), 10, tick);
        mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        mailbox.route.store(2, Ordering::Release);
        mailbox.publish_on_route(&[2; 32], 7, 2, 4, 2, true);
        mailbox.update_display(Some(7), 10, tick + Duration::from_millis(97));
        assert!(mailbox.take_into(&mut frame, Duration::ZERO).is_none());
        mailbox.update_display(Some(7), 10, tick + Duration::from_millis(98));
        let (_, stamp) = mailbox.take_into(&mut frame, Duration::ZERO).unwrap();
        assert_eq!(stamp.route, 2);
    }

    #[test]
    fn vise_close_resumes_phone_without_stopping_watchers() {
        let mailbox = LatestRgba::new();
        let now = Instant::now();
        let phone = vec![99; RGBA_BYTES];
        let app = vec![42; APP_BYTES];
        let mut out = vec![0; RGBA_BYTES];
        assert!(mailbox.update_display(Some(1), 60, now));
        mailbox.publish_app(&app, 1, 690, 1206);
        assert!(mailbox.update_display(Some(1), 60, now));
        mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        for _ in 0..600 {
            mailbox.publish_phone(&phone);
        }
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        let later = now + Duration::from_secs(300);
        mailbox.publish_app(&app, 1, 690, 1206);
        assert!(mailbox.update_display(Some(1), 60, later));
        assert!(!mailbox.update_display(None, 60, later));
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.publish_app(&app, 1, 690, 1206);
        mailbox.publish_phone(&phone);
        assert!(matches!(
            mailbox.take_into(&mut out, Duration::ZERO),
            Some((TakenFrame::Phone, _))
        ));
        assert_eq!(out[0], 99);
    }

    #[test]
    fn vise_last_draw_is_sent_at_viewer_rate_without_another_draw() {
        for (fps, delay) in [(10, 98), (60, 16)] {
            let mailbox = LatestRgba::new();
            let mut out = vec![0; RGBA_BYTES];
            let now = Instant::now();
            mailbox.publish_app(&vec![1; APP_BYTES], 1, 690, 1206);
            mailbox.update_display(Some(1), fps, now);
            mailbox.take_into(&mut out, Duration::ZERO).unwrap();
            mailbox.publish_app(&vec![2; APP_BYTES], 1, 690, 1206);
            mailbox.publish_app(&vec![3; APP_BYTES], 1, 690, 1206);
            mailbox.update_display(Some(1), fps, now + Duration::from_millis(3));
            assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
            mailbox.update_display(Some(1), fps, now + Duration::from_millis(delay));
            mailbox.take_into(&mut out, Duration::ZERO).unwrap();
            assert_eq!(out[0], 3);
        }
    }

    #[test]
    fn a_temporary_collision_discards_the_buffer_but_allows_a_fresh_draw() {
        let mailbox = LatestRgba::new();
        let mut out = vec![0; RGBA_BYTES];
        mailbox.publish_app(&[22; 2 * 3 * 4], 4, 2, 3);
        mailbox.update_display(Some(4), 60, Instant::now());
        mailbox.invalidate();
        mailbox.forget_app();
        mailbox.update_display(Some(0), 60, Instant::now());
        mailbox.publish_phone(&vec![88; RGBA_BYTES]);
        mailbox.update_display(Some(4), 60, Instant::now());
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_none());
        mailbox.publish_app(&[33; 2 * 3 * 4], 4, 2, 3);
        mailbox.update_display(Some(4), 60, Instant::now());
        assert!(mailbox.take_into(&mut out, Duration::ZERO).is_some());
        assert_eq!(out[0], 33);
    }

    #[test]
    fn landscape_attachment_is_packed_clockwise_into_the_portrait_wire() {
        let mailbox = LatestRgba::new();
        let mut out = vec![0; RGBA_BYTES];
        let input: Vec<u8> = (1..=8).flat_map(|v| [v; 4]).collect();
        mailbox.publish_app(&input, 7, 4, 2);
        mailbox.update_display(Some(7), 60, Instant::now());
        let (_, stamp) = mailbox.take_into(&mut out, Duration::ZERO).unwrap();
        assert!(mailbox.current(stamp));
        let row = WIDTH as usize * 4;
        assert_eq!(
            [
                out[0],
                out[row - 4],
                out[RGBA_BYTES - row],
                out[RGBA_BYTES - 4]
            ],
            [5, 1, 8, 4]
        );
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
            Some((TakenFrame::Phone, _))
        ));
        assert_eq!(out[0], 0x22);
    }
}
