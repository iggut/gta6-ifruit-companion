//! Read-only picture observation. The ordinary Screens API sees the title
//! before mods paint. Ask for the composed picture and fall back cleanly on
//! stock hosts. No tile registration, focus grab, or global key provider.
use super::{
    Capture, HEIGHT, Host, LatestRgba, RGBA_BYTES, ScreenWatcher, WIDTH, phone_display::Display,
};
use pengvin_mod::phone;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Native,
    Attached(Display),
    Provider(u64),
    // A complete private texture. It supplies pixels only, never actions.
    Layer,
    Managed { app: u32, screen: u64 },
    Overlay,
    Protected,
}

impl Route {
    pub fn select(
        display: Option<Display>,
        state: phone::PhoneState,
        painted: u64,
        composed: bool,
    ) -> Self {
        if let Some(surface) = display {
            return Self::Attached(surface);
        }
        if state.open != 0 && composed && painted != 0 {
            return Self::Managed {
                app: state.open,
                screen: painted,
            };
        }
        if painted != 0 && composed {
            return Self::Overlay;
        }
        if state.open != 0 || state.flags & phone::PhoneState::LANDSCAPE != 0 {
            return Self::Protected;
        }
        Self::Native
    }
    // A separate VISE target still has its own ownership handshake. A
    // native overlay may not appear in Screens paints at all.
    pub fn guard_overlay(self, busy: bool) -> Self {
        if busy && !matches!(self, Self::Attached(_)) {
            Self::Protected
        } else {
            self
        }
    }
    pub fn managed(self) -> u32 {
        if let Self::Managed { app, .. } = self {
            app
        } else {
            0
        }
    }
}

type Press = extern "C" fn(u64, u32, u8) -> bool;
type Read = unsafe extern "C" fn(usize, u64, *const u8, usize, bool, Press);

#[repr(C)]
struct PostWatch {
    base: ScreenWatcher,
    magic: u64,
    on_post: Option<Read>,
}
const _: () = assert!(size_of::<PostWatch>() == 56);

type LayerFn = unsafe extern "C" fn(u64, u64, *mut u8, usize) -> u64;
#[repr(C)]
struct LayerWatch {
    post: PostWatch,
    bind: Option<extern "C" fn(usize, LayerFn)>,
}
const _: () = assert!(size_of::<LayerWatch>() == 64);

extern "C" fn bind_layer(user: usize, reader: LayerFn) {
    if user != 0 {
        // SAFETY: only the native phone watcher supplies this callback.
        // The host binds its static reader synchronously at registration.
        let capture = unsafe { &*(user as *const Capture) };
        let _ = capture.paint.reader.set(reader);
    }
}

fn watch(
    host: Host,
    width: u32,
    height: u32,
    interval: u32,
    user: usize,
    callbacks: (Read, pengvin_mod::screens::ScreenReadFn),
    layers: bool,
) -> Option<(u64, bool)> {
    let (on_post, on_read) = callbacks;
    let base = ScreenWatcher {
        size: ScreenWatcher::SIZE_V1_4,
        width,
        height,
        read_x: 0,
        read_y: 0,
        read_width: width,
        read_height: height,
        read_every_ms: interval,
        on_read: Some(on_read),
    };
    let request = PostWatch {
        // A stock host ignores appended fields but rejects the invalid region.
        base: ScreenWatcher {
            size: size_of::<PostWatch>() as u32,
            read_x: u32::MAX,
            on_read: None,
            ..base
        },
        magic: 0x4946_5255_4954_0002,
        on_post: Some(on_post),
    };
    let api = &host.raw().screens;
    if layers {
        let extended = LayerWatch {
            post: PostWatch {
                base: ScreenWatcher {
                    size: size_of::<LayerWatch>() as u32,
                    ..request.base
                },
                magic: 0x4946_5255_4954_0003,
                on_post: Some(on_post),
            },
            bind: Some(bind_layer),
        };
        // SAFETY: a complete LayerWatch, including its ScreenWatcher prefix,
        // is live until the synchronous call returns. Older hosts reject it.
        let handle = unsafe { (api.watch)(api.ctx, std::ptr::from_ref(&extended).cast(), user) };
        if handle != 0 {
            return Some((handle, true));
        }
    }
    // SAFETY: both layouts begin with ScreenWatcher. The host copies this
    // request synchronously. Both callback contexts outlive unwatch.
    let handle = unsafe { (api.watch)(api.ctx, std::ptr::from_ref(&request).cast(), user) };
    if handle != 0 {
        Some((handle, true))
    } else {
        host.screens().watch(&base, user).map(|id| (id, false))
    }
}

