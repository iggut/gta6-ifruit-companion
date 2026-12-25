// SPDX-License-Identifier: GPL-3.0-or-later
//! One completed GPU readback at a time. Never encode on the rendering thread.
use super::mono_ms;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;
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
static BUS: std::sync::LazyLock<Mutex<(u64, Arc<Vec<u8>>)>> =
    std::sync::LazyLock::new(|| Mutex::new((0, Arc::new(Vec::new()))));
static READY: Condvar = Condvar::new();
pub fn fps_limit() -> u32 {
    FPS.load(Relaxed)
}
pub fn jpeg_quality() -> u8 {
    QUALITY.load(Relaxed) as u8
}
pub fn set_fps_limit(f: u32) {
    FPS.store(f.clamp(10, 60), Relaxed)
}
pub fn set_jpeg_quality(q: u8) {
    QUALITY.store(q.clamp(35, 90).into(), Relaxed)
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
    CAMERA.store(v, Relaxed)
}
pub fn is_phone_visible() -> bool {
    let t = LAST.load(Relaxed);
    t != 0 && mono_ms().saturating_sub(t) < 350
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
pub fn notify_back_pressed() {
    set_viewfinder_mode(false)
}
pub fn wait_frame(seq: u64, ms: u64) -> Option<(u64, Arc<Vec<u8>>)> {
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
    fn read_frame(dst: *mut u8) -> i32;
}
#[unsafe(no_mangle)]
extern "C" fn portrait_seen() {
    let now = mono_ms();
    if now.saturating_sub(LAST.swap(now, Relaxed)) > 300 {
        REFRESH.store(true, Relaxed);
    }
}
#[unsafe(no_mangle)]
extern "C" fn stream_mode() -> u32 {
    if !VIEWER.load(Relaxed) || STOP.load(Relaxed) {
        return 0;
    }
    fps_limit() | (u32::from(is_viewfinder_mode()) << 8)
}
pub fn start_encoder() -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("iFruit JPEG".into())
        .spawn(|| {
            let mut rgba = vec![0; 512 * 1024 * 4];
            let mut last = Vec::new();
            let mut quality = 0;
            while !STOP.load(Relaxed) {
                let frame = unsafe { read_frame(rgba.as_mut_ptr()) };
                if frame == 0 {
                    std::thread::sleep(Duration::from_millis(if VIEWER.load(Relaxed) {
                        2
                    } else {
                        30
                    }));
                    continue;
                }
                // The game continues drawing home underneath a VISE page.
                // Keep the last page until the handset closes or changes mode.
                if let Some(bridge) = crate::ifruit::INSTANCE.get() {
                    if frame == 2 && is_phone_visible() && !is_viewfinder_mode() {
                        bridge.app_screen.store(true, Relaxed);
                    } else if bridge.app_screen.load(Relaxed) {
                        continue;
                    }
                }
                let q = jpeg_quality();
                if !REFRESH.swap(false, Relaxed) && last == rgba && q == quality {
                    continue;
                }
                quality = q;
                last.clone_from(&rgba);
                let mut bytes = Vec::with_capacity(64000);
                let mut encoder = jpeg_encoder::Encoder::new(&mut bytes, q);
                encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
                if encoder
                    .encode(&rgba, 512, 1024, jpeg_encoder::ColorType::Rgba)
                    .is_ok()
                {
                    let mut b = BUS.lock().unwrap();
                    b.0 += 1;
                    b.1 = Arc::new(bytes);
                    READY.notify_one();
                }
            }
        })?;
    Ok(())
}
