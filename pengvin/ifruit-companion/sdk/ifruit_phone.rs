//! Optional native phone surface for PengVIn on Linux. Copy this module into
//! the provider. No loader dependency, callbacks or keys. SPDX-License-Identifier: GPL-3.0-or-later
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Tap(f32, f32),
    /// Signed row count on lift. Positive moves down the list, at most five.
    Scroll(i8),
    Up,
    Down,
    Left,
    Right,
    Back,
    Accept,
    TabLeft,
    TabRight,
}

type Exchange = unsafe extern "C" fn(usize, u64, *const u8, usize, u32) -> u64;

/// Keep one non-moving instance per app or mutually exclusive group of apps.
pub struct Provider(OnceLock<Option<Exchange>>);

impl Provider {
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn receiver_for_test(exchange: Exchange) -> &'static Self {
        Box::leak(Box::new(Self(OnceLock::from(Some(exchange)))))
    }
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    /// Call every frame while displaying your own 512 x 1024 RGBA8 phone page.
    /// Use a strictly increasing nonzero revision on every change of image, controls or owner.
    pub fn show(&'static self, revision: u64, rgba: &[u8]) {
        if revision == 0 || rgba.len() != 512 * 1024 * 4 {
            self.close();
            return;
        }
        self.0.get_or_init(find_receiver);
        self.send(revision, rgba, 1);
    }

    /// Withdraw immediately on close, loss of ownership, or a hidden page.
    pub fn close(&'static self) {
        self.send(0, &[], 0);
    }

    /// Call only from the active app's input loop. Pass true when local input,
    /// focus or another UI takes precedence, to discard outstanding gestures.
    pub fn poll(&'static self, revision: u64, blocked: bool) -> Option<Action> {
        if revision == 0 {
            return None;
        }
        decode(self.send(revision, &[], if blocked { 3 } else { 2 }))
    }

    fn send(&'static self, revision: u64, rgba: &[u8], command: u32) -> u64 {
        let Some(Some(exchange)) = self.0.get() else {
            return 0;
        };
        // The receiver borrows pixels synchronously and treats the ID as opaque.
        unsafe {
            exchange(
                std::ptr::from_ref(self) as usize,
                revision,
                rgba.as_ptr(),
                rgba.len(),
                command,
            )
        }
    }
}
impl Default for Provider {
    fn default() -> Self {
        Self::new()
    }
}

fn decode(value: u64) -> Option<Action> {
    use Action::*;
    let xy = |shift: u32| ((value >> shift) as u16) as f32 / 65535.;
    Some(match value {
        v if v & 255 == 1 && v >> 40 == 0 => Tap(xy(8), xy(24)),
        2 => Up,
        3 => Down,
        4 => Left,
        5 => Right,
        6 => Back,
        7 => Accept,
        8 => TabLeft,
        9 => TabRight,
        v if (1..=5).contains(&(v >> 8)) && (v & 255) == 10 => Scroll((v >> 8) as i8),
        v if (1..=5).contains(&(v >> 8)) && (v & 255) == 11 => Scroll(-((v >> 8) as i8)),
        _ => return None,
    })
}

// PengVIn loads mods RTLD_LOCAL, often under an unlinked temporary name.
// Inspect only the loader's own list. Never open an on-disk mod or accept
// function addresses over the event bus.
#[repr(C)]
struct Image {
    base: usize,
    name: *const c_char,
}
#[link(name = "dl")]
unsafe extern "C" {
    fn dl_iterate_phdr(
        callback: unsafe extern "C" fn(*const Image, usize, *mut c_void) -> c_int,
        data: *mut c_void,
    ) -> c_int;
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

fn find_receiver() -> Option<Exchange> {
    // Read only the stable prefix of dl_phdr_info. Do the loader lookup
    // outside the callback, and reject ambiguous installs.
    unsafe extern "C" fn visit(entry: *const Image, size: usize, data: *mut c_void) -> c_int {
        if entry.is_null() || size < size_of::<Image>() {
            return 0;
        }
        let ptr = unsafe { (*entry).name };
        if ptr.is_null() {
            return 0;
        }
        let path = unsafe { CStr::from_ptr(ptr) };
        let mut parts = path.to_bytes().rsplit(|c| *c == b'/');
        let Some(name) = parts.next() else {
            return 0;
        };
        if parts.next() == Some(b"ifruit-companion".as_slice())
            && (name == b"libpengvin_ifruit_companion.so"
                || name.starts_with(b".pengvin-mod-libpengvin_ifruit_companion-"))
        {
            let out = unsafe { &mut *data.cast::<Option<std::ffi::CString>>() };
            if out.is_some() {
                *out = None;
                return 1;
            }
            *out = Some(path.to_owned());
        }
        0
    }
    let mut file: Option<std::ffi::CString> = None;
    unsafe {
        dl_iterate_phdr(visit, std::ptr::from_mut(&mut file).cast());
        let handle = dlopen(file?.as_ptr(), 2 | 4); // RTLD_NOW | RTLD_NOLOAD (Linux)
        if handle.is_null() {
            return None;
        }
        let symbol = dlsym(handle, c"ifruit_phone_v1".as_ptr());
        if symbol.is_null() {
            dlclose(handle);
            return None;
        }
        // Retain the one reference for the lifetime of the cached symbol.
        Some(std::mem::transmute::<*mut c_void, Exchange>(symbol))
    }
}