#[derive(Default)]
pub(super) struct Paint {
    screen: AtomicU64,
    observed: AtomicU64,
    reader: OnceLock<LayerFn>,
    press: OnceLock<Press>,
}

impl Paint {
    pub fn clear(&self) {
        self.screen.store(0, Ordering::Release);
        self.observed.store(0, Ordering::Release);
    }
    pub fn layer(&self, last: u64, pixels: &mut Arc<Vec<u8>>) -> u64 {
        let Some(read) = self.reader.get() else {
            return 0;
        };
        let screen = self.observed.load(Ordering::Acquire);
        let output = Arc::make_mut(pixels);
        output.resize(RGBA_BYTES, 0);
        // SAFETY: the static reader accepts a writable 512x1024 RGBA
        // buffer and never retains it. No other mod's code is called.
        unsafe { read(screen, last, output.as_mut_ptr(), output.len()) }
    }
    pub fn screen(&self) -> u64 {
        self.screen.load(Ordering::Acquire)
    }
    pub fn press(&self, expected: u64, app: u32, key: u8) -> bool {
        let Some(action) = action(key) else {
            return false;
        };
        let screen = self.screen();
        // The renderer checks both identifiers again under the phone's own
        // lock and queues one press directly for that app. Never fall through.
        screen == expected
            && screen != 0
            && app != 0
            && self.press.get().is_some_and(|f| f(screen, app, action))
    }
}

pub(super) fn action(key: u8) -> Option<u8> {
    Some(match key {
        0x26 => phone::PRESS_UP,
        0x28 => phone::PRESS_DOWN,
        0x25 => phone::PRESS_LEFT,
        0x27 => phone::PRESS_RIGHT,
        0x0d => phone::PRESS_ACCEPT,
        0x1b => phone::PRESS_BACK,
        _ => return None,
    } as u8)
}

unsafe extern "C" fn post(
    user: usize,
    screen: u64,
    data: *const u8,
    size: usize,
    covered: bool,
    press: Press,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || data.is_null() || size != RGBA_BYTES {
            return;
        }
        // SAFETY: registered from a stable Companion, stopped in shutdown.
        let capture = unsafe { &*(user as *const Capture) };
        capture.paint.press.get_or_init(|| press);
        capture.paint.observed.store(screen, Ordering::Release);
        capture
            .paint
            .screen
            .store(if covered { screen } else { 0 }, Ordering::Release);
        // SAFETY: the host lends the specified region for this call.
        unsafe { super::read_screen(user, screen, data, size) };
    }));
}

pub(super) fn phone(host: Host, capture: &Capture, interval: u32) -> Option<(u64, bool)> {
    watch(
        host,
        WIDTH,
        HEIGHT,
        interval,
        std::ptr::from_ref(capture) as usize,
        (post, super::read_screen),
        true,
    )
}

struct Target {
    route: u32,
    display: Display,
    latest: Arc<LatestRgba>,
    screen: AtomicU64,
}

