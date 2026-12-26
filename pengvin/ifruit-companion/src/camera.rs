//! The phone camera's extra controls for the companion app.
//!
//! The title's phone Camera app (and selfie prompts) switch the whole game view to a square
//! viewfinder in the middle of the frame; the phone screen itself is not drawn then, so the
//! mod streams the game frame's centre square instead (see [`compose_frame`]). Aiming is mouse
//! look and the shutter is the left mouse button, so this module owns one uinput virtual mouse
//! on the host: `/api/look` moves it, `/api/camera?action=take` clicks it and zoom turns its
//! wheel. All uinput I/O runs on a single lazily-started worker thread and is gated on the
//! title being ready, window-focused, and in camera mode. The other camera functions are
//! keyboard keys the title already binds (injected through the mod's input queue).

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::server::Bridge;

/// Size of the viewfinder square in the streamed phone frame, and the frame's total size.
pub const SIDE: usize = 512;
const OUT_W: usize = 512;
const OUT_H: usize = 1024;

const UI_DEV_CREATE: u64 = 0x5501;
const UI_SET_EVBIT: u64 = 0x4004_5564;
const UI_SET_KEYBIT: u64 = 0x4004_5565;
const UI_SET_RELBIT: u64 = 0x4004_5566;
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_WHEEL: u16 = 8;
const BTN_LEFT: u16 = 0x110;

const AVAIL_UNKNOWN: u8 = 0;
const AVAIL_READY: u8 = 1;
const AVAIL_UNAVAILABLE: u8 = 2;

const CLICK_HOLD: Duration = Duration::from_millis(70);

unsafe extern "C" {
    fn ioctl(fd: i32, request: u64, arg: u64) -> i32;
}

#[repr(C)]
struct UInputUserDev {
    name: [u8; 80],
    id_bustype: u16,
    id_vendor: u16,
    id_product: u16,
    id_version: u16,
    ff_effects_max: u32,
    absmax: [u32; 64],
    absmin: [u32; 64],
    absfuzz: [u32; 64],
    absflat: [u32; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    sec: i64,
    usec: i64,
    kind: u16,
    code: u16,
    value: i32,
}

struct Mouse {
    file: File,
}

impl Mouse {
    fn open() -> Option<Self> {
        let file = OpenOptions::new().write(true).open("/dev/uinput").ok()?;
        let fd = file.as_raw_fd();
        // SAFETY: plain ioctls on the uinput control node, with the numbers the kernel ABI fixes.
        unsafe {
            if ioctl(fd, UI_SET_EVBIT, u64::from(EV_KEY)) != 0
                || ioctl(fd, UI_SET_EVBIT, u64::from(EV_REL)) != 0
                || ioctl(fd, UI_SET_RELBIT, u64::from(REL_X)) != 0
                || ioctl(fd, UI_SET_RELBIT, u64::from(REL_Y)) != 0
                || ioctl(fd, UI_SET_RELBIT, u64::from(REL_WHEEL)) != 0
                || ioctl(fd, UI_SET_KEYBIT, u64::from(BTN_LEFT)) != 0
            {
                return None;
            }
        }
        let mut dev = UInputUserDev {
            name: [0; 80],
            id_bustype: 0x03,
            id_vendor: 0x1234,
            id_product: 0x5678,
            id_version: 1,
            ff_effects_max: 0,
            absmax: [0; 64],
            absmin: [0; 64],
            absfuzz: [0; 64],
            absflat: [0; 64],
        };
        let name = b"iFruit Companion Camera";
        dev.name[..name.len()].copy_from_slice(name);
        // SAFETY: `dev` is a plain C struct of the size uinput expects (1116 bytes).
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&dev as *const UInputUserDev).cast::<u8>(),
                std::mem::size_of::<UInputUserDev>(),
            )
        };
        use std::io::Write as _;
        let mut w = &file;
        w.write_all(bytes).ok()?;
        // SAFETY: `UI_DEV_CREATE` takes no argument.
        let created = unsafe { ioctl(fd, UI_DEV_CREATE, 0) } == 0;
        if !created {
            return None;
        }
        // The kernel registers the device a moment after; early writes are dropped.
        thread::sleep(Duration::from_millis(350));
        Some(Self { file })
    }

    fn emit(&mut self, kind: u16, code: u16, value: i32) {
        let ev = InputEvent {
            sec: 0,
            usec: 0,
            kind,
            code,
            value,
        };
        // SAFETY: reading `ev`'s own bytes for the write.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&ev as *const InputEvent).cast::<u8>(),
                std::mem::size_of::<InputEvent>(),
            )
        };
        use std::io::Write as _;
        let mut w = &self.file;
        let _ = w.write_all(bytes);
    }

    fn syn(&mut self) {
        self.emit(EV_SYN, 0, 0);
    }

    fn rel(&mut self, dx: i32, dy: i32) {
        if dx != 0 {
            self.emit(EV_REL, REL_X, dx);
        }
        if dy != 0 {
            self.emit(EV_REL, REL_Y, dy);
        }
        if dx != 0 || dy != 0 {
            self.syn();
        }
    }

    fn button(&mut self, down: bool) {
        self.emit(EV_KEY, BTN_LEFT, i32::from(down));
        self.syn();
    }

    fn wheel(&mut self, notches: i32) {
        self.emit(EV_REL, REL_WHEEL, notches);
        self.syn();
    }
}

