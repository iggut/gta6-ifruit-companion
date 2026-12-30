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
    // A focused text client accepts only dedicated, single-field operations.
    // Even on older clients this remains a view-only surface.
    Editor {
        app: u32,
        screen: u64,
        landscape: bool,
        clear: bool,
        ticket: u64,
    },
    Attached(Display),
    Provider(u64),
    Direct {
        app: u32,
        screen: u64,
        stamp: u64,
        landscape: bool,
        ticket: u64,
    },
    // A complete private texture. It supplies pixels only, never actions.
    Layer,
    Managed {
        app: u32,
        screen: u64,
        landscape: bool,
        ticket: u64,
    },
    Overlay,
    Protected,
}

// The host can rotate a registered app without replacing its GPU screen.
// Retire both pending reads and input when that happens.
pub(super) fn watched_app(state: phone::PhoneState) -> (u32, bool) {
    (
        state.open,
        state.open != 0 && state.flags & phone::PhoneState::LANDSCAPE != 0,
    )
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
        let (app, landscape) = watched_app(state);
        if app != 0 && composed && painted != 0 {
            return Self::Managed {
                app,
                screen: painted,
                landscape,
                ticket: 0,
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
    pub fn readable_attachment(self) -> bool {
        matches!(self, Self::Attached(d) if d.readable)
    }

    pub fn managed(self) -> u32 {
        if let Self::Managed { app, .. } = self {
            app
        } else {
            0
        }
    }
    pub fn ticket(self) -> u64 {
        match self {
            Self::Managed { ticket, .. } | Self::Direct { ticket, .. } => ticket,
            _ => 0,
        }
    }
    pub fn landscape(self) -> bool {
        match self {
            Self::Editor { landscape, .. }
            | Self::Managed { landscape, .. }
            | Self::Direct { landscape, .. } => landscape,
            Self::Attached(d) => d.readable && d.width > d.height,
            _ => false,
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

pub(super) const DIRECT: u64 = 1 << 61;
type Touch = extern "C" fn(u64, u32, u64, u64) -> bool;
type TouchFrame = unsafe extern "C" fn(usize, u64, *const u8, usize, u64, Touch);
#[repr(C)]
struct TouchWatch {
    layer: LayerWatch,
    on_touch_frame: Option<TouchFrame>,
}
const _: () = assert!(size_of::<TouchWatch>() == 72);

// v5 can post secondary controls to the script thread of the registered
// app. A probe (ticket and action zero) returns an opaque identity with
// three capability bits. The identity itself never goes over the wire.
type ExtraFn = extern "C" fn(u64, u32, u64, u64, u8) -> u64;

// Only the upright home uses the reserved (screen, app) = (0, 0).
// A matching reply consumes the gesture even when the host declined it.
// Earlier helpers return zero and continue using directional input.
#[derive(Clone, Copy)]
pub(super) struct HomeRow(ExtraFn);

impl HomeRow {
    pub fn request(self, (id, slot): (u32, u32), down: bool) -> bool {
        const HOME_ROW: u64 = 0x4946_524F_5700_0001;
        let ticket = (u64::from(slot) << 32) | u64::from(id);
        (self.0)(0, 0, HOME_ROW, ticket, if down { 2 } else { 1 }) == HOME_ROW
    }
}

#[repr(C)]
struct AppWatch {
    touch: TouchWatch,
    bind: Option<extern "C" fn(usize, ExtraFn)>,
}
const _: () = assert!(size_of::<AppWatch>() == 80);

type TextFn = unsafe extern "C" fn(u64, u32, u64, u8, *const u8, usize) -> u64;
#[repr(C)]
struct TextWatch {
    app: AppWatch,
    bind: Option<extern "C" fn(usize, TextFn)>,
}
const _: () = assert!(size_of::<TextWatch>() == 88);

extern "C" fn bind_text(user: usize, dispatch: TextFn) {
    if user != 0 {
        // SAFETY: synchronous binding of the same Capture as bind_app.
        let capture = unsafe { &*(user as *const Capture) };
        let _ = capture.paint.text.set(dispatch);
    }
}

extern "C" fn bind_app(user: usize, dispatch: ExtraFn) {
    if user != 0 {
        // SAFETY: same synchronous registration contract as bind_layer.
        let capture = unsafe { &*(user as *const Capture) };
        let _ = capture.paint.extra.set(dispatch);
    }
}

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
        let mut app = AppWatch {
            touch: TouchWatch {
                layer: extended,
                on_touch_frame: Some(touch_frame),
            },
            bind: Some(bind_app),
        };
        app.touch.layer.post.base.size = size_of::<TextWatch>() as u32;
        app.touch.layer.post.magic = 0x4946_5255_4954_0006;
        let request = TextWatch {
            app,
            bind: Some(bind_text),
        };
        // SAFETY: complete v6 descriptor. Earlier helpers reject this marker.
        let handle = unsafe { (api.watch)(api.ctx, std::ptr::from_ref(&request).cast(), user) };
        if handle != 0 {
            return Some((handle, true));
        }
        let mut app = request.app;
        app.touch.layer.post.base.size = size_of::<AppWatch>() as u32;
        app.touch.layer.post.magic = 0x4946_5255_4954_0005;
        // SAFETY: complete v5 descriptor, including all previous prefixes.
        let handle = unsafe { (api.watch)(api.ctx, std::ptr::from_ref(&app).cast(), user) };
        if handle != 0 {
            return Some((handle, true));
        }
        let mut touch = app.touch;
        touch.layer.post.base.size = size_of::<TouchWatch>() as u32;
        touch.layer.post.magic = 0x4946_5255_4954_0004;
        // SAFETY: the host copies the request synchronously. A host without
        // v4 support rejects the size or the sentinel, so retry v3 below.
        let handle = unsafe { (api.watch)(api.ctx, std::ptr::from_ref(&touch).cast(), user) };
        if handle != 0 {
            return Some((handle, true));
        }
        let mut extended = touch.layer;
        extended.post.base.size = size_of::<LayerWatch>() as u32;
        extended.post.magic = 0x4946_5255_4954_0003;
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
    touch: OnceLock<Touch>,
    extra: OnceLock<ExtraFn>,
    text: OnceLock<TextFn>,
    stamp: AtomicU64,
}

#[derive(Default)]
pub(super) struct Listener {
    active: Option<Route>,
    field: Option<Route>,
}

impl Paint {
    /// Read-only query on the game script thread. Older helpers do not
    /// recognize this empty destination and cannot supply the exact reply.
    pub fn native_page(&self) -> bool {
        const PAGE: u64 = 0x4946_4150_5000_0001;
        self.extra
            .get()
            .is_some_and(|f| f(0, 0, PAGE, 0, 253) == PAGE)
    }

    // The previous picture may have been replaced by the press itself.
    // Only accept a cue within one registered app, or Back on its exit.
    // Older helpers reject this reserved query without invoking the app.
    pub fn navigation_cue(
        &self,
        listening: &mut Listener,
        route: Route,
        repainting: Option<Route>,
        live: bool,
        exclusive: bool,
    ) -> Option<crate::cues::Cue> {
        use crate::cues::Cue;
        const NAVIGATION: u64 = 0x4946_4e41_5600_0001;
        let identity = |r| match r {
            Route::Managed {
                app,
                screen,
                landscape,
                ..
            } => Some((app, screen, landscape, 0)),
            Route::Direct {
                app,
                screen,
                landscape,
                stamp,
                ..
            } => Some((app, screen, landscape, stamp)),
            _ => None,
        };
        if !live {
            *listening = Listener::default();
            return None;
        }
        // Enter can transfer focus to the app while the key is still
        // down. The renderer exposes the field only after release. Keep
        // the old identity solely for that handoff. The host times it out.
        let field = listening.field.take();
        if exclusive && !matches!(route, Route::Editor { .. }) {
            listening.field = listening
                .active
                .take()
                .or(field)
                .filter(|old| *old == route && matches!(route, Route::Managed { .. }));
            return None;
        }
        let last = listening.active.and_then(identity);
        // A tagged layout can retire just before its replacement is painted.
        // Leave the cue with the host (350 ms expiry) during that gap. A
        // different owner, orientation, screen or overlay disarms it.
        if route == Route::Protected
            && let Some((app, screen, landscape, stamp)) = last
            && stamp != 0
            && repainting.and_then(identity) == Some((app, screen, landscape, 0))
        {
            return None;
        }
        let current = identity(route);
        listening.active = current.map(|_| route);
        // Opening a verified field transfers keyboard focus. Accept only
        // the Select that opened this same app's editor, then stop listening.
        if let Route::Editor {
            app,
            screen,
            landscape,
            ..
        } = route
        {
            return (last.or_else(|| field.and_then(identity))
                == Some((app, screen, landscape, 0))
                && self.extra.get()?(screen, app, 0, NAVIGATION, u8::MAX) == 2)
                .then_some(Cue::Select);
        }
        let leaving = route == Route::Native;
        let (app, screen, landscape, stamp) = if leaving { last? } else { current? };
        let code = self.extra.get()?(screen, app, stamp, NAVIGATION, u8::MAX);
        let (old_app, old_screen, old_landscape, old_stamp) = last?;
        if (app, screen, landscape) != (old_app, old_screen, old_landscape)
            || (stamp == 0) != (old_stamp == 0)
        {
            return None;
        }
        match code {
            1 if !leaving && (stamp == 0 || old_stamp != stamp) => Some(Cue::Move),
            2 if !leaving => Some(Cue::Select),
            3 => Some(Cue::Back),
            _ => None,
        }
    }

    pub fn home_row(&self) -> Option<HomeRow> {
        self.extra.get().copied().map(HomeRow)
    }

    pub fn clear(&self) {
        self.stamp.store(0, Ordering::Release);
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
    pub fn direct(&self, base: Route) -> Route {
        let stamp = self.stamp.load(Ordering::Acquire);
        if let Route::Managed {
            app,
            screen,
            landscape,
            ..
        } = base
        {
            if stamp != 0 && !self.send(screen, app, stamp, 0) {
                return Route::Protected;
            }
            if stamp == 0
                && let Some(dispatch) = self.text.get()
            {
                // SAFETY: a probe never lends bytes.
                let ticket = unsafe { dispatch(screen, app, 0, 0, std::ptr::null(), 0) };
                if ticket != 0 {
                    // SAFETY: ticket zero only queries the optional clear command.
                    let clear =
                        unsafe { dispatch(screen, app, 0, 4, std::ptr::null(), 0) } == ticket;
                    return Route::Editor {
                        app,
                        screen,
                        landscape,
                        clear,
                        ticket,
                    };
                }
            }
            let ticket = self.extra.get().map_or(0, |f| f(screen, app, stamp, 0, 0));
            return if stamp == 0 {
                Route::Managed {
                    app,
                    screen,
                    landscape,
                    ticket,
                }
            } else {
                Route::Direct {
                    app,
                    screen,
                    stamp,
                    landscape,
                    ticket,
                }
            };
        }
        if stamp == 0 || matches!(base, Route::Attached(_)) {
            return base;
        }
        Route::Protected
    }
    pub fn edit(&self, route: Route, action: u8, text: &str) -> bool {
        let Route::Editor {
            app,
            screen,
            ticket,
            clear,
            ..
        } = route
        else {
            return false;
        };
        ticket != 0
            && (matches!(action, 1..=3) || (action == 4 && clear))
            && self.screen() == screen
            && self.stamp.load(Ordering::Acquire) == 0
            && self.text.get().is_some_and(|dispatch| {
                // SAFETY: UTF-8 bytes borrowed only for this synchronous call.
                unsafe {
                    dispatch(screen, app, ticket, action, text.as_ptr(), text.len()) == ticket
                }
            })
    }

    pub fn app_action(&self, route: Route, action: u8) -> bool {
        let (screen, app, stamp) = match route {
            Route::Managed { screen, app, .. } => (screen, app, 0),
            Route::Direct {
                screen, app, stamp, ..
            } => (screen, app, stamp),
            _ => return false,
        };
        let ticket = route.ticket();
        ticket != 0
            && action != 0
            && screen == self.screen()
            && stamp == self.stamp.load(Ordering::Acquire)
            && self
                .extra
                .get()
                .is_some_and(|f| f(screen, app, stamp, ticket, action) == ticket)
    }
    pub fn send(&self, screen: u64, app: u32, stamp: u64, action: u64) -> bool {
        (1..DIRECT).contains(&stamp)
            && screen != 0
            && app != 0
            && self.screen() == screen
            && self.stamp.load(Ordering::Acquire) == stamp
            && self
                .touch
                .get()
                .is_some_and(|f| f(screen, app, stamp, action))
    }
    // True only when an older renderer queued the key and cannot send
    // feedback. A new helper reports the result via navigation_cue.
    pub fn press_needs_click(&self, expected: u64, app: u32, ticket: u64, key: u8) -> bool {
        let Some(action) = action(key) else {
            return false;
        };
        let screen = self.screen();
        // The renderer checks both identifiers again under the phone's own
        // lock and queues one press directly for that app. Never fall through.
        if self.stamp.load(Ordering::Acquire) != 0 || screen != expected || screen == 0 || app == 0
        {
            return false;
        }
        const PRESS: u64 = 0x4946_5052_4553_5300;
        // Only an unsupported opcode returns zero. Never retry a rejected
        // press against a different layout through the legacy callback.
        if let Some(extra) = self.extra.get()
            && extra(screen, app, PRESS | u64::from(action), ticket, 254) != 0
        {
            return false;
        }
        self.press.get().is_some_and(|f| f(screen, app, action))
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
        capture.paint.stamp.store(0, Ordering::Release);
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

unsafe extern "C" fn touch_frame(
    user: usize,
    screen: u64,
    data: *const u8,
    size: usize,
    stamp: u64,
    touch: Touch,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user == 0 || data.is_null() || size != RGBA_BYTES {
            return;
        }
        // SAFETY: same lifetime and full read contract as the post callback.
        let capture = unsafe { &*(user as *const Capture) };
        capture.paint.touch.get_or_init(|| touch);
        capture.paint.observed.store(screen, Ordering::Release);
        capture.paint.screen.store(screen, Ordering::Release);
        capture.paint.stamp.store(stamp, Ordering::Release);
        if (1..DIRECT).contains(&stamp) && capture.visible.load(Ordering::Acquire) {
            // SAFETY: the host lends exactly size bytes for this call.
            let bytes = unsafe { std::slice::from_raw_parts(data, size) };
            capture
                .latest
                .publish_app(bytes, DIRECT | stamp, WIDTH as usize, HEIGHT as usize);
        }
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
            first == Err(screen),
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
        assert!(!paint.press_needs_click(71, 1, 0, 0x0d));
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
            Route::Managed {
                app: 77,
                screen: 9,
                ticket: 0,
                landscape: false
            }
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
    fn landscape_follows_the_active_surface_and_changes_the_watch_on_rotation() {
        let sideways = phone::PhoneState {
            flags: phone::PhoneState::LANDSCAPE,
            ..Default::default()
        };
        let portrait = phone::PhoneState {
            open: 4,
            ..Default::default()
        };
        let rotated = phone::PhoneState {
            open: 4,
            ..sideways
        };
        assert_ne!(watched_app(portrait), watched_app(rotated));
        let managed = Route::select(None, rotated, 9, true);
        assert!(managed.landscape());
        assert_ne!(managed, Route::select(None, portrait, 9, true));
        let wide = Display {
            id: 8,
            generation: 3,
            width: 1200,
            height: 600,
            readable: true,
        };
        assert!(Route::select(Some(wide), portrait, 9, true).landscape());
        for route in [
            Route::select(Some(Display { width: 300, ..wide }), rotated, 9, true),
            Route::Attached(Display { width: 600, ..wide }),
            Route::Attached(Display {
                readable: false,
                ..wide
            }),
            Route::select(None, sideways, 9, true),
            Route::select(None, sideways, 0, false),
            Route::select(None, rotated, 0, true),
            managed.guard_overlay(true),
            Route::Provider(4),
            Route::Layer,
            Route::Native,
        ] {
            assert!(!route.landscape(), "{route:?}");
        }
    }

    #[test]
    fn native_page_requires_the_read_only_query_reply() {
        extern "C" fn legacy(_: u64, _: u32, _: u64, _: u64, _: u8) -> u64 {
            1
        }
        extern "C" fn current(screen: u64, id: u32, stamp: u64, ticket: u64, op: u8) -> u64 {
            if (screen, id, stamp, ticket, op) == (0, 0, 0x4946_4150_5000_0001, 0, 253) {
                stamp
            } else {
                0
            }
        }
        let paint = Paint::default();
        assert!(!paint.native_page());
        paint.extra.set(legacy).unwrap();
        assert!(!paint.native_page());
        let paint = Paint::default();
        paint.extra.set(current).unwrap();
        assert!(paint.native_page());
    }

    #[test]
    fn registered_navigation_needs_continuous_focus_and_the_same_app() {
        use crate::cues::Cue;
        static RESULT: AtomicU64 = AtomicU64::new(1);
        extern "C" fn read(screen: u64, app: u32, stamp: u64, ticket: u64, op: u8) -> u64 {
            if (screen, app, stamp, ticket, op) == (7, 3, 4, 0x4946_4e41_5600_0001, u8::MAX) {
                RESULT.load(Ordering::Relaxed)
            } else {
                0
            }
        }
        let paint = Paint::default();
        let page = |app, stamp| Route::Direct {
            app,
            screen: 7,
            landscape: false,
            stamp,
            ticket: 0,
        };
        let app = page(3, 4);
        let observed = |app| Route::Managed {
            app,
            screen: 7,
            landscape: false,
            ticket: 0,
        };
        let mut listening = Listener::default();
        let mut hear =
            |route, gap, live| paint.navigation_cue(&mut listening, route, gap, live, false);
        assert_eq!(hear(app, None, true), None);
        paint.extra.set(read).unwrap();
        assert_eq!(hear(page(3, 3), None, true), None);
        assert_eq!(hear(Route::Protected, Some(observed(3)), true), None);
        assert_eq!(hear(Route::Protected, Some(observed(3)), true), None);
        assert_eq!(hear(app, None, true), Some(Cue::Move));
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(page(3, 3), None, true), None);
        assert_eq!(hear(Route::Protected, Some(observed(6)), true), None);
        assert_eq!(hear(app, None, true), None);
        RESULT.store(2, Ordering::Relaxed);
        assert_eq!(hear(page(6, 4), None, true), None);
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(Route::Protected, None, true), None);
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(Route::Protected, Some(observed(3)), false), None);
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(app, None, true), Some(Cue::Select));
        assert_eq!(hear(Route::Native, None, true), None);
        assert_eq!(hear(app, None, true), None);
        RESULT.store(3, Ordering::Relaxed);
        assert_eq!(hear(Route::Native, None, true), Some(Cue::Back));
        assert_eq!(hear(Route::Native, None, true), None);
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(Route::Layer, None, true), None);
        RESULT.store(27, Ordering::Relaxed);
        assert_eq!(hear(app, None, true), None);
        assert_eq!(hear(app, None, true), None);
    }

    #[test]
    fn press_feedback_never_retries_or_crosses_an_editor_handoff() {
        static CALLS: AtomicU64 = AtomicU64::new(0);
        extern "C" fn extra(screen: u64, app: u32, stamp: u64, ticket: u64, action: u8) -> u64 {
            match (screen, app, stamp, ticket, action) {
                (7, 3, 0x4946_5052_4553_5310, 15, 254) => {
                    CALLS.fetch_add(1, Ordering::Relaxed);
                    1
                }
                (7, 3, 0, 0x4946_4e41_5600_0001, 255) => 2,
                _ => 0,
            }
        }
        let paint = Paint::default();
        paint.screen.store(7, Ordering::Release);
        paint.extra.set(extra).unwrap();
        extern "C" fn legacy(_: u64, _: u32, _: u8) -> bool {
            CALLS.fetch_add(10, Ordering::Relaxed);
            true
        }
        paint.press.set(legacy).unwrap();
        assert!(!paint.press_needs_click(6, 3, 15, 0x0d));
        assert!(!paint.press_needs_click(7, 3, 15, 0x0d));
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);
        assert!(paint.press_needs_click(7, 4, 0, 0x0d));
        assert_eq!(CALLS.load(Ordering::Relaxed), 11);
        let page = |app| Route::Managed {
            app,
            screen: 7,
            landscape: false,
            ticket: 15,
        };
        let editor = Route::Editor {
            app: 3,
            screen: 7,
            landscape: false,
            ticket: 99,
            clear: true,
        };
        let mut listening = Listener {
            active: Some(page(4)),
            field: None,
        };
        assert_eq!(
            paint.navigation_cue(&mut listening, editor, None, true, true),
            None
        );
        listening.active = Some(page(3));
        assert_eq!(
            paint.navigation_cue(&mut listening, editor, None, false, true),
            None
        );
        assert_eq!(
            paint.navigation_cue(&mut listening, editor, None, true, true),
            None
        );
        listening.active = Some(page(3));
        assert_eq!(
            paint.navigation_cue(&mut listening, editor, None, true, true),
            Some(crate::cues::Cue::Select)
        );
        assert_eq!(
            paint.navigation_cue(&mut listening, editor, None, true, true),
            None
        );
    }

    #[test]
    fn held_enter_waits_only_for_the_same_apps_verified_field() {
        extern "C" fn read(_: u64, _: u32, _: u64, _: u64, _: u8) -> u64 {
            2
        }
        let paint = Paint::default();
        paint.extra.set(read).unwrap();
        let page = Route::Managed {
            app: 3,
            screen: 7,
            landscape: false,
            ticket: 15,
        };
        let editor = Route::Editor {
            app: 3,
            screen: 7,
            landscape: false,
            ticket: 99,
            clear: true,
        };
        let mut listening = Listener::default();
        let mut hear =
            |route, exclusive| paint.navigation_cue(&mut listening, route, None, true, exclusive);
        assert_eq!(hear(page, false), None);
        assert_eq!(hear(page, true), None);
        assert_eq!(hear(page, true), None);
        assert_eq!(hear(editor, true), Some(crate::cues::Cue::Select));
        assert_eq!(hear(editor, true), None);
        assert_eq!(hear(page, false), None);
        assert_eq!(hear(page, true), None);
        assert_eq!(
            hear(page, false),
            None,
            "no delayed click on ordinary focus return"
        );
        assert_eq!(hear(page, true), None);
        assert_eq!(hear(Route::Overlay, true), None);
        assert_eq!(hear(editor, true), None);
    }

    #[test]
    fn only_navigation_is_scoped_to_an_app() {
        let paint = Paint::default();
        extern "C" fn press(screen: u64, app: u32, action: u8) -> bool {
            (screen, app, action) == (77, 12, phone::PRESS_BACK as u8)
        }
        paint.press.set(press).unwrap();
        assert!(!paint.press_needs_click(77, 12, 0, 0x1b));
        paint.screen.store(77, Ordering::Release);
        assert!(paint.press_needs_click(77, 12, 0, 0x1b));
        assert!(!paint.press_needs_click(76, 12, 0, 0x1b));
        assert!(!paint.press_needs_click(77, 13, 0, 0x1b));
        assert_eq!((0..=u8::MAX).filter(|k| action(*k).is_some()).count(), 6);
        paint.clear();
        assert!(!paint.press_needs_click(77, 12, 0, 0x1b));
    }

    #[test]
    fn editor_is_exclusive_to_the_painted_app_and_current_focus() {
        static TICKET: AtomicU64 = AtomicU64::new(5);
        unsafe extern "C" fn field(
            screen: u64,
            app: u32,
            ticket: u64,
            action: u8,
            data: *const u8,
            len: usize,
        ) -> u64 {
            let current = TICKET.load(Ordering::Acquire);
            if (screen, app) != (12, 41) {
                return 0;
            }
            match (ticket, action, len) {
                (0, 0, 0) if data.is_null() => current,
                (t, 1, 2) if t == current => {
                    // SAFETY: Paint::edit lends two bytes for the duration of the call.
                    assert_eq!(
                        unsafe { std::slice::from_raw_parts(data, len) },
                        "é".as_bytes()
                    );
                    current
                }
                (t, 2 | 3, 0) if t == current => current,
                _ => 0,
            }
        }
        let paint = Paint::default();
        paint.screen.store(12, Ordering::Release);
        let base = Route::Managed {
            app: 41,
            screen: 12,
            landscape: true,
            ticket: 0,
        };
        assert_eq!(paint.direct(base), base);
        paint.text.set(field).unwrap();
        let editor = paint.direct(base);
        assert!(editor.landscape());
        assert_eq!(editor.managed(), 0);
        assert_eq!(editor.ticket(), 0);
        assert!(!paint.edit(base, 1, "é"));
        assert!(paint.edit(editor, 1, "é"));
        assert!(paint.edit(editor, 2, ""));
        assert!(!paint.edit(editor, 4, ""));
        assert!(!paint.app_action(editor, 1));
        TICKET.store(6, Ordering::Release);
        assert!(!paint.edit(editor, 3, ""));
        let next = paint.direct(base);
        assert!(paint.edit(next, 3, ""));
        paint.stamp.store(71, Ordering::Release);
        assert!(!paint.edit(next, 3, ""));
        assert_eq!(paint.direct(base), Route::Protected);
        paint.clear();
        assert!(!paint.edit(next, 1, "é"));
    }

    #[test]
    fn app_controls_pin_the_painted_owner_and_reject_changed_bindings() {
        static GENERATION: AtomicU64 = AtomicU64::new(15);
        extern "C" fn extras(screen: u64, app: u32, stamp: u64, ticket: u64, action: u8) -> u64 {
            let current = GENERATION.load(Ordering::Relaxed);
            if (screen, app) == (12, 41)
                && matches!(stamp, 0 | 17)
                && ((action == 0 && ticket == 0) || (action == 4 && ticket == current))
            {
                current
            } else {
                0
            }
        }
        extern "C" fn touch(_: u64, _: u32, stamp: u64, action: u64) -> bool {
            (stamp, action) == (17, 0)
        }
        let paint = Paint::default();
        paint.screen.store(12, Ordering::Release);
        let base = Route::Managed {
            app: 41,
            screen: 12,
            landscape: false,
            ticket: 0,
        };
        assert_eq!(paint.direct(base).ticket(), 0);
        assert!(!paint.app_action(base, 4));
        paint.extra.set(extras).unwrap();
        paint.touch.set(touch).unwrap();
        let first = paint.direct(base);
        assert_eq!(first.ticket(), 15);
        assert!(!paint.app_action(Route::Layer, 4));
        assert!(!paint.app_action(first, 0));
        assert!(paint.app_action(first, 4));
        GENERATION.store(23, Ordering::Relaxed);
        assert!(!paint.app_action(first, 4));
        let next = paint.direct(base);
        assert_ne!(first, next);
        assert!(paint.app_action(next, 4));
        paint.stamp.store(17, Ordering::Release);
        let tagged = paint.direct(base);
        assert!(!paint.app_action(next, 4));
        assert!(paint.app_action(tagged, 4));
        paint.stamp.store(18, Ordering::Release);
        assert!(!paint.app_action(tagged, 4));
        assert_eq!(paint.direct(base), Route::Protected);
        paint.clear();
        assert!(!paint.app_action(next, 4));
    }

    #[test]
    fn direct_input_is_scoped_to_one_visible_layout() {
        extern "C" fn touch(screen: u64, app: u32, stamp: u64, action: u64) -> bool {
            (screen, app, stamp) == (22, 3, 5) && matches!(action, 0 | 6)
        }
        let capture = Capture {
            latest: Arc::new(LatestRgba::new()),
            visible: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            paint: Paint::default(),
        };
        let picture = vec![17; RGBA_BYTES];
        let frame = |stamp| {
            // SAFETY: both the capture and the picture live for the call.
            unsafe {
                touch_frame(
                    std::ptr::from_ref(&capture) as usize,
                    22,
                    picture.as_ptr(),
                    picture.len(),
                    stamp,
                    touch,
                )
            }
        };
        let base = Route::Managed {
            app: 3,
            screen: 22,
            ticket: 0,
            landscape: false,
        };
        let now = std::time::Instant::now();
        let active = Some(DIRECT | 5);
        let paint = &capture.paint;
        assert_eq!(paint.direct(base), base);
        capture.latest.update_display(active, 60, now);
        frame(5);
        let route = paint.direct(base);
        assert_eq!(
            route,
            Route::Direct {
                app: 3,
                screen: 22,
                stamp: 5,
                ticket: 0,
                landscape: false,
            }
        );
        assert_eq!(route.managed(), 0);
        let rotated = paint.direct(Route::Managed {
            app: 3,
            screen: 22,
            ticket: 0,
            landscape: true,
        });
        assert_ne!(rotated, route);
        assert!(rotated.landscape() && !route.landscape());
        assert_eq!(route.guard_overlay(true), Route::Protected);
        assert_eq!(paint.direct(Route::Native), Route::Protected);
        assert_eq!(
            paint.direct(Route::Managed {
                app: 4,
                screen: 22,
                ticket: 0,
                landscape: false
            }),
            Route::Protected
        );
        assert!(paint.send(22, 3, 5, 6));
        assert!(!paint.send(22, 3, 5, 7));
        assert!(!paint.press_needs_click(22, 3, 0, 0x0d));
        frame(7);
        assert!(!paint.send(22, 3, 5, 6));
        assert_eq!(paint.direct(base), Route::Protected);
        frame(u64::MAX);
        assert_eq!(paint.direct(base), Route::Protected);
        capture.latest.update_display(active, 60, now);
        let mut pixels = vec![0; RGBA_BYTES];
        assert!(
            capture
                .latest
                .take_into(&mut pixels, std::time::Duration::ZERO)
                .is_some()
        );
        assert_eq!(pixels, picture);
        paint.clear();
        assert_eq!(paint.direct(base), base);
        assert!(!paint.send(22, 3, 5, 6));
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
    fn known_target_releases_a_new_page_without_a_second_title_tick() {
        use std::time::{Duration, Instant};
        let latest = Arc::new(LatestRgba::new());
        let watcher = |route, screen| Target {
            route,
            display: Display {
                id: 36,
                generation: 7,
                width: 2,
                height: 4,
                readable: true,
            },
            latest: latest.clone(),
            screen: AtomicU64::new(screen),
        };
        let mut pixels = vec![0; RGBA_BYTES];
        let tick = Instant::now() - Duration::from_secs(1);
        let first = watcher(1, 0);
        latest.update_display(Some(7), 60, tick);
        first.frame(10, &[1; 32]);
        // A new GPU image still needs the normal attachment check.
        assert!(latest.take_into(&mut pixels, Duration::ZERO).is_none());
        latest.update_display(Some(7), 60, tick);
        latest.take_into(&mut pixels, Duration::ZERO).unwrap();

        latest.route.store(2, Ordering::Release);
        let next = watcher(2, 10);
        first.frame(10, &[9; 32]);
        assert!(latest.take_into(&mut pixels, Duration::ZERO).is_none());
        next.frame(10, &[2; 32]);
        let (_, stamp) = latest.take_into(&mut pixels, Duration::ZERO).unwrap();
        assert_eq!(stamp.route, 2);
        assert!(pixels.iter().all(|v| *v == 2));
        assert!(latest.current(stamp));

        next.frame(10, &[3; 32]);
        assert!(latest.take_into(&mut pixels, Duration::ZERO).is_none());
        // An ambiguous image must also invalidate a JPEG already being encoded.
        next.frame(20, &[4; 32]);
        assert!(!latest.current(stamp));
        latest.update_display(Some(7), 60, Instant::now() + Duration::from_secs(1));
        assert!(latest.take_into(&mut pixels, Duration::ZERO).is_none());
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
