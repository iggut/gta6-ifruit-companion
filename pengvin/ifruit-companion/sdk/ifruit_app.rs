//! Optional taps for apps registered with PengVIn's PhoneApi.
//! Copy this module into the app alongside pengvin-mod (ABI 1.9).
//! SPDX-License-Identifier: GPL-3.0-or-later
use pengvin_mod::{
    Host, Utf8,
    phone::{App, ICON_MOST, Listing, PhoneApi, PhoneApp, SCREEN_HEIGHT, SCREEN_WIDTH},
};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// The normal app callbacks still handle physical input and Back. Check the
/// layout again before acting. Coordinates are pixels in the painted image.
pub trait TouchApp: App {
    fn tap(&self, revision: u64, x: u32, y: u32);
}

type Paint = unsafe extern "C" fn(usize, u32, u64, *const u8, usize) -> bool;
type Tap = unsafe extern "C" fn(usize, u64, u32, u32);
type Bind = unsafe extern "C" fn(usize, usize, Paint);
const MAGIC: u64 = 0x4946_5441_5053_0001;

// Stock hosts copy the ordinary descriptor prefix. The helper also binds
// tagged painting once, synchronously, before returning from add.
#[repr(C)]
struct Descriptor {
    base: PhoneApp,
    magic: u64,
    tap: Option<Tap>,
    bind: Option<Bind>,
    slot: usize,
}
const _: () = assert!(size_of::<PhoneApp>() == 128 && size_of::<Descriptor>() == 160);

enum Painter {
    Stock(PhoneApi),
    Touch(usize, Paint),
}

/// Valid until this app is replaced, removed or the mod shuts down.
pub struct Registration {
    id: u32,
    painter: Painter,
}

impl Registration {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The optional renderer API is available. A client needn't be present.
    pub fn supports_tap(&self) -> bool {
        matches!(self.painter, Painter::Touch(..))
    }

    /// A fresh nonzero revision for each change of hit targets or meaning.
    /// Reuse it across animation frames with the same controls.
    pub fn paint(&self, revision: u64, rgba: &[u8]) -> bool {
        if revision == 0 || rgba.len() != (SCREEN_WIDTH * SCREEN_HEIGHT * 4) as usize {
            return false;
        }
        // SAFETY: the host copies these borrowed pixels during the call.
        // A rejected tagged paint must never fall back to an untagged paint.
        unsafe {
            match self.painter {
                Painter::Stock(api) => (api.paint)(api.ctx, self.id, rgba.as_ptr(), rgba.len()),
                Painter::Touch(ctx, paint) => {
                    paint(ctx, self.id, revision, rgba.as_ptr(), rgba.len())
                }
            }
        }
    }
}

unsafe extern "C" fn bind(slot: usize, ctx: usize, paint: Paint) {
    // SAFETY: add_to lends this slot exclusively until add returns.
    unsafe { (slot as *mut Painter).write(Painter::Touch(ctx, paint)) };
}

unsafe fn invoke<A: TouchApp, R: Default>(user: usize, call: impl FnOnce(&A) -> R) -> R {
    // SAFETY: every callback below uses the same A as Arc::into_raw in add_to.
    let app = unsafe { &*(user as *const A) };
    catch_unwind(AssertUnwindSafe(|| call(app))).unwrap_or_default()
}

unsafe extern "C" fn chosen<A: TouchApp>(user: usize) {
    unsafe { invoke::<A, _>(user, App::chosen) }
}
unsafe extern "C" fn opened<A: TouchApp>(user: usize) {
    unsafe { invoke::<A, _>(user, App::opened) }
}
unsafe extern "C" fn press<A: TouchApp>(user: usize, key: u32, again: bool) -> bool {
    unsafe { invoke::<A, _>(user, |app| app.press(key, again)) }
}
unsafe extern "C" fn wheel<A: TouchApp>(user: usize, notches: i32) {
    unsafe { invoke::<A, _>(user, |app| app.wheel(notches)) }
}
unsafe extern "C" fn closed<A: TouchApp>(user: usize, why: u32) {
    unsafe { invoke::<A, _>(user, |app| app.closed(why)) }
}
unsafe extern "C" fn rotated<A: TouchApp>(user: usize, landscape: bool) {
    unsafe { invoke::<A, _>(user, |app| app.rotated(landscape)) }
}
unsafe extern "C" fn tap<A: TouchApp>(user: usize, revision: u64, x: u32, y: u32) {
    unsafe { invoke::<A, _>(user, |app| app.tap(revision, x, y)) }
}

/// Register once, in place of phone.add. Like PengVIn's Rust wrapper, one
/// Arc is retained for the lifetime of the title on successful registration.
pub fn add<A: TouchApp>(host: Host, listing: &Listing<'_>, app: Arc<A>) -> Option<Registration> {
    add_to(host.raw().phone, listing, app)
}