impl Target {
    fn frame(&self, screen: u64, bytes: &[u8]) {
        let d = self.display;
        if self.route != self.latest.route.load(Ordering::Acquire)
            || screen == 0
            || !d.readable
            || bytes.len() != d.width as usize * d.height as usize * 4
        {
            return;
        }
        // Screen IDs are stable for a GPU image. Do not mix a second image
        // of the same size into this attachment, even after the first draw.
        let first = self
            .screen
            .compare_exchange(0, screen, Ordering::AcqRel, Ordering::Acquire);
        if first.is_err_and(|id| id != screen) {
            self.latest.reject(d.generation);
            return;
        }
        self.latest.publish_on_route(
            bytes,
            d.generation,
            d.width as usize,
            d.height as usize,
            self.route,
        );
    }
}

unsafe extern "C" fn custom(user: usize, screen: u64, data: *const u8, size: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || data.is_null() || size > 4096 * 4096 * 4 {
            return;
        }
        // SAFETY: TargetWatch owns this stable box through unwatch. The
        // renderer lends exactly size bytes for the duration of the callback.
        unsafe { (&*(user as *const Target)).frame(screen, std::slice::from_raw_parts(data, size)) }
    }));
}

unsafe extern "C" fn composed_custom(
    user: usize,
    screen: u64,
    data: *const u8,
    size: usize,
    _: bool,
    _: Press,
) {
    unsafe { custom(user, screen, data, size) }
}

pub(super) struct TargetWatch {
    target: Box<Target>,
    handle: u64,
    host: Host,
}

impl Drop for TargetWatch {
    fn drop(&mut self) {
        self.host.screens().unwatch(self.handle);
    }
}

