// SPDX-License-Identifier: GPL-3.0-or-later
//! Script-thread adapter between the Android display owner and VISE GameUI.
//! The game never receives a stream address, a credential or a retained Rust pointer.
#[path = "../../../pengvin/ifruit-companion/src/android_icon.rs"]
mod android_icon;
use crate::{ifruit, mono_ms, phone_companion, server::reverse};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static PRIVATE: AtomicBool = AtomicBool::new(false);
static RESUME: AtomicU64 = AtomicU64::new(0);
static OWNER: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" {
    fn android_tick(playable: bool) -> bool;
    fn android_stage(owner: u64);
}

// Keep the GPU path lock free. Also wait out gpu.cpp's 500 ms maximum
// readback age before permitting another presented-frame camera capture.
pub(super) fn capture_blocked() -> bool {
    PRIVATE.load(Ordering::Acquire) || mono_ms() < RESUME.load(Ordering::Acquire)
}

// No forward capture can be used while an Android display owns the
// phone. Bypass barrier walks, but keep submissions and fences running.
#[unsafe(no_mangle)]
extern "C" fn android_presenting() -> bool {
    OWNER.load(Ordering::Acquire) != 0
}

pub(super) fn tick(playable: bool) -> bool {
    // SAFETY: called only from the VISE script tick.
    let private = unsafe { android_tick(playable) };
    if private {
        // During the bypass use GameUI's validated phone state instead of
        // inferring visibility from forward render-target transitions.
        if android_presenting() {
            phone_companion::portrait_seen(false);
        }
        PRIVATE.store(true, Ordering::Release);
    } else if PRIVATE.load(Ordering::Acquire) {
        RESUME.store(mono_ms().saturating_add(600), Ordering::Release);
        PRIVATE.store(false, Ordering::Release);
        phone_companion::notify_select_pressed();
    }
    private
}

pub(super) fn stop() {
    // The VISE shutdown worker cannot run script natives. End any uploader
    // here as well, even if no more gameplay ticks arrive before process exit.
    let owner = OWNER.swap(0, Ordering::AcqRel);
    if owner != 0 {
        reverse::close(owner);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn android_icon(dst: *mut u8, len: usize) -> bool {
    let side = android_icon::SIDE as usize;
    if dst.is_null() || len != side * side * 4 {
        return false;
    }
    let icon = android_icon::icon();
    if icon.len() != len {
        return false;
    }
    // SAFETY: the caller supplies the writable icon array for this call.
    unsafe { dst.copy_from_nonoverlapping(icon.as_ptr(), len) };
    true
}

// At most one best-effort upload. A late worker can only sample the
// newest revision. Submission still checks for newer pixels or revocation.
fn video_ready(owner: u64) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if owner == 0 || owner != OWNER.load(Ordering::Acquire) || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    tokio::task::spawn_blocking(move || {
        // SAFETY: no borrowed pointers. C++ reserves a fenced slot and
        // android_frame validates the owner again before copying into it.
        unsafe { android_stage(owner) };
        BUSY.store(false, Ordering::Release);
    });
}

#[unsafe(no_mangle)]
extern "C" fn android_open() -> u64 {
    let _ = reverse::VIDEO_READY.set(video_ready);
    let owner = reverse::open();
    if owner != 0 {
        PRIVATE.store(true, Ordering::Release);
        OWNER.store(owner, Ordering::Release);
        crate::phone_touch::set_active(false);
        if let Some(bridge) = ifruit::INSTANCE.get() {
            let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
            bridge.retire_capture(&mut pending);
            ifruit::PORTRAIT_ROUTE.store(0, Ordering::Release);
            ifruit::VIEWFINDER_ROUTE.store(0, Ordering::Release);
            bridge.app_screen.store(false, Ordering::Release);
        }
    }
    owner
}

#[unsafe(no_mangle)]
extern "C" fn android_setup(owner: u64) {
    reverse::setup(owner);
}

#[unsafe(no_mangle)]
extern "C" fn android_close(owner: u64) {
    if owner != 0
        && OWNER
            .compare_exchange(owner, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        reverse::close(owner);
    }
}

// The script tick supplies a writable local bool. Read both values under
// the same bridge lock so a stop cannot label a video revision as idle.
#[unsafe(no_mangle)]
extern "C" fn android_draw_revision(owner: u64, idle: &mut bool) -> u64 {
    if owner == 0 || OWNER.load(Ordering::Acquire) != owner {
        return 0;
    }
    let (revision, empty) = reverse::draw_revision(owner);
    *idle = empty;
    revision
}

type Upload = unsafe extern "C" fn(*mut c_void, *const u8, usize) -> bool;

#[unsafe(no_mangle)]
unsafe extern "C" fn android_frame(
    owner: u64,
    previous: u64,
    ctx: *mut c_void,
    upload: Upload,
) -> u64 {
    if owner == 0 || OWNER.load(Ordering::Acquire) != owner || !reverse::active() {
        return 0;
    }
    let Some((sequence, rgba)) = reverse::frame(owner, previous) else {
        return previous;
    };
    // SAFETY: the C++ callback uses its own context, uploads synchronously and
    // keeps no pointer to the bytes after the VISE picture call returns.
    if sequence == 0
        || rgba.len() != 512 * 1024 * 4
        || !unsafe { upload(ctx, rgba.as_ptr(), rgba.len()) }
    {
        return 0;
    }
    sequence
}