fn add_to<A: TouchApp>(api: PhoneApi, listing: &Listing<'_>, app: Arc<A>) -> Option<Registration> {
    if listing.title_app != 0 || listing.flags & PhoneApp::OVERLAY != 0 {
        return None;
    }
    let (icon_width, icon_height, icon) = listing.icon.unwrap_or_default();
    if icon_width > ICON_MOST
        || icon_height > ICON_MOST
        || icon.len() != (icon_width * icon_height * 4) as usize
    {
        return None;
    }
    let mut painter = Painter::Stock(api);
    let user = Arc::into_raw(app);
    let desc = Descriptor {
        base: PhoneApp {
            size: size_of::<Descriptor>() as u32,
            flags: listing.flags,
            key: Utf8::new(listing.key),
            name: Utf8::new(listing.name),
            icon: if icon.is_empty() {
                std::ptr::null()
            } else {
                icon.as_ptr()
            },
            icon_width,
            icon_height,
            title_icon: listing.title_icon,
            title_app: 0,
            reserved: 0,
            on_chosen: Some(chosen::<A>),
            on_opened: Some(opened::<A>),
            on_press: Some(press::<A>),
            on_wheel: Some(wheel::<A>),
            on_closed: Some(closed::<A>),
            user: user as usize,
            on_rotated: Some(rotated::<A>),
        },
        magic: MAGIC,
        tap: Some(tap::<A>),
        bind: Some(bind),
        slot: std::ptr::from_mut(&mut painter) as usize,
    };
    // SAFETY: the full descriptor and its backing data live through add.
    let id = unsafe { (api.add)(api.ctx, std::ptr::from_ref(&desc).cast()) };
    if id == 0 {
        // SAFETY: a refused registration kept no callbacks.
        drop(unsafe { Arc::from_raw(user) });
        return None;
    }
    Some(Registration { id, painter })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[derive(Default)]
    struct Probe(AtomicU32);
    impl App for Probe {
        fn press(&self, key: u32, _: bool) -> bool {
            self.0.store(key, Ordering::Relaxed);
            true
        }
    }
    impl TouchApp for Probe {
        fn tap(&self, revision: u64, x: u32, y: u32) {
            if revision == 3 && (x, y) == (4, 7) {
                self.0.store(42, Ordering::Relaxed);
            }
        }
    }

    unsafe extern "C" fn stock_paint(_: usize, id: u32, _: *const u8, _: usize) -> bool {
        id == 9
    }

    unsafe extern "C" fn tagged(ctx: usize, id: u32, rev: u64, _: *const u8, _: usize) -> bool {
        ctx == 71 && id == 9 && rev == 3
    }

    unsafe extern "C" fn register(helper: usize, raw: *const PhoneApp) -> u32 {
        // SAFETY: called by add_to with this module's complete descriptor.
        let app = unsafe { &*raw };
        let Some(press) = app.on_press else { return 0 };
        if !unsafe { press(app.user, 16, false) } {
            return 0;
        }
        if helper != 0 {
            let desc = unsafe { &*raw.cast::<Descriptor>() };
            if app.size != 160 || desc.magic != MAGIC {
                return 0;
            }
            let (Some(bind), Some(tap)) = (desc.bind, desc.tap) else {
                return 0;
            };
            unsafe {
                bind(desc.slot, 71, tagged);
                tap(app.user, 3, 4, 7);
            }
        }
        // This mock never retains callbacks. Release the test registration.
        drop(unsafe { Arc::from_raw(app.user as *const Probe) });
        9
    }

    #[test]
    fn stock_and_tagged_registration_use_their_own_paint_and_callbacks() {
        let pixels = vec![0; (SCREEN_WIDTH * SCREEN_HEIGHT * 4) as usize];
        for helper in [false, true] {
            let app = Arc::new(Probe::default());
            let mut api = PhoneApi::unsupported(usize::from(helper));
            api.add = register;
            api.paint = stock_paint;
            let registration = add_to(api, &Listing::default(), app.clone()).unwrap();
            assert_eq!(registration.id(), 9);
            assert_eq!(registration.supports_tap(), helper);
            assert_eq!(app.0.load(Ordering::Relaxed), if helper { 42 } else { 16 });
            assert!(registration.paint(3, &pixels));
            assert!(!registration.paint(0, &pixels));
            assert!(!registration.paint(3, &pixels[1..]));
            // A rejected tagged paint cannot retry against stock_paint.
            assert_eq!(registration.paint(4, &pixels), !helper);
        }
    }

    #[test]
    fn refused_registration_and_unsupported_apps_leave_no_reference() {
        let app = Arc::new(Probe::default());
        let mut api = PhoneApi::unsupported(0);
        assert!(add_to(api, &Listing::default(), app.clone()).is_none());
        assert_eq!(Arc::strong_count(&app), 1);
        api.add = register;
        let overlay = Listing {
            flags: PhoneApp::OVERLAY,
            ..Default::default()
        };
        let title = Listing {
            title_app: 3,
            ..Default::default()
        };
        assert!(add_to(api, &overlay, app.clone()).is_none());
        assert!(add_to(api, &title, app.clone()).is_none());
        assert_eq!(Arc::strong_count(&app), 1);
        assert_eq!(app.0.load(Ordering::Relaxed), 0);
    }
}
