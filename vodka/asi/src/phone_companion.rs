// SPDX-License-Identifier: GPL-3.0-or-later
//! One completed GPU readback at a time. Never encode on the rendering thread.
use super::{
    display::{Canvas, Signal},
    mono_ms,
    pacing::Cadence,
};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;
static CADENCE: Cadence = Cadence::new();
static VIEWER: AtomicBool = AtomicBool::new(false);
static CAMERA: AtomicBool = AtomicBool::new(false);
static LAST: AtomicU64 = AtomicU64::new(0);
// The HTTP server reads this setting before it starts the encoder.
static FPS: std::sync::LazyLock<AtomicU32> = std::sync::LazyLock::new(|| {
    let fps = std::env::var("LARP_PHONE_FPS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(60);
    AtomicU32::new(fps.clamp(10, 60))
});
static QUALITY: AtomicU32 = AtomicU32::new(62);
static REFRESH: AtomicBool = AtomicBool::new(true);
static STOP: AtomicBool = AtomicBool::new(false);
pub const FRAME_ROUTES: bool = true;
type Picture = (u64, u32, Arc<Vec<u8>>);
static BUS: std::sync::LazyLock<Mutex<Picture>> =
    std::sync::LazyLock::new(|| Mutex::new((0, 0, Arc::new(Vec::new()))));
static READY: Condvar = Condvar::new();
pub fn fps_limit() -> u32 {
    FPS.load(Relaxed)
}
pub fn jpeg_quality() -> u8 {
    QUALITY.load(Relaxed) as u8
}
pub fn set_fps_limit(f: u32) {
    let f = f.clamp(10, 60);
    if FPS.swap(f, Relaxed) != f {
        CADENCE.reset();
    }
}
pub fn set_jpeg_quality(q: u8) {
    let q = u32::from(q.clamp(35, 90));
    if QUALITY.swap(q, Relaxed) != q {
        CADENCE.reset();
    }
}
pub fn is_unlocked() -> bool {
    VIEWER.load(Relaxed)
}
pub fn client_connected() {
    REFRESH.store(true, Relaxed);
    VIEWER.store(true, Relaxed)
}
pub fn client_disconnected() {
    VIEWER.store(false, Relaxed);
    CAMERA.store(false, Relaxed)
}
pub fn is_viewfinder_mode() -> bool {
    CAMERA.load(Relaxed)
}
pub fn set_viewfinder_mode(v: bool) {
    if CAMERA.swap(v, Relaxed) != v {
        CADENCE.reset();
    }
}
fn portrait_age() -> u64 {
    let t = LAST.load(Relaxed);
    if t == 0 {
        return u64::MAX;
    }
    mono_ms().saturating_sub(t)
}
pub fn is_phone_visible() -> bool {
    portrait_age() < super::exit::PORTRAIT_TIMEOUT_MS
}
// Sample LAST once so a concurrent render cannot fall between the two checks.
pub fn poll_visibility(continuing: bool, hud: bool, eligible: bool) -> (bool, bool) {
    let age = portrait_age();
    let held = super::exit::hold_camera(age, continuing, hud, eligible);
    (age < super::exit::PORTRAIT_TIMEOUT_MS || held, held)
}
pub fn interactive() -> bool {
    is_viewfinder_mode()
        || (is_phone_visible() && mono_ms().saturating_sub(LAST.load(Relaxed)) < 140)
}
pub fn set_unlocked(open: bool) {
    REFRESH.store(open, Relaxed);
    if open {
        CAMERA.store(false, Relaxed);
    }
}
pub fn notify_select_pressed() {
    REFRESH.store(true, Relaxed)
}
static EXIT: Mutex<super::exit::Exit> = Mutex::new(super::exit::Exit::new());

pub fn notify_back_pressed() {
    // Do not briefly flip CAMERA off and back on while the HUD is still up.
    EXIT.lock()
        .unwrap_or_else(|e| e.into_inner())
        .pressed(capture_route(true), mono_ms());
}

pub fn back_exit_confirmed() -> bool {
    EXIT.lock().unwrap_or_else(|e| e.into_inner()).confirmed(
        capture_route(true),
        mono_ms(),
        crate::title::camera_status(),
    )
}
pub fn wait_frame_routed(seq: u64, ms: u64) -> Option<Picture> {
    let (v, _) = READY
        .wait_timeout_while(BUS.lock().unwrap(), Duration::from_millis(ms), |v| {
            v.0 == seq && !STOP.load(Relaxed)
        })
        .unwrap();
    (v.0 != 0 && v.0 != seq).then(|| v.clone())
}
pub fn stop() {
    STOP.store(true, Relaxed);
    READY.notify_all()
}
unsafe extern "C" {
    fn read_frame(dst: *mut u8, route: *mut u32) -> i32;
}
#[unsafe(no_mangle)]
pub(crate) extern "C" fn capture_route(camera: bool) -> u32 {
    let route = if camera {
        &crate::ifruit::VIEWFINDER_ROUTE
    } else {
        &crate::ifruit::PORTRAIT_ROUTE
    };
    route.load(std::sync::atomic::Ordering::Acquire)
}
#[unsafe(no_mangle)]
pub(crate) extern "C" fn portrait_activity() {
    CADENCE.reset();
}
static CANVAS: std::sync::LazyLock<Mutex<Canvas>> = std::sync::LazyLock::new(Default::default);
static CANVAS_DRAWS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn canvas_requires_adapter(route: u32) -> bool {
    CANVAS.lock().unwrap().requires_adapter(route, mono_ms())
}

pub(super) fn folder_route(bridge: &crate::server::Bridge) -> (u32, bool) {
    let canvas = CANVAS.lock().unwrap();
    let route = capture_route(false);
    if bridge.app_screen.load(std::sync::atomic::Ordering::Acquire) {
        if canvas.folder(route) {
            (route, false)
        } else {
            (0, false)
        }
    } else {
        canvas
            .returned_folder(route)
            .map_or((0, false), |previous| (previous, true))
    }
}

pub(super) fn canvas_page(
    bridge: &crate::server::Bridge,
    channel: crate::canvas_input::Channel,
    page: crate::canvas_input::Page,
) {
    use crate::canvas_input::{Channel, INPUT};
    use std::sync::atomic::Ordering::Acquire;
    if page.revision == 0 {
        return;
    }
    let owner = match channel {
        Channel::Palmshift => Some(Signal::Palmshift),
        Channel::PhoneKit => Some(Signal::PhoneKit),
        Channel::Folder => Some(Signal::Folder),
        _ => None,
    };
    let now = mono_ms();
    let mut canvas = CANVAS.lock().unwrap();
    let mut input = INPUT.lock().unwrap();
    if let Some(owner) = owner
        && bridge.app_screen.load(Acquire)
        && bridge.has_viewer()
        && bridge.visible.load(Acquire)
        && !bridge.camera_active.load(Acquire)
        && canvas.resume_menu(owner, capture_route(false), now)
    {
        input.start(channel);
    }
    input.page(channel, page, now);
}

pub(super) fn canvas_event(event: Signal) {
    let mut canvas = CANVAS.lock().unwrap();
    let route = capture_route(false);
    use crate::canvas_input::{Channel, INPUT};
    match event {
        Signal::Wallpaper => INPUT.lock().unwrap().start(Channel::Wallpaper),
        Signal::Folder => INPUT.lock().unwrap().start(Channel::Folder),
        Signal::Palmshift => INPUT.lock().unwrap().start(Channel::Palmshift),
        Signal::PhoneKit => INPUT.lock().unwrap().start(Channel::PhoneKit),
        Signal::Trap => INPUT.lock().unwrap().start(Channel::Trap),
        Signal::TrapClosed if canvas.trap_active(route) => {
            INPUT.lock().unwrap().start(Channel::Trap);
        }
        Signal::Handoff => INPUT.lock().unwrap().handoff(route),
        _ => {}
    }
    canvas.signal(event, route, mono_ms());
}

#[unsafe(no_mangle)]
pub(super) extern "C" fn portrait_seen(app: bool) {
    if app {
        CANVAS_DRAWS.fetch_add(1, Relaxed);
    }
    let now = mono_ms();
    if now.saturating_sub(LAST.swap(now, Relaxed)) > 300 {
        REFRESH.store(true, Relaxed);
    }
}
#[unsafe(no_mangle)]
extern "C" fn stream_mode() -> u32 {
    if !VIEWER.load(Relaxed) || STOP.load(Relaxed) || crate::android_tile::capture_blocked() {
        return 0;
    }
    let camera = is_viewfinder_mode();
    if REFRESH.load(Relaxed) {
        CADENCE.reset();
    }
    CADENCE.fps(mono_ms(), fps_limit(), camera) | (u32::from(camera) << 8)
}
pub fn start_encoder() -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("iFruit JPEG".into())
        .spawn(|| {
            let mut rgba = vec![0; 512 * 1024 * 4];
            let mut last = vec![0; rgba.len()];
            let mut corrected = Vec::new();
            let mut previous_rows = 0;
            let mut quality = 0;
            let mut previous_route = 0;
            let mut h264: Option<crate::forward_video_enc::ForwardH264Encoder> = None;
            let mut codec_policy = crate::forward_video::CodecPolicy::default();
            let mut last_ifv1_codec: Option<crate::forward_video::ForwardCodec> = None;
            let mut last_ifv1_route: u32 = 0;
            let mut motion_frames: u32 = 0;
            let mut motion_fps: u32 = 0;
            let mut motion_window = std::time::Instant::now();
            let ifv1_start = std::time::Instant::now();
            while !STOP.load(Relaxed) {
                let mut route = 0;
                let frame = unsafe { read_frame(rgba.as_mut_ptr(), &mut route) };
                if frame == 0 || crate::android_tile::capture_blocked() {
                    std::thread::sleep(Duration::from_millis(if VIEWER.load(Relaxed) {
                        2
                    } else {
                        30
                    }));
                    continue;
                }
                let camera = frame == 3;
                if route == 0 || route != capture_route(camera) || camera != is_viewfinder_mode() {
                    continue;
                }
                let Some(bridge) = crate::ifruit::INSTANCE.get() else {
                    continue;
                };
                // A VISE canvas covers the still-rendering native home. Only
                // its first readback can claim the current portrait generation.
                if !camera {
                    // Bind each interactive page to a fresh GPU capture. A tap on
                    // the old photo grid must never become a Save in the editor.
                    let in_app = bridge.app_screen.load(Relaxed);
                    let next_page = frame == 2 && in_app && {
                        let canvas = CANVAS.lock().unwrap();
                        canvas.opening(route, mono_ms())
                            || (canvas.interactive(route)
                                && crate::canvas_input::INPUT.lock().unwrap().changed(route))
                    };
                    if frame == 2 && (!in_app || next_page) {
                        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
                        if pending.route() != route
                            || !bridge.visible.load(Relaxed)
                            || bridge.camera_active.load(Relaxed)
                            || crate::android_tile::capture_blocked()
                            || !bridge.has_viewer()
                        {
                            continue;
                        }
                        bridge.retire_capture(&mut pending);
                        bridge
                            .app_screen
                            .store(true, std::sync::atomic::Ordering::Release);
                        let mut canvas = CANVAS.lock().unwrap();
                        if next_page
                            && canvas.interactive(route)
                            && !canvas.opening(route, mono_ms())
                        {
                            canvas.advance(pending.route());
                        } else {
                            canvas.enter(route, pending.route(), mono_ms());
                        }
                        if canvas.interactive(pending.route()) {
                            crate::canvas_input::INPUT
                                .lock()
                                .unwrap()
                                .bind(pending.route(), mono_ms());
                        }
                        route = pending.route();
                        crate::ifruit::PORTRAIT_ROUTE
                            .store(route, std::sync::atomic::Ordering::Release);
                        if next_page {
                            continue;
                        }
                    } else if frame != 2 && bridge.app_screen.load(Relaxed) {
                        let draws = CANVAS_DRAWS.load(Relaxed);
                        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
                        if pending.route() != route
                            || !bridge.app_screen.load(Relaxed)
                            || capture_route(false) != route
                            || CANVAS_DRAWS.load(Relaxed) != draws
                        {
                            continue;
                        }
                        // Publish the exact successor under the same lock the
                        // script tick uses to distinguish a release from a press.
                        let mut canvas = CANVAS.lock().unwrap();
                        if !canvas.restored(route, mono_ms(), draws) {
                            continue;
                        }
                        bridge.retire_capture(&mut pending);
                        canvas.advance(pending.route());
                        bridge
                            .app_screen
                            .store(false, std::sync::atomic::Ordering::Release);
                        crate::ifruit::PORTRAIT_ROUTE
                            .store(pending.route(), std::sync::atomic::Ordering::Release);
                        drop(canvas);
                        drop(pending);
                        super::log("VISE canvas returned to native display");
                        // Require a new readback under the restored input route.
                        continue;
                    }
                }
                let rows = if frame == 2 && CANVAS.lock().unwrap().wallpaper(route) {
                    crate::canvas_input::INPUT
                        .lock()
                        .unwrap()
                        .photo_rows(route, mono_ms())
                } else {
                    0
                };
                let q = jpeg_quality();
                let jpeg_viewer = bridge.latest.receiver_count() > 0;
                let avc_viewer = bridge.has_avc_viewer();
                let idr_due = avc_viewer
                    && (bridge
                        .idr_requested
                        .load(std::sync::atomic::Ordering::Acquire)
                        || bridge.latest_ifv1.borrow().is_none());
                let pixels_same = !REFRESH.swap(false, Relaxed)
                    && previous_route == route
                    && previous_rows == rows
                    && quality == q
                    && last == rgba;
                if !idr_due
                    && CADENCE.repeated(
                        mono_ms(),
                        frame == 1,
                        !pixels_same,
                        (&last, quality),
                        (&rgba, q),
                    )
                {
                    continue;
                }
                // Compare the raw readbacks first. Static crops skip both
                // the color conversion and the JPEG/H.264 encode.
                let pixels = if rows == 0 {
                    &rgba
                } else {
                    corrected.clone_from(&rgba);
                    crate::canvas_input::correct_photo(&mut corrected, rows);
                    &corrected
                };
                let mut published = false;
                let mut jpeg_bytes: Option<Vec<u8>> = None;
                if jpeg_viewer || avc_viewer {
                    let mut bytes = Vec::with_capacity(64000);
                    let need_jpeg = jpeg_viewer;
                    if need_jpeg
                        && crate::stream_jpeg::encode(&mut bytes, pixels, q, camera).is_ok()
                    {
                        if crate::android_tile::capture_blocked() || route != capture_route(camera)
                        {
                            continue;
                        }
                        if avc_viewer {
                            jpeg_bytes = Some(bytes.clone());
                        }
                        // Keep the unmodified JPEG and its generation together.
                        // The shared bridge adds IFRT1 and camera-only IFTS1.
                        let mut b = BUS.lock().unwrap();
                        b.0 += 1;
                        b.1 = route;
                        b.2 = Arc::new(bytes);
                        READY.notify_one();
                        published = true;
                    }
                }
                if avc_viewer {
                    if !pixels_same {
                        motion_frames = motion_frames.saturating_add(1);
                    }
                    let elapsed = motion_window.elapsed();
                    if elapsed >= Duration::from_millis(500) {
                        let secs = elapsed.as_secs_f32().max(0.001);
                        motion_fps = (motion_frames as f32 / secs).round() as u32;
                        motion_frames = 0;
                        motion_window = std::time::Instant::now();
                    }
                    let mut codec = codec_policy.select_codec(camera, motion_fps, true, 0);
                    if codec == crate::forward_video::ForwardCodec::H264 && h264.is_none() {
                        h264 = crate::forward_video_enc::ForwardH264Encoder::new(512, 1024);
                        if h264.is_none() {
                            codec = crate::forward_video::ForwardCodec::Jpeg;
                        }
                    }
                    let pts_us = ifv1_start.elapsed().as_micros() as u64;
                    let cam_flag = if camera {
                        crate::forward_video::FLAG_CAMERA_MODE
                    } else {
                        0
                    };
                    let force_idr = bridge
                        .idr_requested
                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                        || last_ifv1_codec != Some(crate::forward_video::ForwardCodec::H264)
                        || last_ifv1_route != route;
                    let guard = || {
                        !crate::android_tile::capture_blocked() && route == capture_route(camera)
                    };
                    if codec == crate::forward_video::ForwardCodec::H264
                        && let Some(enc) = h264.as_mut()
                        && let Some((annex_b, is_kf)) = enc.encode_rgba(pixels, force_idr)
                    {
                        let mut flags = crate::forward_video::FLAG_ANNEX_B | cam_flag;
                        if is_kf {
                            flags |= crate::forward_video::FLAG_KEYFRAME;
                        }
                        let hdr = crate::forward_video::Ifv1Header {
                            flags,
                            codec: crate::forward_video::ForwardCodec::H264,
                            route_id: route,
                            pts_us,
                            payload_len: annex_b.len() as u32,
                        };
                        if bridge.publish_ifv1_if(hdr, annex_b, guard) {
                            last_ifv1_codec = Some(crate::forward_video::ForwardCodec::H264);
                            last_ifv1_route = route;
                            published = true;
                        }
                    } else {
                        if jpeg_bytes.is_none() {
                            let mut bytes = Vec::with_capacity(64000);
                            if crate::stream_jpeg::encode(&mut bytes, pixels, q, camera).is_ok() {
                                jpeg_bytes = Some(bytes);
                            }
                        }
                        if let Some(bytes) = jpeg_bytes.as_deref() {
                            let hdr = crate::forward_video::Ifv1Header {
                                flags: crate::forward_video::FLAG_KEYFRAME | cam_flag,
                                codec: crate::forward_video::ForwardCodec::Jpeg,
                                route_id: route,
                                pts_us,
                                payload_len: bytes.len() as u32,
                            };
                            if bridge.publish_ifv1_if(hdr, bytes, guard) {
                                last_ifv1_codec = Some(crate::forward_video::ForwardCodec::Jpeg);
                                last_ifv1_route = route;
                                published = true;
                            }
                        }
                    }
                }
                if published {
                    previous_route = route;
                    previous_rows = rows;
                    quality = q;
                    if !pixels_same {
                        std::mem::swap(&mut last, &mut rgba);
                    }
                }
            }
        })?;
    Ok(())
}
