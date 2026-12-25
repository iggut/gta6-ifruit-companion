// SPDX-License-Identifier: GPL-3.0-or-later
// Adapt the runner-facing API used by the existing companion modules.
extern crate self as larp_gpu;
extern crate self as larp_loader;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Instant;
#[path = "../../standalone/camera.rs"]
mod camera;
#[path = "../../standalone/host.rs"]
mod ifruit_host;
#[path = "../../standalone/view.rs"]
mod ifruit_view;
#[path = "../../../pengvin/ifruit-companion/src/input_queue.rs"]
mod input_queue;
#[path = "../../../pengvin/ifruit-companion/src/phone_touch.rs"]
mod phone_touch;
#[path = "../../../pengvin/ifruit-companion/src/server.rs"]
mod server;
#[path = "../../../pengvin/ifruit-companion/src/ws.rs"]
mod ws;
include!(concat!(env!("OUT_DIR"), "/runtime_mod.rs"));
mod phone_companion;
mod title;
const WIDTH: u32 = 512;
const HEIGHT: u32 = 1024;
fn mono_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
unsafe extern "C" {
    fn stage_hook(target: usize, entry: usize, original: *mut usize) -> bool;
    fn gameplay_visible() -> bool;
    fn rendering() -> bool;
    fn report(message: *const std::ffi::c_char);
}
fn log(s: &str) {
    if let Ok(s) = std::ffi::CString::new(s) {
        unsafe { report(s.as_ptr()) }
    }
}
unsafe fn detour(
    at: usize,
    expected: &[u8],
    _: &[u8],
    entry: usize,
    original: &AtomicUsize,
) -> Result<(), ()> {
    let mut bytes = vec![0; expected.len()];
    let mut trampoline = 0;
    if !ifruit_host::Memory.read(at, &mut bytes)
        || bytes != expected
        || !unsafe { stage_hook(at, entry, &mut trampoline) }
    {
        log(&format!(
            "Hook unavailable, expected prefix {expected:02x?}"
        ));
        return Err(());
    }
    original.store(trampoline, Ordering::Release);
    Ok(())
}
static SESSION: Mutex<Option<ifruit::Session>> = Mutex::new(None);
static PLAY: AtomicBool = AtomicBool::new(false);
mod pipeline {
    pub fn holding_input() -> bool {
        !super::PLAY.load(super::Ordering::Relaxed)
    }
}
fn world_drawn_for() -> Option<()> {
    unsafe { rendering() }.then_some(())
}
mod mouselook {
    pub fn hud_component_visible(_: u32) -> bool {
        super::title::camera()
    }
}
#[unsafe(no_mangle)]
extern "C" fn companion_start(base: usize) -> bool {
    if !title::init(base) {
        log("Unsupported control layout");
        return false;
    }
    match ifruit::start_for_verified_title(base) {
        Ok(Some(s)) => {
            *SESSION.lock().unwrap() = Some(s);
            log(if phone_touch::available() {
                "Positional touch ready"
            } else {
                "Positional touch unavailable"
            });
            true
        }
        Err(e) => {
            log(&e);
            false
        }
        _ => false,
    }
}
#[unsafe(no_mangle)]
extern "C" fn companion_stop() {
    SESSION.lock().unwrap().take();
    phone_companion::stop();
}
#[repr(C)]
pub struct State {
    key: u32,
    x: f32,
    y: f32,
}
#[unsafe(no_mangle)]
extern "C" fn companion_tick(menu: bool) -> State {
    let (play, bindings) = title::sample(menu || !unsafe { rendering() });
    let play = play && (phone_companion::is_phone_visible() || unsafe { gameplay_visible() });
    PLAY.store(play, Ordering::Relaxed);
    ifruit::WAKE.publish(bindings);
    let input = ifruit::poll(!menu && ifruit::focused(), play);
    State {
        key: input.key.into(),
        x: input.aim[0],
        y: input.aim[1],
    }
}