impl TargetWatch {
    pub fn sync(
        slot: &mut Option<Self>,
        host: Host,
        latest: &Arc<LatestRgba>,
        display: Option<Display>,
    ) {
        let display = display.filter(|d| d.readable);
        // VISE can change pages while reusing a texture. Bind the route
        // when scheduling reads, never when an old GPU result arrives.
        let route = latest.route.load(Ordering::Acquire);
        if slot.as_ref().map(|w| (w.target.display, w.target.route)) == display.map(|d| (d, route))
        {
            return;
        }
        let screen = slot
            .as_ref()
            .filter(|w| Some(w.target.display) == display)
            .map_or(0, |w| w.target.screen.load(Ordering::Acquire));
        *slot = None;
        let Some(display) = display else { return };
        let target = Box::new(Target {
            route,
            display,
            latest: latest.clone(),
            screen: AtomicU64::new(screen),
        });
        let user = std::ptr::from_ref(&*target) as usize;
        if let Some((handle, _)) = watch(
            host,
            display.width,
            display.height,
            1,
            user,
            (composed_custom, custom),
            false,
        ) {
            *slot = Some(Self {
                target,
                handle,
                host,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layer_reader_follows_only_the_observed_screen() {
        unsafe extern "C" fn read(screen: u64, last: u64, out: *mut u8, len: usize) -> u64 {
            if screen != 71 || len != RGBA_BYTES {
                return u64::MAX;
            }
            if last != 12 {
                // SAFETY: Paint::layer supplies the checked writable length.
                unsafe { out.write_bytes(7, len) };
            }
            12
        }
        let paint = Paint::default();
        let mut bytes = Arc::new(Vec::new());
        assert_eq!(paint.layer(0, &mut bytes), 0);
        assert!(bytes.is_empty());
        paint.reader.set(read).unwrap();
        assert_eq!(paint.layer(0, &mut bytes), u64::MAX);
        paint.observed.store(71, Ordering::Release);
        assert_eq!(paint.layer(u64::MAX, &mut bytes), 12);
        assert_eq!((bytes[0], bytes[RGBA_BYTES - 1]), (7, 7));
        Arc::make_mut(&mut bytes)[0] = 9;
        assert_eq!(paint.layer(12, &mut bytes), 12);
        assert_eq!(bytes[0], 9);
        assert_eq!(paint.screen(), 0);
        assert!(!paint.press(71, 1, 0x0d));
        paint.clear();
        assert_eq!(paint.layer(12, &mut bytes), u64::MAX);
    }

    #[test]
    fn input_requires_a_registered_app_and_a_composed_frame() {
        let native = phone::PhoneState::default();
        let custom = phone::PhoneState { open: 77, ..native };
        assert_eq!(Route::select(None, native, 0, true), Route::Native);
        assert_eq!(Route::select(None, native, 9, true), Route::Overlay);
        assert_eq!(Route::select(None, custom, 0, false), Route::Protected);
        assert_eq!(Route::select(None, custom, 0, true), Route::Protected);
        assert_eq!(
            Route::select(None, custom, 9, true),
            Route::Managed { app: 77, screen: 9 }
        );
        let d = Display {
            id: 36,
            generation: 1,
            width: 380,
            height: 700,
            readable: true,
        };
        assert_eq!(Route::select(Some(d), custom, 9, true), Route::Attached(d));
        assert_eq!(Route::Native.guard_overlay(true), Route::Protected);
        assert_eq!(Route::Native.guard_overlay(false), Route::Native);
        assert_eq!(Route::Attached(d).guard_overlay(true), Route::Attached(d));
        assert_eq!(
            Route::select(None, custom, 9, true).guard_overlay(true),
            Route::Protected
        );
    }

    #[test]
    fn only_navigation_is_scoped_to_an_app() {
        let paint = Paint::default();
        extern "C" fn press(screen: u64, app: u32, action: u8) -> bool {
            (screen, app, action) == (77, 12, phone::PRESS_BACK as u8)
        }
        paint.press.set(press).unwrap();
        assert!(!paint.press(77, 12, 0x1b));
        paint.screen.store(77, Ordering::Release);
        assert!(paint.press(77, 12, 0x1b));
        assert!(!paint.press(76, 12, 0x1b));
        assert!(!paint.press(77, 13, 0x1b));
        assert_eq!((0..=u8::MAX).filter(|k| action(*k).is_some()).count(), 6);
        paint.clear();
        assert!(!paint.press(77, 12, 0x1b));
    }

    #[test]
    fn delayed_target_callback_cannot_supply_a_new_pages_pixels() {
        let latest = Arc::new(LatestRgba::new());
        let display = Display {
            id: 36,
            generation: 7,
            width: 2,
            height: 4,
            readable: true,
        };
        let watcher = |route| Target {
            route,
            display,
            latest: latest.clone(),
            screen: AtomicU64::new(0),
        };
        let old = watcher(1);
        let now = std::time::Instant::now();
        latest.update_display(Some(7), 60, now);
        latest.route.store(2, Ordering::Release);
        old.frame(10, &[1; 32]);
        latest.update_display(Some(7), 60, now);
        let mut pixels = vec![0; RGBA_BYTES];
        assert!(
            latest
                .take_into(&mut pixels, std::time::Duration::ZERO)
                .is_none()
        );
        watcher(2).frame(10, &[2; 32]);
        old.frame(10, &[3; 32]);
        latest.update_display(Some(7), 60, now);
        let (_, stamp) = latest
            .take_into(&mut pixels, std::time::Duration::ZERO)
            .unwrap();
        assert_eq!(stamp.route, 2);
        assert!(pixels.iter().all(|v| *v == 2));
    }

    #[test]
    fn a_second_image_with_equal_dimensions_invalidates_the_capture() {
        let latest = Arc::new(LatestRgba::new());
        let target = Target {
            route: 1,
            display: Display {
                id: 36,
                generation: 8,
                width: 7,
                height: 11,
                readable: true,
            },
            latest: latest.clone(),
            screen: AtomicU64::new(0),
        };
        target.frame(10, &[11; 7 * 11 * 4]);
        target.frame(20, &[22; 7 * 11 * 4]);
        target.frame(10, &[33; 7 * 11 * 4]);
        let mut out = vec![0; RGBA_BYTES];
        latest.update_display(Some(8), 60, std::time::Instant::now());
        assert!(
            latest
                .take_into(&mut out, std::time::Duration::ZERO)
                .is_none()
        );
    }
}
