//! The phone camera's extra controls for the companion app.
//!
//! The title's phone Camera app (and selfie prompts) switch the whole game view to a square
//! viewfinder in the middle of the frame; the phone screen itself is not drawn then, so the
//! mod streams the game frame's centre square instead (see [`compose_frame`]). Aiming is mouse
//! look and the shutter is the left mouse button, so this module owns one uinput virtual mouse
//! on the host: `/api/look` moves it, `/api/camera?action=take` clicks it and zoom turns its
//! wheel. The other camera functions are keyboard keys the title already binds (injected
//! through the mod's input queue).

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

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
        let ev = InputEvent { sec: 0, usec: 0, kind, code, value };
        // SAFETY: reading `ev`'s own bytes for the write.
        let bytes = unsafe {
            std::slice::from_raw_parts((&ev as *const InputEvent).cast::<u8>(), std::mem::size_of::<InputEvent>())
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

static MOUSE: Mutex<Option<Mouse>> = Mutex::new(None);
/// Fractional mouse motion not yet sent.
static REST: Mutex<[f32; 2]> = Mutex::new([0.0, 0.0]);
/// Set once when the virtual mouse could not be opened, so the log is not flooded.
static FAILED: AtomicU32 = AtomicU32::new(0);

fn with_mouse<R>(f: impl FnOnce(&mut Mouse) -> R) -> Option<R> {
    let mut guard = MOUSE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        match Mouse::open() {
            Some(mouse) => *guard = Some(mouse),
            None => {
                if FAILED.fetch_add(1, Ordering::Relaxed) == 0 {
                    if let Some(host) = crate::host_handle() {
                        host.log(
                            pengvin_mod::LogLevel::Warn,
                            "iFruit Companion: camera mouse unavailable (/dev/uinput could not be opened)",
                        );
                    }
                }
                return None;
            }
        }
    }
    guard.as_mut().map(f)
}

/// Moves the mouse by `dx`, `dy` counts (fractions carried to the next call).
pub fn look(dx: f32, dy: f32) {
    if !dx.is_finite() || !dy.is_finite() {
        return;
    }
    let mut rest = REST.lock().unwrap_or_else(|e| e.into_inner());
    rest[0] += dx;
    rest[1] += dy;
    let step = [rest[0].trunc(), rest[1].trunc()];
    rest[0] -= step[0];
    rest[1] -= step[1];
    drop(rest);
    let (sx, sy) = (step[0] as i32, step[1] as i32);
    if sx != 0 || sy != 0 {
        with_mouse(|mouse| mouse.rel(sx, sy));
    }
}

/// Clicks the left mouse button (the camera shutter). Held briefly on its own thread so the
/// HTTP handler does not wait.
pub fn click() {
    thread::spawn(|| {
        with_mouse(|mouse| {
            mouse.button(true);
            thread::sleep(Duration::from_millis(70));
            mouse.button(false);
        });
    });
}

/// Turns the mouse wheel by `notches` (zoom).
pub fn wheel(notches: i32) {
    if notches != 0 {
        with_mouse(|mouse| mouse.wheel(notches));
    }
}

/// Packs a `side`×`side` RGBA frame (the centre square of the game frame) into the 512×1024
/// streamed phone frame: the viewfinder square on the top half, a dark panel below it for the
/// app's own camera buttons. Area-free bilinear sampling: the source is far larger than the
/// destination, which is fine for a viewfinder preview.
pub fn compose_frame(src: &[u8], side: usize, out: &mut [u8]) {
    out.fill(0);
    for pixel in out.chunks_exact_mut(4) {
        pixel[0] = 10;
        pixel[1] = 10;
        pixel[2] = 14;
        pixel[3] = 255;
    }
    if side == 0 || src.len() < side * side * 4 {
        return;
    }
    let scale = side as f32 / SIDE as f32;
    for y in 0..SIDE {
        let fy = ((y as f32 + 0.5) * scale - 0.5).clamp(0.0, (side - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(side - 1);
        let ty = fy - y0 as f32;
        let row0 = y0 * side * 4;
        let row1 = y1 * side * 4;
        let dst_row = y * OUT_W * 4;
        for x in 0..SIDE {
            let fx = ((x as f32 + 0.5) * scale - 0.5).clamp(0.0, (side - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(side - 1);
            let tx = fx - x0 as f32;
            let o = dst_row + x * 4;
            let i00 = row0 + x0 * 4;
            let i10 = row0 + x1 * 4;
            let i01 = row1 + x0 * 4;
            let i11 = row1 + x1 * 4;
            for c in 0..4 {
                let top = src[i00 + c] as f32 * (1.0 - tx) + src[i10 + c] as f32 * tx;
                let bot = src[i01 + c] as f32 * (1.0 - tx) + src[i11 + c] as f32 * tx;
                out[o + c] = (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    debug_assert!(out.len() >= OUT_W * OUT_H * 4);
}
