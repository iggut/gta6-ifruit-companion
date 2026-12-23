// SPDX-License-Identifier: GPL-3.0-or-later
//! Pre-boot third-person hooks for the retail title build.
use std::sync::atomic::{AtomicUsize, Ordering};
use crate::server::Bridge;

static VIEW_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ITEM_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

pub fn install(base: usize, bridge: &Bridge) {
    let view = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28];
    let item = [0x41, 0x56, 0x56, 0x57, 0x55];
    // SAFETY: the caller matched the title's exact build hash before startup.
    let (view, item) = unsafe {
        (larp_loader::detour(base + 0x020b_9640, &view, &[], view_after as *const () as usize, &VIEW_ORIGINAL),
         larp_loader::detour(base + 0x043f_71a0, &item, &[], item_after as *const () as usize, &ITEM_ORIGINAL))
    };
    bridge.third_person_hooked.store(view.is_ok() && item.is_ok(), Ordering::Release);
    if let Err(error) = view { tracing::warn!(?error, "iFruit third-person view hook unavailable"); }
    if let Err(error) = item { tracing::warn!(?error, "iFruit handheld camera hook unavailable"); }
}

type Original = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> u64;

unsafe extern "system" fn view_after(ctx: usize, b: usize, c: usize, d: usize,
    e: usize, f: usize, g: usize, h: usize) -> u64 {
    // SAFETY: larp-loader publishes the trampoline before redirecting this exact entry.
    let original: Original = unsafe { std::mem::transmute(VIEW_ORIGINAL.load(Ordering::Acquire)) };
    let result = unsafe { original(ctx, b, c, d, e, f, g, h) };
    if ctx != 0 && crate::ifruit::suppress_third_person() && unsafe { *((ctx + 0xed) as *const u8) } == 1 {
        // SAFETY: ctx is the live ViewContext just updated by the original function.
        unsafe {
            *((ctx + 0xd6) as *mut u8) = 0;
            ((ctx + 0xa4) as *mut i32).write_unaligned(-1);
            *((ctx + 0xed) as *mut u8) = 0;
        }
    }
    result
}

unsafe extern "system" fn item_after(ctx: usize, b: usize, c: usize, d: usize,
    e: usize, f: usize, g: usize, h: usize) -> u64 {
    // SAFETY: larp-loader publishes the trampoline before redirecting this exact entry.
    let original: Original = unsafe { std::mem::transmute(ITEM_ORIGINAL.load(Ordering::Acquire)) };
    let result = unsafe { original(ctx, b, c, d, e, f, g, h) };
    if ctx != 0 && result as u8 != 0 && larp_gpu::phone_companion::is_phone_visible()
        && crate::ifruit::suppress_third_person()
        && unsafe { *((ctx + 0x18) as *const u8) == 1 || *((ctx + 0x1a) as *const u8) == 1 }
    {
        return 0;
    }
    result
}