#[derive(Default)]
struct MouseQueue {
    dx: f32,
    dy: f32,
    rest_x: f32,
    rest_y: f32,
    wheel: i32,
    click_pending: bool,
    shutter_held: bool,
    viewer_required: bool,
    prewarm: bool,
    stopping: bool,
}

impl MouseQueue {
    fn clear_events(&mut self) {
        self.dx = 0.0;
        self.dy = 0.0;
        self.rest_x = 0.0;
        self.rest_y = 0.0;
        self.wheel = 0;
        self.click_pending = false;
        self.viewer_required = false;
    }

    fn has_work(&self) -> bool {
        self.stopping
            || self.prewarm
            || self.dx != 0.0
            || self.dy != 0.0
            || self.wheel != 0
            || self.click_pending
    }
}

struct WorkerState {
    queue: Mutex<MouseQueue>,
    notify: Condvar,
    available: AtomicU8,
    // Covers work taken out of the queue while uinput was registering.
    generation: AtomicU64,
}

/// Owns a single lazily-started worker thread driving `/dev/uinput` for camera aiming,
/// shutter clicks, and zoom. Never sleeps or spawns unbounded threads on HTTP calls.
pub struct Controller {
    state: Arc<WorkerState>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self {
            state: Arc::new(WorkerState {
                queue: Mutex::new(MouseQueue::default()),
                notify: Condvar::new(),
                available: AtomicU8::new(AVAIL_UNKNOWN),
                generation: AtomicU64::new(0),
            }),
            worker: Mutex::new(None),
        }
    }

    pub fn is_unavailable(&self) -> bool {
        self.state.available.load(Ordering::Relaxed) == AVAIL_UNAVAILABLE
    }

    #[cfg(test)]
    pub(crate) fn generation_for_test(&self) -> u64 {
        self.state.generation.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub fn set_unavailable_for_test(&self) {
        self.state
            .available
            .store(AVAIL_UNAVAILABLE, Ordering::Relaxed);
    }

    fn ensure_worker(&self, bridge: &Arc<Bridge>) -> Result<(), &'static str> {
        if self.is_unavailable() {
            return Err("uinput_unavailable");
        }
        let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if worker.is_none() {
            let state = Arc::clone(&self.state);
            let weak = Arc::downgrade(bridge);
            let handle = thread::Builder::new()
                .name("ifruit-uinput".into())
                .spawn(move || run_worker(state, weak))
                .map_err(|_| {
                    self.state
                        .available
                        .store(AVAIL_UNAVAILABLE, Ordering::Relaxed);
                    "uinput_unavailable"
                })?;
            *worker = Some(handle);
        }
        Ok(())
    }

    /// Starts the worker and opens `/dev/uinput` asynchronously once camera mode opens.
    pub fn prewarm(&self, bridge: &Arc<Bridge>) {
        if self.state.available.load(Ordering::Relaxed) != AVAIL_UNKNOWN {
            return;
        }
        if self.ensure_worker(bridge).is_ok() {
            let mut q = self.state.queue.lock().unwrap_or_else(|e| e.into_inner());
            if !q.stopping {
                q.prewarm = true;
                self.state.notify.notify_one();
            }
        }
    }

    /// Discards queued mouse motion, wheel notches, and pending shutter clicks.
    pub fn clear_pending(&self) {
        let mut q = self.state.queue.lock().unwrap_or_else(|e| e.into_inner());
        self.state.generation.fetch_add(1, Ordering::Release);
        q.clear_events();
        q.prewarm = false;
        if q.shutter_held {
            self.state.notify.notify_one();
        }
    }

    fn event_queue(
        &self,
        bridge: &Arc<Bridge>,
    ) -> Result<std::sync::MutexGuard<'_, MouseQueue>, &'static str> {
        self.ensure_worker(bridge)?;
        let mut q = self.state.queue.lock().unwrap_or_else(|e| e.into_inner());
        if q.stopping {
            return Err("uinput_unavailable");
        }
        // The caller holds commands through admission, so a scoped request
        // always has a viewer here. Keep legacy standalone controls working.
        q.viewer_required |= bridge.has_viewer();
        Ok(q)
    }

    /// Moves the camera-look mouse by `dx`, `dy` counts while camera mode and focus hold.
    pub fn look(&self, bridge: &Arc<Bridge>, dx: f32, dy: f32) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        if !dx.is_finite() || !dy.is_finite() {
            return Ok(());
        }
        let mut q = self.event_queue(bridge)?;
        q.dx = (q.dx + dx).clamp(-8000.0, 8000.0);
        q.dy = (q.dy + dy).clamp(-8000.0, 8000.0);
        self.state.notify.notify_one();
        Ok(())
    }

    /// Queues a left-mouse shutter click while camera mode and focus hold.
    pub fn click(&self, bridge: &Arc<Bridge>) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        let mut q = self.event_queue(bridge)?;
        q.click_pending = true;
        self.state.notify.notify_one();
        Ok(())
    }

    /// Queues mouse wheel notches (zoom) while camera mode and focus hold.
    pub fn wheel(&self, bridge: &Arc<Bridge>, notches: i32) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        if notches == 0 {
            return Ok(());
        }
        let mut q = self.event_queue(bridge)?;
        q.wheel = (q.wheel + notches).clamp(-10, 10);
        self.state.notify.notify_one();
        Ok(())
    }

    /// Stops the worker thread cleanly and drops any queued events.
    pub fn shutdown(&self) {
        let mut q = self.state.queue.lock().unwrap_or_else(|e| e.into_inner());
        self.state.generation.fetch_add(1, Ordering::Release);
        q.clear_events();
        q.prewarm = false;
        q.stopping = true;
        self.state.notify.notify_all();
        drop(q);
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

fn can_emit_now(
    state: &WorkerState,
    bridge: &Weak<Bridge>,
    generation: u64,
    viewer_required: bool,
) -> bool {
    let Some(bridge) = bridge.upgrade() else {
        return false;
    };
    bridge.camera_mouse_allowed().is_ok()
        && (!viewer_required || bridge.has_viewer())
        && state.generation.load(Ordering::Acquire) == generation
}

fn open_or_mark_unavailable(state: &WorkerState, mouse: &mut Option<Mouse>) -> bool {
    if mouse.is_some() {
        return true;
    }
    match Mouse::open() {
        Some(dev) => {
            *mouse = Some(dev);
            state.available.store(AVAIL_READY, Ordering::Relaxed);
            true
        }
        None => {
            if state.available.swap(AVAIL_UNAVAILABLE, Ordering::Relaxed) != AVAIL_UNAVAILABLE
                && let Some(host) = crate::host_handle()
            {
                host.log(
                    pengvin_mod::LogLevel::Warn,
                    "iFruit Companion: camera mouse unavailable (/dev/uinput could not be opened)",
                );
            }
            false
        }
    }
}

fn run_worker(state: Arc<WorkerState>, bridge: Weak<Bridge>) {
    let mut mouse: Option<Mouse> = None;
    loop {
        let (dx, dy, wheel, click, prewarm, generation, viewer_required) = {
            let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
            while !q.has_work() {
                q = state.notify.wait(q).unwrap_or_else(|e| e.into_inner());
            }
            if q.stopping {
                q.clear_events();
                break;
            }
            let generation = state.generation.load(Ordering::Acquire);
            let prewarm = std::mem::take(&mut q.prewarm);
            let viewer_required = std::mem::take(&mut q.viewer_required);
            if !can_emit_now(&state, &bridge, generation, viewer_required) {
                q.clear_events();
                continue;
            } else {
                q.rest_x += std::mem::take(&mut q.dx);
                q.rest_y += std::mem::take(&mut q.dy);
                let sx = q.rest_x.trunc();
                let sy = q.rest_y.trunc();
                q.rest_x -= sx;
                q.rest_y -= sy;
                let wheel = std::mem::take(&mut q.wheel);
                let click = std::mem::take(&mut q.click_pending);
                (sx, sy, wheel, click, prewarm, generation, viewer_required)
            }
        };
        let has_event = dx != 0.0 || dy != 0.0 || wheel != 0 || click;
        let current = || can_emit_now(&state, &bridge, generation, viewer_required);
        if !(prewarm || has_event) || !current() {
            continue;
        }
        if !open_or_mark_unavailable(&state, &mut mouse) {
            state
                .queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear_events();
            continue;
        }
        // Check this batch again after the 350 ms registration sleep. Never
        // drop the next batch, which might belong to a newly opened camera.
        let Some(dev) = mouse.as_mut() else {
            continue;
        };
        // Serialize the final generation check and short writes with a
        // transition. Device registration above never holds this lock.
        let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
        let (sx, sy) = (dx as i32, dy as i32);
        if (sx != 0 || sy != 0) && current() {
            dev.rel(sx, sy);
        }
        if wheel != 0 && current() {
            dev.wheel(wheel);
        }
        if click && current() {
            dev.button(true);
            q.shutter_held = true;
            let deadline = Instant::now() + CLICK_HOLD;
            while !q.stopping && state.generation.load(Ordering::Acquire) == generation {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                if left.is_zero() {
                    break;
                }
                let (guard, timeout) = state
                    .notify
                    .wait_timeout(q, left)
                    .unwrap_or_else(|e| e.into_inner());
                q = guard;
                if timeout.timed_out() {
                    break;
                }
            }
            // Always release BTN_LEFT even on focus loss or shutdown so it cannot stick.
            dev.button(false);
            q.shutter_held = false;
        }
    }
}

/// Packs a `side`×`side` RGBA frame (the centre square of the game frame) into the 512×1024
/// streamed phone frame: the viewfinder square on the top half, a dark panel below it for the
/// app's own camera buttons. Uses fixed-point bilinear interpolation with a precomputed X table
/// and fills only the bottom panel so the top half is written once.
pub fn compose_frame(src: &[u8], side: usize, out: &mut [u8]) {
    let total_bytes = OUT_W * OUT_H * 4;
    debug_assert!(out.len() >= total_bytes);
    let top_bytes = SIDE * OUT_W * 4;
    let has_source = side != 0 && src.len() >= side * side * 4;
    let panel_start = if has_source { top_bytes } else { 0 };
    out[panel_start..total_bytes]
        .as_chunks_mut::<4>()
        .0
        .fill([10, 10, 14, 255]);
    if !has_source {
        return;
    }
    let scale = side as f32 / SIDE as f32;
    let max_idx = side - 1;
    let mut x_lut = [(0usize, 0usize, 0u32); SIDE];
    for (x, entry) in x_lut.iter_mut().enumerate() {
        let fx = ((x as f32 + 0.5) * scale - 0.5).clamp(0.0, max_idx as f32);
        let x0 = fx.floor() as usize;
        let x1 = (x0 + 1).min(max_idx);
        let wx = ((fx - x0 as f32) * 256.0 + 0.5) as u32;
        *entry = (x0 * 4, x1 * 4, wx);
    }
    let row_stride = side * 4;
    for y in 0..SIDE {
        let fy = ((y as f32 + 0.5) * scale - 0.5).clamp(0.0, max_idx as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(max_idx);
        let wy = ((fy - y0 as f32) * 256.0 + 0.5) as u32;
        let inv_wy = 256 - wy;
        let row0 = y0 * row_stride;
        let row1 = y1 * row_stride;
        let dst_row = y * OUT_W * 4;
        for (x, &(ox0, ox1, wx)) in x_lut.iter().enumerate() {
            let inv_wx = 256 - wx;
            let i00 = row0 + ox0;
            let i10 = row0 + ox1;
            let i01 = row1 + ox0;
            let i11 = row1 + ox1;
            let o = dst_row + x * 4;
            for c in 0..3 {
                let top = src[i00 + c] as u32 * inv_wx + src[i10 + c] as u32 * wx;
                let bot = src[i01 + c] as u32 * inv_wx + src[i11 + c] as u32 * wx;
                out[o + c] = ((top * inv_wy + bot * wy + 32_768) >> 16) as u8;
            }
            out[o + 3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_controller_rejects_and_clear_pending_drops_queued_events() {
        let ctrl = Controller::new();
        {
            let mut q = ctrl.state.queue.lock().unwrap();
            q.dx = 12.5;
            q.dy = -4.2;
            q.rest_x = 0.5;
            q.rest_y = 0.25;
            q.wheel = 3;
            q.click_pending = true;
            q.prewarm = true;
        }
        ctrl.clear_pending();
        {
            let q = ctrl.state.queue.lock().unwrap();
            assert_eq!(q.dx, 0.0);
            assert_eq!(q.dy, 0.0);
            assert_eq!(q.rest_x, 0.0);
            assert_eq!(q.rest_y, 0.0);
            assert_eq!(q.wheel, 0);
            assert!(!q.click_pending);
            assert!(!q.prewarm);
        }

        let bridge = Arc::new(Bridge::new(crate::server::Config::test_config()));
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.window_focused.store(true, Ordering::Relaxed);
        bridge.camera_active.store(true, Ordering::Relaxed);
        ctrl.set_unavailable_for_test();
        assert_eq!(ctrl.look(&bridge, 5.0, 5.0), Err("uinput_unavailable"));
        assert_eq!(ctrl.click(&bridge), Err("uinput_unavailable"));
        assert_eq!(ctrl.wheel(&bridge, 1), Err("uinput_unavailable"));
        ctrl.shutdown();
    }

    #[test]
    fn in_flight_mouse_events_expire_even_after_the_camera_recovers() {
        let bridge = Arc::new(Bridge::new(crate::server::Config::test_config()));
        let weak = Arc::downgrade(&bridge);
        let latest = crate::LatestRgba::with_route(bridge.capture_route());
        let state = &bridge.camera.state;
        bridge.ready.store(true, Ordering::Relaxed);
        bridge.visible.store(true, Ordering::Relaxed);
        bridge.window_focused.store(true, Ordering::Relaxed);
        bridge.set_camera_mode(true, &latest);
        let first = state.generation.load(Ordering::Acquire);
        let viewer = bridge.latest.subscribe();
        assert!(can_emit_now(state, &weak, first, true));
        drop(viewer);
        assert!(!can_emit_now(state, &weak, first, true));
        assert!(can_emit_now(state, &weak, first, false));
        let _viewer = bridge.latest.subscribe();
        bridge.set_camera_mode(false, &latest);
        bridge.set_camera_mode(true, &latest);
        assert!(!can_emit_now(state, &weak, first, true));
        let second = state.generation.load(Ordering::Acquire);
        assert!(can_emit_now(state, &weak, second, true));
        bridge.camera.clear_pending();
        assert!(!can_emit_now(state, &weak, second, true));
    }

    #[test]
    fn compose_frame_scales_top_half_and_fills_dark_panel() {
        let mut out = vec![0xAAu8; OUT_W * OUT_H * 4];
        // Empty input fills the entire frame with the dark panel color.
        compose_frame(&[], 0, &mut out);
        assert_eq!(&out[0..4], &[10, 10, 14, 255]);
        assert_eq!(&out[OUT_W * OUT_H * 4 - 4..], &[10, 10, 14, 255]);

        // Solid color preserves exact RGB with opaque alpha.
        let solid = [200u8, 120, 40, 128].repeat(128 * 128);
        compose_frame(&solid, 128, &mut out);
        assert_eq!(&out[0..4], &[200, 120, 40, 255]);
        assert_eq!(&out[(SIDE - 1) * OUT_W * 4..][..4], &[200, 120, 40, 255]);
        assert_eq!(&out[SIDE * OUT_W * 4..][..4], &[10, 10, 14, 255]);
        assert_eq!(&out[OUT_W * OUT_H * 4 - 4..], &[10, 10, 14, 255]);

        // 2x2 horizontal/vertical gradient interpolates smoothly to midpoint near center.
        let grad = [
            0u8, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 255, 255, 0, 255,
        ];
        compose_frame(&grad, 2, &mut out);
        let mid = &out[(256 * OUT_W + 256) * 4..][..4];
        assert!(mid[0].abs_diff(128) <= 2, "mid r={}", mid[0]);
        assert!(mid[1].abs_diff(128) <= 2, "mid g={}", mid[1]);
        assert_eq!(mid[2], 0);
        assert_eq!(mid[3], 255);
    }
}
