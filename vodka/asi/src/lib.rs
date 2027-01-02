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
#[path = "../../../pengvin/ifruit-companion/src/forward_video.rs"]
mod forward_video;
#[path = "../../../pengvin/ifruit-companion/src/forward_video_enc.rs"]
mod forward_video_enc;
#[cfg(feature = "gallery")]
mod gallery;
#[path = "../../standalone/host.rs"]
mod ifruit_host;
#[path = "../../standalone/view.rs"]
mod ifruit_view;
#[path = "../../../pengvin/ifruit-companion/src/input_queue.rs"]
mod input_queue;
#[path = "../../../pengvin/ifruit-companion/src/mod_manifest.rs"]
mod mod_manifest;
#[path = "../../../pengvin/ifruit-companion/src/phone_touch.rs"]
mod phone_touch;
#[path = "../../../pengvin/ifruit-companion/src/server.rs"]
mod server;
#[path = "../../../pengvin/ifruit-companion/src/story_call_audio.rs"]
mod story_call_audio;
#[path = "../../../pengvin/ifruit-companion/src/ws.rs"]
mod ws;
include!(concat!(env!("OUT_DIR"), "/runtime_mod.rs"));
mod android_tile;
mod canvas_input;
mod display;
mod exit;
mod pacing;
mod phone_companion;
#[path = "../../../pengvin/ifruit-companion/src/phone_kit.rs"]
mod phone_kit;
mod stream_jpeg;
mod title;
const WIDTH: u32 = 512;
const HEIGHT: u32 = 1024;
const MAX_SCAN_CHUNK: usize = 1024 * 1024;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static IMAGE_SIZE: AtomicUsize = AtomicUsize::new(0);

// Retail 1.0.2.1 prologues for bounded unique PE .text fallback matching.
const KNOWN_SIGNATURES: &[(usize, &[u8])] = &[
    (
        0x020b_9640,
        &[
            0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0xc6, 0x81, 0xed, 0x00, 0x00, 0x00, 0x00,
        ],
    ),
    (
        0x043f_71a0,
        &[
            0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xd0,
        ],
    ),
];

/// Returns the byte offset of `needle` inside `haystack` iff it appears exactly once.
fn find_unique_pattern(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len() + 1;
    let mut found = None;
    let mut i = 0;
    while i < limit {
        let Some(rel) = haystack[i..limit].iter().position(|&b| b == first) else {
            break;
        };
        let pos = i + rel;
        if &haystack[pos..pos + needle.len()] == needle {
            if found.is_some() {
                return None;
            }
            found = Some(pos);
        }
        i = pos + 1;
    }
    found
}

/// Parses the DOS + PE32+ section table in memory to find `.text` strictly inside `image_size`.
fn pe_text_range(base: usize, image_size: usize) -> Option<(usize, usize)> {
    if base == 0 || image_size < 0x1000 {
        return None;
    }
    let mut dos = [0u8; 0x40];
    if !ifruit_host::Memory.read(base, &mut dos) || &dos[0..2] != b"MZ" {
        return None;
    }
    let pe_off = u32::from_le_bytes(dos[0x3c..0x40].try_into().ok()?) as usize;
    if pe_off.checked_add(0x18)? > image_size {
        return None;
    }
    let mut hdr = [0u8; 0x18];
    if !ifruit_host::Memory.read(base + pe_off, &mut hdr) || &hdr[0..4] != b"PE\0\0" {
        return None;
    }
    let sections = u16::from_le_bytes(hdr[6..8].try_into().ok()?) as usize;
    let opt_size = u16::from_le_bytes(hdr[20..22].try_into().ok()?) as usize;
    let table_off = pe_off.checked_add(0x18)?.checked_add(opt_size)?;
    let table_bytes = sections.checked_mul(40)?;
    if sections == 0 || sections > 96 || table_off.checked_add(table_bytes)? > image_size {
        return None;
    }
    let mut table = vec![0u8; table_bytes];
    if !ifruit_host::Memory.read(base + table_off, &mut table) {
        return None;
    }
    for sec in table.as_chunks::<40>().0 {
        let name = &sec[0..8];
        if name == b".text\0\0\0" {
            let vsize = u32::from_le_bytes(sec[8..12].try_into().ok()?) as usize;
            let vaddr = u32::from_le_bytes(sec[12..16].try_into().ok()?) as usize;
            let raw_size = u32::from_le_bytes(sec[16..20].try_into().ok()?) as usize;
            let size = if vsize == 0 { raw_size } else { vsize };
            if size == 0 || vaddr.checked_add(size)? > image_size {
                return None;
            }
            return Some((base + vaddr, size));
        }
    }
    None
}

/// Scans `.text` in bounded overlapping chunks and returns an address iff `sig` matches once.
fn scan_text_unique(base: usize, image_size: usize, sig: &[u8]) -> Option<usize> {
    if sig.len() < 12 {
        return None;
    }
    let (start, total_len) = pe_text_range(base, image_size)?;
    let overlap = sig.len() - 1;
    let mut buf = vec![0u8; MAX_SCAN_CHUNK];
    let mut unique_addr = None;
    let mut offset = 0usize;
    while offset < total_len {
        let remaining = total_len - offset;
        let len = remaining.min(MAX_SCAN_CHUNK);
        if !ifruit_host::Memory.read(start + offset, &mut buf[..len]) {
            return None;
        }
        if let Some(hit) = find_unique_pattern(&buf[..len], sig) {
            let addr = start + offset + hit;
            if unique_addr.is_some_and(|prev| prev != addr) {
                return None;
            }
            unique_addr = Some(addr);
        }
        if offset + len >= total_len {
            break;
        }
        offset += len - overlap;
    }
    unique_addr
}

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
    sig: &[u8],
    entry: usize,
    original: &AtomicUsize,
) -> Result<(), ()> {
    let mut bytes = vec![0; expected.len()];
    let mut target = at;
    let matched = ifruit_host::Memory.read(at, &mut bytes) && bytes == expected;
    if !matched {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let size = IMAGE_SIZE.load(Ordering::Acquire);
        let rva = at.wrapping_sub(base);
        let fallback = if sig.len() >= 12 {
            Some(sig)
        } else if expected.len() >= 12 {
            Some(expected)
        } else {
            KNOWN_SIGNATURES
                .iter()
                .find(|(known_rva, _)| *known_rva == rva)
                .map(|(_, pat)| *pat)
        };
        let Some(pattern) = fallback else {
            log(&format!(
                "Hook unavailable at +0x{rva:x}, expected prefix {expected:02x?}"
            ));
            return Err(());
        };
        let Some(found) = scan_text_unique(base, size, pattern) else {
            log(&format!(
                "Hook unavailable at +0x{rva:x} (unique .text scan failed)"
            ));
            return Err(());
        };
        if !ifruit_host::Memory.read(found, &mut bytes) || bytes != expected {
            log(&format!(
                "Hook signature match failed prefix verification at +0x{:x}",
                found.wrapping_sub(base)
            ));
            return Err(());
        }
        log(&format!(
            "Hook resolved via unique .text signature at +0x{:x}",
            found.wrapping_sub(base)
        ));
        target = found;
    }
    let mut trampoline = 0;
    if !unsafe { stage_hook(target, entry, &mut trampoline) } {
        log(&format!(
            "Hook staging failed, expected prefix {expected:02x?}"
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
extern "C" fn companion_start(base: usize, image_size: usize) -> bool {
    IMAGE_BASE.store(base, Ordering::Release);
    IMAGE_SIZE.store(image_size, Ordering::Release);
    if !title::init(base) {
        log("Unsupported control layout");
        return false;
    }
    match ifruit::start_for_verified_title(base) {
        Ok(Some(s)) => {
            if story_call_audio::install_vodka(base)
                && let Some(bridge) = ifruit::INSTANCE.get()
            {
                story_call_audio::spawn_forwarder(std::sync::Arc::clone(bridge));
            }
            *SESSION.lock().unwrap() = Some(s);
            #[cfg(all(windows, feature = "gallery"))]
            if gallery::configure_wallpaper() {
                log("Phone Wallpaper using Vodka title storage");
            }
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
extern "C" fn companion_phone_events(enabled: bool) {
    if let Some(bridge) = ifruit::INSTANCE.get() {
        bridge.set_phone_events(enabled);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn companion_phone_event(
    name: *const u8,
    len: usize,
    data: *const u8,
    size: usize,
) {
    if name.is_null()
        || data.is_null()
        || !(1..=64).contains(&len)
        || !(1..=server::notice::MAX_EVENT).contains(&size)
    {
        return;
    }
    if let Some(bridge) = ifruit::INSTANCE.get() {
        // SAFETY: VISE lends these two byte views until this synchronous
        // callback returns. Parsing retains only a bounded, sanitized banner.
        let topic = unsafe { std::slice::from_raw_parts(name, len) };
        let payload = unsafe { std::slice::from_raw_parts(data, size) };
        if topic == server::phone_alert::READY.as_bytes() {
            bridge.alerts.heartbeat(payload, Instant::now());
            return;
        }
        if topic == b"ifruit:kit_host_v1" {
            phone_kit::send(payload);
            return;
        }
        if let Some(channel) = canvas_input::Channel::from_topic(topic) {
            if let Ok(page) = serde_json::from_slice::<canvas_input::Page>(payload) {
                phone_companion::canvas_page(bridge, channel, page);
            }
            return;
        }
        if let Some(event) = display::signal(topic, payload) {
            if bridge.has_viewer()
                && bridge.visible.load(Ordering::Acquire)
                && !bridge.camera_active.load(Ordering::Acquire)
                && (event != display::Signal::Folder || !bridge.app_screen.load(Ordering::Acquire))
            {
                phone_companion::canvas_event(event);
            }
            return;
        }
        if matches!(
            topic,
            b"Palmshift.Inventory9.command"
                | b"vise-phone-folder:ask"
                | b"drug_menu"
                | b"drug_menu_open"
        ) {
            return;
        }
        bridge.phone_event(
            topic,
            payload,
            Instant::now(),
            ifruit::WAKE.awaiting_first_open(),
        );
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn companion_kit_message(out: *mut u8, cap: usize) -> usize {
    let Some(body) = phone_kit::receive() else {
        return 0;
    };
    if out.is_null() || body.len() > cap {
        return 0;
    }
    // SAFETY: plugin.cpp lends the output buffer for this call only.
    unsafe { std::ptr::copy_nonoverlapping(body.as_ptr(), out, body.len()) };
    body.len()
}

#[unsafe(no_mangle)]
extern "C" fn companion_stop() {
    story_call_audio::stop();
    if let Some(bridge) = ifruit::INSTANCE.get() {
        bridge.story_call.fail_open();
    }
    android_tile::stop();
    SESSION.lock().unwrap().take();
    phone_companion::stop();
}
#[repr(C)]
pub struct State {
    key: u32,
    x: f32,
    y: f32,
    phone_alert: u32,
}
// Called once per VISE tick with a writable stack buffer. Consume the
// pending tap before returning to C++ so no lock spans event dispatch.
#[unsafe(no_mangle)]
unsafe extern "C" fn companion_take_call(out: *mut u8, capacity: usize) -> usize {
    let Some(data) = ifruit::INSTANCE.get().and_then(|b| b.take_call_input()) else {
        return 0;
    };
    if out.is_null() || data.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), out, data.len()) };
    data.len()
}

// The script owns input only while the matching canvas is actually visible.
fn canvas_ready(bridge: &server::Bridge, route: u32) -> bool {
    bridge.app_screen.load(Ordering::Acquire)
        && bridge.ready.load(Ordering::Acquire)
        && bridge.window_focused.load(Ordering::Acquire)
        && bridge.visible.load(Ordering::Acquire)
        && !bridge.camera_active.load(Ordering::Acquire)
        && !bridge.cell_cam_active.load(Ordering::Acquire)
        && !bridge.stow_active.load(Ordering::Acquire)
        && !bridge.stopping.load(Ordering::Acquire)
        && bridge.has_viewer()
        && phone_companion::capture_route(false) == route
        && bridge.picture_current(route) == Some(true)
}

// Called synchronously from the VISE tick with a writable C++ stack buffer.
#[unsafe(no_mangle)]
unsafe extern "C" fn companion_take_canvas(
    out: *mut u8,
    capacity: usize,
    channel: *mut u8,
) -> usize {
    let Some(bridge) = ifruit::INSTANCE.get() else {
        return 0;
    };
    if channel.is_null() || out.is_null() || !bridge.app_screen.load(Ordering::Acquire) {
        return 0;
    }
    let route = phone_companion::capture_route(false);
    let (action, target) = {
        let mut input = canvas_input::INPUT.lock().unwrap();
        let Some(action) = input.take(route, mono_ms()) else {
            return 0;
        };
        (action, input.channel)
    };
    unsafe { *channel = target as u8 };
    if !canvas_ready(bridge, route) {
        return 0;
    }
    let Ok(data) = serde_json::to_vec(&action) else {
        return 0;
    };
    if data.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), out, data.len()) };
    data.len()
}

fn suspect_wake_allowed(invoke: &impl Fn(u64, &[u64]) -> Option<[u64; 2]>) -> bool {
    let Some(ped) = invoke(0x6471_f11f_f69d_8a77, &[]) else {
        return false;
    }; // PLAYER_PED_ID
    ped != [0, 0]
        && invoke(0xc8fc_a87a_cd4a_3fa2, &ped) // _CAN_PED_USE_MOBILE_PHONE
            .is_some_and(|result| result[0] as u8 != 0)
        && invoke(0x6f13_1168_4178_a291, &[ped[0], ped[1], 9, 0]) // enter the phone grid
            .is_some_and(|result| result[0] as u8 != 0)
}

#[unsafe(no_mangle)]
extern "C" fn companion_tick(menu: bool, suspect_native: bool) -> State {
    let draws = unsafe { rendering() };
    let (sample, bindings) = title::sample(menu || !draws);
    let phone = phone_companion::is_phone_visible();
    let play = sample && (phone || unsafe { gameplay_visible() });
    PLAY.store(play, Ordering::Relaxed);
    let focused = !menu && ifruit::focused();
    let private = android_tile::tick(play && focused && !title::camera());
    let invoke = |hash, args: &[u64]| {
        let mut out = [0; 2];
        // SAFETY: synchronous VISE tick and a fixed two-cell return buffer.
        unsafe { companion_read_native(hash, args.as_ptr(), args.len(), out.as_mut_ptr()) }
            .then_some(out)
    };
    if let Some(bridge) = ifruit::INSTANCE.get() {
        if bridge.has_viewer() && bridge.pointer_down() {
            phone_companion::portrait_activity();
        }
        phone_touch::observer::sample(bridge, play && !private, focused, false, &invoke);
    }
    let direct_wake =
        suspect_native && play && focused && !private && !phone && suspect_wake_allowed(&invoke);
    if suspect_native {
        ifruit::WAKE.publish_direct(direct_wake);
    } else {
        ifruit::WAKE.publish(bindings);
    }
    // An unfocused poll releases every held key and retires pending wake,
    // aim and stow requests. It must run even while Android owns the screen.
    let mut input = ifruit::poll_with_native_call(focused && !private, play && !private, || {
        phone_touch::observer::mobile_state(&invoke)
            .is_some_and(phone_touch::observer::game_call_state)
    });
    if suspect_native {
        static WAKING: AtomicBool = AtomicBool::new(false);
        if input.key != 0x26 {
            WAKING.store(false, Ordering::Relaxed);
        } else if !phone || WAKING.load(Ordering::Relaxed) {
            WAKING.store(true, Ordering::Relaxed);
            input.key = 0;
            if direct_wake {
                // Suspect's controller need not bind D-pad Up to the phone.
                // Keep the entire wake pulse off the gamepad, including once
                // the handset appears and Up would move within its grid.
                invoke(
                    0x045c_4fa1_175d_a798,
                    &[0, 0x4cf8_71d0, u64::from(1.0_f32.to_bits())],
                );
            }
        }
    }
    let eligible = ifruit::INSTANCE.get().filter(|bridge| {
        focused
            && play
            && !private
            && bridge.visible.load(Ordering::Acquire)
            && bridge.window_focused.load(Ordering::Acquire)
            && bridge.ready.load(Ordering::Acquire)
            && !bridge.stow_active.load(Ordering::Acquire)
            && !bridge.camera_active.load(Ordering::Acquire)
            && bridge.has_viewer()
    });
    let (folder, returning) =
        eligible.map_or((0, false), |bridge| phone_companion::folder_route(bridge));
    let app = eligible.is_some_and(|bridge| bridge.app_screen.load(Ordering::Acquire));
    // SAFETY: script tick only. Passing zero cancels any pending release.
    let back = unsafe { folder_input(folder, returning, app, input.key) };
    if back || input.key != 0 {
        phone_companion::portrait_activity();
    }
    let story_key = if focused && !private {
        ifruit::INSTANCE.get().and_then(|bridge| {
            let mobile = phone_touch::observer::last_mobile_state();
            bridge.story_call.poll_key_level(
                bridge.events.call_snapshot(Instant::now()),
                mobile,
                Instant::now(),
            )
        })
    } else {
        None
    };
    let final_key = if let Some(k) = story_key {
        k
    } else if back {
        0x1b
    } else {
        input.key
    };
    State {
        key: final_key.into(),
        x: input.aim[0],
        y: input.aim[1],
        phone_alert: u32::from(ifruit::INSTANCE.get().is_some_and(|bridge| {
            bridge.alert_tick(
                play && focused && !private && !title::camera(),
                Instant::now(),
            )
        })),
    }
}

#[cfg(test)]
mod scan_tests {
    use super::find_unique_pattern;

    #[test]
    fn unique_pattern_requires_exactly_one_match() {
        let hay = [0x90, 0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x90];
        assert_eq!(find_unique_pattern(&hay, &[0x56, 0x57, 0x48]), Some(1));
        assert_eq!(find_unique_pattern(&hay, &[0xaa, 0xbb]), None);
        assert_eq!(find_unique_pattern(&hay, &[0x90]), None);
    }
}

unsafe extern "C" {
    fn folder_input(route: u32, returning: bool, app: bool, input: u8) -> bool;
    fn companion_read_native(hash: u64, args: *const u64, n: usize, result: *mut u64) -> bool;
}
