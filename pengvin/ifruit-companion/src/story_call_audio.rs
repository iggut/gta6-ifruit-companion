// SPDX-License-Identifier: GPL-3.0-or-later
//! Retail GTA VI 1.0.2.1 per-voice story phone call audio isolation and desktop mute.
//!
//! Hooks `MIX_ALL_SENDS` (`base + 0x4dcc8f0`), which is untouched by PengVIn's
//! haptics/pad-speaker patches, Vodka's HLE, and VISE. Each call processes one
//! active `audMixerVoice` for one 256-sample RAGE mixer tick (5.333 ms @ 48 kHz).
//!
//! Safety invariant: fail open. Unrelated game audio passes through untouched on
//! every call, and claimed call/ringtone voices immediately pass through to PC
//! speakers whenever `CALL_ROUTING_ACTIVE` / `RING_MUTE_ACTIVE` is false.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// Retail 1.0.2.1 (PE timestamp 0x6af7_83d4) verified offsets.
pub(crate) const MIX_ALL_SENDS_RVA: usize = 0x04dc_c8f0;
pub(crate) const MIX_ALL_SENDS_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xc8,
    0x00, 0x00, 0x00,
];

const MIXER_DEV_PTR_RVA: usize = 0x0a92_4088;
const MIXER_DEV_TICK_OFF: usize = 0x1548;

const VOICE_TABLE_COUNT_RVA: usize = 0x09af_2a00;
const VOICE_ID_OFF: usize = 0x05f8;
const SCRIPTED_CONV_MGR_RVA: usize = 0x0ab7_39c0;
const CONV_MGR_LIST_OFF: usize = 0x0a58;
const CONV_MGR_COUNT_OFF: usize = 0x0b78;
const CONV_ID_OFF: usize = 0x0188;
const CONV_STATE_OFF: usize = 0x019c;
const CONV_FLAGS_OFF: usize = 0x0218;
const CONV_LINES_PTR_OFF: usize = 0x0028;
const CONV_LINE_COUNT_OFF: usize = 0x0030;
const CONV_CUR_LINE_OFF: usize = 0x01e4;
const CONV_LINE_STRIDE: usize = 0xe0;
const LINE_SUB_COUNT_OFF: usize = 0x0090;
const LINE_SUB_STRIDE: usize = 0x48;
const SLOT_SPEECH_OFF: usize = 0x0018;
const SPEECH_STATE_OFF: usize = 0x0214;
// A line slot owns a speech request. Its playback object, not the
// request itself, holds the tagged sound reference at the same offset.
const SPEECH_PLAYBACK_OFF: usize = 0x1c8;
const PLAYBACK_SOUND_OFF: usize = 0x1c8;
const PLAYBACK_VTABLE_RVA: usize = 0x0631_efb0;
const SIMPLE_VTABLE_RVA: usize = 0x065f_7e20;

const SOUND_POOL_PTR_RVA: usize = 0x0ab7_3aa0;
const SOUND_STRIDE_RVA: usize = 0x0ab7_3a88;
const SOUND_BUCKET_STRIDE: usize = 0x8ad0;
const SOUND_BUCKET_TAGS_OFF: usize = 0x6208;
const SOUND_BUCKET_ALT_TAGS_OFF: usize = 0x7608;
const SOUND_BUCKET_DATA_OFF: usize = 0x8ab8;
const SOUND_CHILD_OFF: usize = 0x00b4;
const SOUND_CHILD_BUCKET_OFF: usize = 0x007e;
const SIMPLE_SOUND_VOICE_OFF: usize = 0x021c;

const SOUNDBANK_TABLE_RVA: usize = 0x0aa4_e820;
const SOUNDBANK_ENTRY_STRIDE: usize = 0xa0;
const SOUNDBANK_REF_OFF: usize = 0x28;
const SOUNDBANK_MAX_ID: u32 = 0x64;

/// 256 mono samples at 48 kHz = 5.333 ms RAGE mixer tick.
pub(crate) const MIX_SAMPLES: usize = 256;
/// 480 mono PCM16 samples at 24 kHz = 20 ms companion audio packet.
pub(crate) const PACKET_SAMPLES: usize = 480;
pub(crate) const PACKET_HEADER_LEN: usize = 12;
pub(crate) const PACKET_LEN: usize = PACKET_HEADER_LEN + PACKET_SAMPLES * 2;
pub(crate) const PACKET_MAGIC: &[u8; 4] = b"IFCA";
pub(crate) const FLAG_HAS_SPEECH: u16 = 1;

const MAX_VOICES: usize = 2048;
const BITSET_WORDS: usize = MAX_VOICES / 64;
const RING_SLOTS: usize = 8;
const SPEECH_PEAK_THRESHOLD: i16 = 180;

#[repr(align(64))]
struct AlignedBlock([f32; MIX_SAMPLES]);
static SILENT_256: AlignedBlock = AlignedBlock([0.0; MIX_SAMPLES]);

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static HOOK_READY: AtomicBool = AtomicBool::new(false);
static CALL_ROUTING_ACTIVE: AtomicBool = AtomicBool::new(false);
static RING_MUTE_ACTIVE: AtomicBool = AtomicBool::new(false);
static ACTIVE_CALL_ID: AtomicU32 = AtomicU32::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_SEEN_TICK: AtomicU32 = AtomicU32::new(0);
static TRACE_ENABLED: AtomicBool = AtomicBool::new(false);

static CALL_VOICES: [AtomicU64; BITSET_WORDS] = [const { AtomicU64::new(0) }; BITSET_WORDS];
static RING_MUTE_VOICES: [AtomicU64; BITSET_WORDS] = [const { AtomicU64::new(0) }; BITSET_WORDS];

// Telemetry counters (safe for diagnostics and live verification).
pub(crate) static MUTED_CALL_TICKS: AtomicU64 = AtomicU64::new(0);
pub(crate) static MUTED_RING_TICKS: AtomicU64 = AtomicU64::new(0);
pub(crate) static CAPTURED_PACKETS: AtomicU64 = AtomicU64::new(0);
pub(crate) static SPEECH_PACKETS: AtomicU64 = AtomicU64::new(0);
pub(crate) static FAILOPEN_COUNT: AtomicU64 = AtomicU64::new(0);
pub(crate) static DROPPED_PACKETS: AtomicU64 = AtomicU64::new(0);
pub(crate) static LAST_PEAK_ABS: AtomicU32 = AtomicU32::new(0);

type MixAllSendsFn = unsafe extern "win64" fn(*mut u8, *const f32, u8);

#[derive(Clone, Copy)]
struct AudioPacket {
    bytes: [u8; PACKET_LEN],
    generation: u64,
}

// One producer (serialized by MIXER_BUSY) and one consumer (forwarder).
// Neither control nor shutdown moves the cursors. A lease generation
// invalidates any queued audio when a receiver changes, even mid-call.
struct PacketRing {
    slots: [std::cell::UnsafeCell<AudioPacket>; RING_SLOTS],
    write: AtomicUsize,
    read: AtomicUsize,
}

// SAFETY: Each slot is accessed only by the producer before publication,
// then by the consumer until it releases the slot via the read cursor.
unsafe impl Sync for PacketRing {}

impl PacketRing {
    const fn new() -> Self {
        Self {
            slots: [const {
                std::cell::UnsafeCell::new(AudioPacket {
                    bytes: [0; PACKET_LEN],
                    generation: 0,
                })
            }; RING_SLOTS],
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    fn full(&self) -> bool {
        self.write
            .load(Ordering::Relaxed)
            .wrapping_sub(self.read.load(Ordering::Acquire))
            >= RING_SLOTS
    }

    fn push(&self, packet: &[u8; PACKET_LEN], generation: u64) -> bool {
        if self.full() {
            return false;
        }
        let w = self.write.load(Ordering::Relaxed);
        // SAFETY: only the producer can write an unoccupied slot.
        unsafe {
            self.slots[w % RING_SLOTS].get().write(AudioPacket {
                bytes: *packet,
                generation,
            })
        };
        self.write.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    fn pop(&self) -> Option<AudioPacket> {
        let r = self.read.load(Ordering::Relaxed);
        if r == self.write.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: the producer published the slot and cannot reuse it until read advances.
        let out = unsafe { self.slots[r % RING_SLOTS].get().read() };
        self.read.store(r.wrapping_add(1), Ordering::Release);
        Some(out)
    }
}

static PACKET_RING: PacketRing = PacketRing::new();

/// Single-threaded accumulator accessed ONLY on the RAGE mixer thread inside `mix_all_sends_hook`.
struct MixerAccum {
    has_tick: bool,
    last_tick: u32,
    generation: u64,
    call_id: u32,
    acc48: [f32; MIX_SAMPLES],
    ds24: [i16; PACKET_SAMPLES],
    ds_pos: usize,
    seq: u16,
}

impl MixerAccum {
    const fn new() -> Self {
        Self {
            has_tick: false,
            last_tick: 0,
            generation: 0,
            call_id: 0,
            acc48: [0.0; MIX_SAMPLES],
            ds24: [0; PACKET_SAMPLES],
            ds_pos: 0,
            seq: 0,
        }
    }

    fn reset(&mut self, call_id: u32) {
        self.has_tick = false;
        self.call_id = call_id;
        self.acc48 = [0.0; MIX_SAMPLES];
        self.ds_pos = 0;
        self.seq = 0;
    }

    fn add_voice(&mut self, pcm256: &[f32; MIX_SAMPLES], gain: f32) {
        let g = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            1.0
        };
        for (dst, &s) in self.acc48.iter_mut().zip(pcm256.iter()) {
            let v = if s.is_finite() { s * g } else { 0.0 };
            *dst += v;
        }
    }

    fn on_tick(
        &mut self,
        tick: u32,
        call_id: u32,
        emit: &mut impl FnMut(&[u8; PACKET_LEN], bool, u16),
    ) {
        if self.call_id != call_id {
            self.reset(call_id);
        }
        if !self.has_tick {
            self.has_tick = true;
            self.last_tick = tick;
            return;
        }
        if tick != self.last_tick {
            // Catch up silent gaps between dialogue lines (bounded to 4 ticks)
            // so the receiver gets continuous 20 ms frames without underruns.
            let elapsed = tick.wrapping_sub(self.last_tick).clamp(1, 4);
            for _ in 0..elapsed {
                self.flush_tick_always(call_id, emit);
            }
            self.last_tick = tick;
        }
    }

    fn flush_tick_always(
        &mut self,
        call_id: u32,
        emit: &mut impl FnMut(&[u8; PACKET_LEN], bool, u16),
    ) {
        if self.call_id != call_id {
            self.reset(call_id);
            return;
        }
        for pair in self.acc48.as_chunks::<2>().0 {
            let avg = (pair[0] + pair[1]) * 0.5;
            let scaled = (avg * 32767.0).clamp(-32768.0, 32767.0) as i16;
            self.ds24[self.ds_pos] = scaled;
            self.ds_pos += 1;
            if self.ds_pos == PACKET_SAMPLES {
                let mut peak = 0u16;
                for &s in &self.ds24 {
                    peak = peak.max(s.unsigned_abs());
                }
                let has_speech = peak >= SPEECH_PEAK_THRESHOLD as u16;
                let mut pkt = [0u8; PACKET_LEN];
                pkt[0..4].copy_from_slice(PACKET_MAGIC);
                pkt[4..8].copy_from_slice(&self.call_id.to_le_bytes());
                pkt[8..10].copy_from_slice(&self.seq.to_le_bytes());
                let flags = if has_speech { FLAG_HAS_SPEECH } else { 0 };
                pkt[10..12].copy_from_slice(&flags.to_le_bytes());
                for (i, &s) in self.ds24.iter().enumerate() {
                    let off = PACKET_HEADER_LEN + i * 2;
                    pkt[off..off + 2].copy_from_slice(&s.to_le_bytes());
                }
                self.seq = self.seq.wrapping_add(1);
                self.ds_pos = 0;
                emit(&pkt, has_speech, peak);
            }
        }
        self.acc48 = [0.0; MIX_SAMPLES];
    }
}

static mut MIX_ACCUM: MixerAccum = MixerAccum::new();
static MIXER_BUSY: AtomicBool = AtomicBool::new(false);

fn bitset_contains(set: &[AtomicU64; BITSET_WORDS], voice_id: u16) -> bool {
    let idx = voice_id as usize;
    if idx >= MAX_VOICES {
        return false;
    }
    (set[idx / 64].load(Ordering::Relaxed) & (1u64 << (idx % 64))) != 0
}

pub(crate) fn bitset_replace(set: &[AtomicU64; BITSET_WORDS], ids: &[u16]) {
    let mut words = [0u64; BITSET_WORDS];
    for &id in ids {
        let idx = id as usize;
        if idx < MAX_VOICES {
            words[idx / 64] |= 1u64 << (idx % 64);
        }
    }
    for (dst, val) in set.iter().zip(words) {
        dst.store(val, Ordering::Release);
    }
}

pub(crate) fn bitset_clear(set: &[AtomicU64; BITSET_WORDS]) {
    for word in set {
        word.store(0, Ordering::Release);
    }
}

fn read_mixer_tick(base: usize) -> Option<u32> {
    if base == 0 {
        return None;
    }
    unsafe {
        let dev = std::ptr::read_unaligned((base + MIXER_DEV_PTR_RVA) as *const usize);
        if dev < 0x10000 || (dev >> 47) != 0 {
            return None;
        }
        Some(std::ptr::read_unaligned(
            (dev + MIXER_DEV_TICK_OFF) as *const u32,
        ))
    }
}

/// Hook entry for `MIX_ALL_SENDS` (`base + 0x4dcc8f0`).
/// Always passes unrelated audio through untouched and fails open immediately
/// when routing flags are cleared.
#[unsafe(no_mangle)]
unsafe extern "win64" fn ifruit_mix_all_sends(voice: *mut u8, pcm256: *const f32, flag: u8) {
    let orig_addr = ORIGINAL.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    let original: MixAllSendsFn = unsafe { std::mem::transmute(orig_addr) };
    if voice.is_null() || pcm256.is_null() {
        unsafe { original(voice, pcm256, flag) };
        return;
    }
    let routing = CALL_ROUTING_ACTIVE.load(Ordering::Acquire);
    let ring_mute = RING_MUTE_ACTIVE.load(Ordering::Acquire);
    if !routing && !ring_mute {
        unsafe { original(voice, pcm256, flag) };
        return;
    }
    let voice_id = unsafe { std::ptr::read_unaligned(voice.add(VOICE_ID_OFF).cast::<u16>()) };
    let call_id = ACTIVE_CALL_ID.load(Ordering::Acquire);
    let base = TITLE_BASE.load(Ordering::Acquire);
    // Advance the mixer tick even on unrelated voices while routing so silent
    // gaps between dialogue lines still emit continuous 20 ms packets.
    let generation = GENERATION.load(Ordering::Acquire);
    let cur_tick = if routing && call_id != 0 {
        read_mixer_tick(base)
    } else {
        None
    };
    let mut captured = false;
    let is_call_voice =
        routing && generation != 0 && call_id != 0 && bitset_contains(&CALL_VOICES, voice_id);
    if let Some(tick) = cur_tick {
        let tick_changed = tick != LAST_SEEN_TICK.load(Ordering::Relaxed);
        if (is_call_voice || tick_changed)
            && MIXER_BUSY
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
        {
            if tick_changed {
                LAST_SEEN_TICK.store(tick, Ordering::Relaxed);
            }
            unsafe {
                let accum = &mut *std::ptr::addr_of_mut!(MIX_ACCUM);
                if accum.generation != generation {
                    accum.reset(call_id);
                    accum.generation = generation;
                }
                accum.on_tick(tick, call_id, &mut |pkt, speech, peak| {
                    if PACKET_RING.push(pkt, generation) {
                        CAPTURED_PACKETS.fetch_add(1, Ordering::Relaxed);
                        if speech {
                            SPEECH_PACKETS.fetch_add(1, Ordering::Relaxed);
                        }
                        LAST_PEAK_ABS.store(u32::from(peak), Ordering::Relaxed);
                    } else {
                        DROPPED_PACKETS.fetch_add(1, Ordering::Relaxed);
                    }
                });
                if is_call_voice
                    && !PACKET_RING.full()
                    && GENERATION.load(Ordering::Acquire) == generation
                {
                    let mut samples = [0.0f32; MIX_SAMPLES];
                    std::ptr::copy_nonoverlapping(pcm256, samples.as_mut_ptr(), MIX_SAMPLES);
                    // This is pre-matrix dialogue. Keep headroom for overlapping lines.
                    accum.add_voice(&samples, 0.7);
                    captured = true;
                }
            }
            MIXER_BUSY.store(false, Ordering::Release);
        }
    }
    if captured {
        MUTED_CALL_TICKS.fetch_add(1, Ordering::Relaxed);
        unsafe { original(voice, SILENT_256.0.as_ptr(), flag) };
        return;
    }
    if ring_mute && bitset_contains(&RING_MUTE_VOICES, voice_id) {
        MUTED_RING_TICKS.fetch_add(1, Ordering::Relaxed);
        unsafe { original(voice, SILENT_256.0.as_ptr(), flag) };
        return;
    }
    // Unrelated audio passes straight through untouched.
    unsafe { original(voice, pcm256, flag) };
}

pub(crate) fn hook_ready() -> bool {
    HOOK_READY.load(Ordering::Acquire)
}

pub(crate) fn set_call_routing(active: bool, call_id: u32, generation: u64) {
    if active && call_id != 0 && generation != 0 && hook_ready() {
        ACTIVE_CALL_ID.store(call_id, Ordering::Release);
        GENERATION.store(generation, Ordering::Release);
        CALL_ROUTING_ACTIVE.store(true, Ordering::Release);
    } else {
        if CALL_ROUTING_ACTIVE.swap(false, Ordering::AcqRel) {
            FAILOPEN_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        GENERATION.store(0, Ordering::Release);
        ACTIVE_CALL_ID.store(0, Ordering::Release);
    }
}

pub(crate) fn set_ring_mute(active: bool) {
    RING_MUTE_ACTIVE.store(active && hook_ready(), Ordering::Release);
}

pub(crate) fn stop() {
    HOOK_READY.store(false, Ordering::Release);
    set_call_routing(false, 0, 0);
    set_ring_mute(false);
    bitset_clear(&CALL_VOICES);
    bitset_clear(&RING_MUTE_VOICES);
    if let Some(thread) = FORWARDER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = thread.join();
    }
}

pub(crate) fn trace_enabled() -> bool {
    TRACE_ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn init_trace() {
    TRACE_ENABLED.store(
        std::env::var_os("IFRUIT_TRACE_CALL_AUDIO").is_some_and(|v| v == "1"),
        Ordering::Relaxed,
    );
}

#[cfg(unix)]
static DETOUR_HANDLE: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

#[cfg(unix)]
pub(crate) fn install_pengvin(host: pengvin_mod::Host) -> bool {
    use pengvin_mod::detours::{DetourDesc, HOOK_OK};
    init_trace();
    let base = host.title_base();
    if host.title_timestamp() != 0x6af7_83d4
        || base == 0
        || MIX_ALL_SENDS_RVA + MIX_ALL_SENDS_PROLOGUE.len() > host.title_image_size() as usize
    {
        return false;
    }
    let desc = DetourDesc {
        size: DetourDesc::SIZE_V1_6,
        flags: 0,
        target: base + MIX_ALL_SENDS_RVA,
        expected: MIX_ALL_SENDS_PROLOGUE.as_ptr(),
        expected_len: MIX_ALL_SENDS_PROLOGUE.len(),
        detour: ifruit_mix_all_sends as *const () as usize,
        out_original: ORIGINAL.as_ptr(),
    };
    let api = &host.raw().detours;
    let mut handle = 0u64;
    let status = unsafe { (api.install)(api.ctx, &desc, &mut handle) };
    if status != HOOK_OK {
        host.log(
            pengvin_mod::LogLevel::Warn,
            &format!("iFruit Companion: story call audio hook unavailable ({status})"),
        );
        return false;
    }
    TITLE_BASE.store(base, Ordering::Release);
    HOOK_READY.store(true, Ordering::Release);
    *DETOUR_HANDLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    host.log(
        pengvin_mod::LogLevel::Info,
        "iFruit Companion: story call audio hook installed at +0x4dcc8f0",
    );
    true
}

#[cfg(unix)]
pub(crate) fn remove_pengvin(host: pengvin_mod::Host) {
    stop();
    HOOK_READY.store(false, Ordering::Release);
    if let Some(handle) = DETOUR_HANDLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let api = &host.raw().detours;
        unsafe { (api.remove)(api.ctx, handle) };
    }
}

#[cfg(all(windows, not(feature = "standalone")))]
pub(crate) fn install_vodka(base: usize) -> bool {
    init_trace();
    // The ASI entry point validates the title timestamp and image size.
    // Require the exact mixer RVA too, since the data offsets are fixed.
    let mut prefix = [0u8; MIX_ALL_SENDS_PROLOGUE.len()];
    if base == 0
        || !crate::ifruit_host::Memory.read(base + MIX_ALL_SENDS_RVA, &mut prefix)
        || prefix != MIX_ALL_SENDS_PROLOGUE
    {
        return false;
    }
    let ok = unsafe {
        crate::detour(
            base + MIX_ALL_SENDS_RVA,
            &MIX_ALL_SENDS_PROLOGUE,
            &MIX_ALL_SENDS_PROLOGUE,
            ifruit_mix_all_sends as *const () as usize,
            &ORIGINAL,
        )
        .is_ok()
    };
    if ok {
        TITLE_BASE.store(base, Ordering::Release);
        HOOK_READY.store(true, Ordering::Release);
        crate::log("iFruit Companion: story call audio hook installed at +0x4dcc8f0");
    } else {
        crate::log("iFruit Companion: story call audio hook unavailable at +0x4dcc8f0");
    }
    ok
}

// Read-only memory walker utilities (pure & testable with synthetic readers).

fn read_u8(read: &impl Fn(usize, &mut [u8]) -> bool, addr: usize) -> Option<u8> {
    let mut b = [0u8; 1];
    read(addr, &mut b).then_some(b[0])
}
fn read_u16(read: &impl Fn(usize, &mut [u8]) -> bool, addr: usize) -> Option<u16> {
    let mut b = [0u8; 2];
    read(addr, &mut b).then_some(u16::from_le_bytes(b))
}
fn read_u32(read: &impl Fn(usize, &mut [u8]) -> bool, addr: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    read(addr, &mut b).then_some(u32::from_le_bytes(b))
}
fn read_i32(read: &impl Fn(usize, &mut [u8]) -> bool, addr: usize) -> Option<i32> {
    let mut b = [0u8; 4];
    read(addr, &mut b).then_some(i32::from_le_bytes(b))
}
fn read_ptr(read: &impl Fn(usize, &mut [u8]) -> bool, addr: usize) -> Option<usize> {
    let mut b = [0u8; 8];
    if !read(addr, &mut b) {
        return None;
    }
    let p = usize::from_le_bytes(b);
    (p >= 0x10000 && (p >> 47) == 0).then_some(p)
}

fn push_unique_voice(out: &mut Vec<u16>, id: u16, voice_limit: u32) {
    if id != u16::MAX
        && (u32::from(id) < voice_limit)
        && (id as usize) < MAX_VOICES
        && !out.contains(&id)
        && out.len() < 32
    {
        out.push(id);
    }
}

/// Resolves an 8-byte `audSoundRef` (verified at RVA `0x4da31b0`).
pub(crate) fn resolve_sound_ref(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    base: usize,
    ref_addr: usize,
) -> Option<usize> {
    let b6 = read_u8(read, ref_addr.checked_add(6)?)?;
    let bucket = (b6 & 0x0f) as usize;
    if bucket == 0x0f {
        return None;
    }
    let alt = (b6 & 0x10) != 0;
    let slot = (read_u16(read, ref_addr.checked_add(4)?)? & 0x7ff) as usize;
    let tag = read_u32(read, ref_addr)?;
    if slot == 0x7ff || tag == 0 {
        return None;
    }
    let pool = read_ptr(read, base.checked_add(SOUND_POOL_PTR_RVA)?)?;
    let bucket_base = pool.checked_add(bucket.checked_mul(SOUND_BUCKET_STRIDE)?)?;
    let tags_off = if alt {
        SOUND_BUCKET_ALT_TAGS_OFF
    } else {
        SOUND_BUCKET_TAGS_OFF
    };
    let live_tag = read_u32(read, bucket_base.checked_add(tags_off + slot * 4)?)?;
    if live_tag != tag {
        return None;
    }
    let stride = read_u32(read, base.checked_add(SOUND_STRIDE_RVA)?)? as usize;
    if stride == 0 || stride > 0x1000 {
        return None;
    }
    let data = read_ptr(read, bucket_base.checked_add(SOUND_BUCKET_DATA_OFF)?)?;
    data.checked_add(slot.checked_mul(stride)?)
}

/// Walks wrapper sounds via child slot (`+0xb4`, bucket `+0x7e`, verified at `0x4f1eb70`)
/// and extracts the leaf `audSimpleSound` `voice_id` (`+0x21c`).
pub(crate) fn sound_to_voice_id(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    base: usize,
    mut sound: usize,
    voice_limit: u32,
) -> Option<u16> {
    let pool = read_ptr(read, base.checked_add(SOUND_POOL_PTR_RVA)?)?;
    let stride = read_u32(read, base.checked_add(SOUND_STRIDE_RVA)?)? as usize;
    if stride == 0 || stride > 0x1000 {
        return None;
    }
    for _ in 0..8 {
        let child = read_u16(read, sound.checked_add(SOUND_CHILD_OFF)?)?;
        if child == u16::MAX {
            if read_ptr(read, sound)? != base.checked_add(SIMPLE_VTABLE_RVA)? {
                return None;
            }
            let voice = read_u16(read, sound.checked_add(SIMPLE_SOUND_VOICE_OFF)?)?;
            return (voice != u16::MAX && u32::from(voice) < voice_limit).then_some(voice);
        }
        let child_idx = child as usize;
        if child_idx >= 0x7ff {
            return None;
        }
        let bucket = read_u8(read, sound.checked_add(SOUND_CHILD_BUCKET_OFF)?)? as usize;
        if bucket >= 0x0f {
            return None;
        }
        let bucket_base = pool.checked_add(bucket.checked_mul(SOUND_BUCKET_STRIDE)?)?;
        let data = read_ptr(read, bucket_base.checked_add(SOUND_BUCKET_DATA_OFF)?)?;
        sound = data.checked_add(child_idx.checked_mul(stride)?)?;
    }
    None
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ConvSummary {
    pub conv_id: u32,
    pub state: u32,
    pub flags: u8,
    pub cur_line: u32,
    pub line_count: u16,
    pub voices: Vec<u16>,
}

fn conv_is_active(state: u32, flags: u8) -> bool {
    if state == 7 && (flags & 0x10) != 0 {
        return false;
    }
    if state == 6 {
        return true;
    }
    if state == 7 && (flags & 0x08) != 0 {
        return true;
    }
    state < 6 && (flags & 0x18) == 0x08
}

pub(crate) fn scan_active_conversations(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    base: usize,
) -> Vec<ConvSummary> {
    let mut out = Vec::new();
    let Some(mgr) = base
        .checked_add(SCRIPTED_CONV_MGR_RVA)
        .and_then(|a| read_ptr(read, a))
    else {
        return out;
    };
    let voice_limit = base
        .checked_add(VOICE_TABLE_COUNT_RVA)
        .and_then(|a| read_u32(read, a))
        .unwrap_or(MAX_VOICES as u32)
        .min(MAX_VOICES as u32);
    let Some(count) = read_i32(read, mgr + CONV_MGR_COUNT_OFF) else {
        return out;
    };
    let count = count.clamp(0, 64) as usize;
    for i in 0..count {
        let Some(conv) = read_ptr(read, mgr + CONV_MGR_LIST_OFF + i * 8) else {
            continue;
        };
        let Some(conv_id) = read_u32(read, conv + CONV_ID_OFF) else {
            continue;
        };
        let Some(state) = read_u32(read, conv + CONV_STATE_OFF) else {
            continue;
        };
        let flags = read_u8(read, conv + CONV_FLAGS_OFF).unwrap_or(0);
        if state == 8 || state == 9 || !conv_is_active(state, flags) {
            continue;
        }
        let line_count = read_u16(read, conv + CONV_LINE_COUNT_OFF).unwrap_or(0);
        let cur_line = read_u32(read, conv + CONV_CUR_LINE_OFF).unwrap_or(0);
        let mut voices = Vec::new();
        if line_count > 0
            && line_count <= 256
            && let Some(lines_ptr) = read_ptr(read, conv + CONV_LINES_PTR_OFF)
        {
            let start = cur_line.saturating_sub(1);
            let end = cur_line.saturating_add(1).min(u32::from(line_count) - 1);
            for line_idx in start..=end {
                let line = lines_ptr + (line_idx as usize) * CONV_LINE_STRIDE;
                let sub_count = read_i32(read, line + LINE_SUB_COUNT_OFF)
                    .unwrap_or(0)
                    .clamp(0, 4) as usize;
                for s in 0..sub_count {
                    let slot = line + s * LINE_SUB_STRIDE;
                    let Some(speech) = read_ptr(read, slot + SLOT_SPEECH_OFF) else {
                        continue;
                    };
                    if read_u32(read, speech + SPEECH_STATE_OFF) == Some(6) {
                        continue;
                    }
                    if let Some(playback) = read_ptr(read, speech + SPEECH_PLAYBACK_OFF)
                        && read_ptr(read, playback) == Some(base + PLAYBACK_VTABLE_RVA)
                        && let Some(snd) =
                            resolve_sound_ref(read, base, playback + PLAYBACK_SOUND_OFF)
                        && let Some(vid) = sound_to_voice_id(read, base, snd, voice_limit)
                    {
                        push_unique_voice(&mut voices, vid, voice_limit);
                    }
                }
            }
        }
        out.push(ConvSummary {
            conv_id,
            state,
            flags,
            cur_line,
            line_count,
            voices,
        });
    }
    out
}

pub(crate) fn ringtone_voice_id(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    base: usize,
    sound_id: u32,
) -> Option<u16> {
    if sound_id >= SOUNDBANK_MAX_ID {
        return None;
    }
    let voice_limit = base
        .checked_add(VOICE_TABLE_COUNT_RVA)
        .and_then(|a| read_u32(read, a))
        .unwrap_or(MAX_VOICES as u32)
        .min(MAX_VOICES as u32);
    let entry = base
        .checked_add(SOUNDBANK_TABLE_RVA)?
        .checked_add((sound_id as usize).checked_mul(SOUNDBANK_ENTRY_STRIDE)?)?;
    // Streamed rings use a managed sound handle. The inline reference
    // stays empty for these (title stop dispatch at +0x196dce0).
    let reference = if read_u32(read, entry + 0x8c)? == 1 {
        let handle = read_u32(read, entry + 0x94)?;
        if handle == u32::MAX {
            return None;
        }
        let bank = base.checked_add(0x0aae_c160)?;
        let slot = (0..21).find(|i| read_u32(read, bank + 0x3e64 + i * 0x260) == Some(handle))?;
        bank + 0x3e38 + slot * 0x260
    } else {
        entry.checked_add(SOUNDBANK_REF_OFF)?
    };
    let sound = resolve_sound_ref(read, base, reference)?;
    sound_to_voice_id(read, base, sound, voice_limit)
}

#[derive(Default)]
pub(crate) struct VoiceTracker {
    ambient_baseline: Vec<u32>,
    claimed_conv_id: Option<u32>,
    last_trace: String,
    last_trace_at: Option<Instant>,
}

impl VoiceTracker {
    fn select<'a>(&mut self, convs: &'a [ConvSummary]) -> Option<&'a ConvSummary> {
        let mut candidates = convs.iter().filter(|c| {
            c.state == 6
                && c.flags & 0x0e == 0x0e
                && c.conv_id != 0
                && !self.ambient_baseline.contains(&c.conv_id)
        });
        let c = candidates.next()?;
        if candidates.next().is_some() || self.claimed_conv_id.is_some_and(|id| id != c.conv_id) {
            return None;
        }
        self.claimed_conv_id = Some(c.conv_id);
        Some(c)
    }

    /// Updates `CALL_VOICES` and `RING_MUTE_VOICES` from read-only game state.
    pub(crate) fn update(
        &mut self,
        read: &impl Fn(usize, &mut [u8]) -> bool,
        base: usize,
        ring_sound_id: Option<u32>,
        mobile_state: Option<i32>,
        story_call_connected: bool,
        log: &impl Fn(&str),
    ) {
        if base == 0 {
            return;
        }
        // Ringtone mute set.
        if let Some(id) = ring_sound_id {
            if let Some(vid) = ringtone_voice_id(read, base, id) {
                bitset_replace(&RING_MUTE_VOICES, &[vid]);
                if trace_enabled() {
                    let msg = format!("iFruit call-audio ring sound_id={id} -> voice_id={vid}");
                    if msg != self.last_trace {
                        log(&msg);
                        self.last_trace = msg;
                    }
                }
            } else {
                bitset_clear(&RING_MUTE_VOICES);
                if trace_enabled() {
                    let ref_addr = base
                        .wrapping_add(SOUNDBANK_TABLE_RVA)
                        .wrapping_add((id as usize).wrapping_mul(SOUNDBANK_ENTRY_STRIDE))
                        .wrapping_add(SOUNDBANK_REF_OFF);
                    let mut raw_ref = [0u8; 8];
                    let ok = id < SOUNDBANK_MAX_ID && read(ref_addr, &mut raw_ref);
                    let resolved = if ok {
                        resolve_sound_ref(read, base, ref_addr)
                    } else {
                        None
                    };
                    let msg = format!(
                        "iFruit call-audio ring MISS sound_id={id} ok={ok} ref={raw_ref:02x?} resolved={resolved:?}"
                    );
                    if msg != self.last_trace {
                        log(&msg);
                        self.last_trace = msg;
                    }
                }
            }
        } else {
            bitset_clear(&RING_MUTE_VOICES);
        }

        let convs = scan_active_conversations(read, base);
        let in_call = story_call_connected && mobile_state == Some(4);
        if !in_call {
            self.claimed_conv_id = None;
            if mobile_state != Some(15) {
                self.ambient_baseline = convs.iter().map(|c| c.conv_id).collect();
            }
            bitset_clear(&CALL_VOICES);
            if trace_enabled() && (mobile_state == Some(15) || ring_sound_id.is_some()) {
                let now = Instant::now();
                if self
                    .last_trace_at
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(500))
                {
                    self.last_trace_at = Some(now);
                    let summary: Vec<String> = convs
                        .iter()
                        .map(|c| {
                            format!(
                                "id={:x} st={} fl={:x} line={}/{} v={:?}",
                                c.conv_id, c.state, c.flags, c.cur_line, c.line_count, c.voices
                            )
                        })
                        .collect();
                    log(&format!(
                        "iFruit call-audio ring-trace state={mobile_state:?} ring_id={ring_sound_id:?} base={:?} convs=[{}] mute_call={} mute_ring={} pkts={} speech={} peak={}",
                        self.ambient_baseline
                            .iter()
                            .map(|v| format!("{v:x}"))
                            .collect::<Vec<_>>(),
                        summary.join("; "),
                        MUTED_CALL_TICKS.load(Ordering::Relaxed),
                        MUTED_RING_TICKS.load(Ordering::Relaxed),
                        CAPTURED_PACKETS.load(Ordering::Relaxed),
                        SPEECH_PACKETS.load(Ordering::Relaxed),
                        LAST_PEAK_ABS.load(Ordering::Relaxed),
                    ));
                }
            }
            return;
        }

        // Only bind one new phone conversation. Keep the identity until
        // the call ends, even across gaps with no active speech objects.
        let chosen = self.select(&convs);
        if let Some(c) = chosen {
            bitset_replace(&CALL_VOICES, &c.voices);
        } else {
            bitset_clear(&CALL_VOICES);
        }

        if trace_enabled() {
            let now = Instant::now();
            if self
                .last_trace_at
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(500))
            {
                self.last_trace_at = Some(now);
                let chosen_id = chosen.map(|c| c.conv_id).unwrap_or(0);
                let summary: Vec<String> = convs
                    .iter()
                    .map(|c| {
                        format!(
                            "id={:x} st={} fl={:x} line={}/{} v={:?}",
                            c.conv_id, c.state, c.flags, c.cur_line, c.line_count, c.voices
                        )
                    })
                    .collect();
                log(&format!(
                    "iFruit call-audio trace state={mobile_state:?} chosen={chosen_id:x} base={:?} convs=[{}] mute_call={} mute_ring={} pkts={} speech={} peak={}",
                    self.ambient_baseline
                        .iter()
                        .map(|v| format!("{v:x}"))
                        .collect::<Vec<_>>(),
                    summary.join("; "),
                    MUTED_CALL_TICKS.load(Ordering::Relaxed),
                    MUTED_RING_TICKS.load(Ordering::Relaxed),
                    CAPTURED_PACKETS.load(Ordering::Relaxed),
                    SPEECH_PACKETS.load(Ordering::Relaxed),
                    LAST_PEAK_ABS.load(Ordering::Relaxed),
                ));
            }
        }
    }
}

static TRACKER: OnceLock<Mutex<VoiceTracker>> = OnceLock::new();

pub(crate) fn refresh_voices(
    read: &impl Fn(usize, &mut [u8]) -> bool,
    base: usize,
    ring_sound_id: Option<u32>,
    mobile_state: Option<i32>,
    story_call_connected: bool,
    log: &impl Fn(&str),
) {
    let tracker = TRACKER.get_or_init(Default::default);
    if let Ok(mut guard) = tracker.try_lock() {
        guard.update(
            read,
            base,
            ring_sound_id,
            mobile_state,
            story_call_connected,
            log,
        );
    }
}

static FORWARDER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn spawn_forwarder(bridge: Arc<crate::server::Bridge>) {
    let mut guard = FORWARDER.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return;
    }
    *guard = std::thread::Builder::new()
        .name("ifruit-call-audio".into())
        .spawn(move || {
            while hook_ready() && !bridge.stopping.load(Ordering::Relaxed) {
                while let Some(pkt) = PACKET_RING.pop() {
                    if GENERATION.load(Ordering::Acquire) == pkt.generation {
                        bridge.forward_story_call_audio(
                            Arc::from(pkt.bytes.as_slice()),
                            pkt.generation,
                        );
                    }
                }
                let delay = if CALL_ROUTING_ACTIVE.load(Ordering::Acquire) {
                    4
                } else {
                    20
                };
                std::thread::sleep(Duration::from_millis(delay));
            }
        })
        .ok();
    if guard.is_none() {
        HOOK_READY.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulator_downsamples_and_flags_speech() {
        let mut acc = MixerAccum::new();
        let mut packets = Vec::new();
        let loud = [0.4; MIX_SAMPLES];
        // 4 ticks * 128 samples@24k = 512 samples -> 1 full 480-sample packet + 32 buffered.
        for tick in 1u32..=4 {
            acc.on_tick(tick, 42, &mut |pkt, speech, peak| {
                packets.push((*pkt, speech, peak));
            });
            acc.add_voice(&loud, 1.0);
        }
        acc.on_tick(5, 42, &mut |pkt, speech, peak| {
            packets.push((*pkt, speech, peak));
        });
        assert_eq!(packets.len(), 1);
        let (pkt, speech, peak) = &packets[0];
        assert_eq!(&pkt[0..4], PACKET_MAGIC);
        assert_eq!(u32::from_le_bytes(pkt[4..8].try_into().unwrap()), 42);
        assert_eq!(u16::from_le_bytes(pkt[8..10].try_into().unwrap()), 0);
        assert_eq!(
            u16::from_le_bytes(pkt[10..12].try_into().unwrap()),
            FLAG_HAS_SPEECH
        );
        assert!(*speech);
        assert!(*peak > 12000 && *peak < 14000);
        let s0 = i16::from_le_bytes(pkt[12..14].try_into().unwrap());
        assert!(s0 > 12000);
    }

    #[test]
    fn accumulator_clamps_saturation_and_marks_silence() {
        let mut acc = MixerAccum::new();
        let mut packets = Vec::new();
        let quiet = [0.001f32; MIX_SAMPLES];
        for tick in 1u32..=5 {
            acc.on_tick(tick, 7, &mut |pkt, speech, _| {
                packets.push((*pkt, speech));
            });
            acc.add_voice(&quiet, 1.0);
        }
        assert_eq!(packets.len(), 1);
        assert!(!packets[0].1);
        assert_eq!(
            u16::from_le_bytes(packets[0].0[10..12].try_into().unwrap()),
            0
        );

        let mut hot = [2.0f32; MIX_SAMPLES];
        hot[0] = f32::NAN;
        acc.reset(8);
        for tick in 10u32..=14 {
            acc.on_tick(tick, 8, &mut |pkt, speech, _| {
                packets.push((*pkt, speech));
            });
            acc.add_voice(&hot, 2.0);
        }
        assert_eq!(packets.len(), 2);
        let s_nan = i16::from_le_bytes(packets[1].0[12..14].try_into().unwrap());
        let s_clip = i16::from_le_bytes(packets[1].0[14..16].try_into().unwrap());
        assert_eq!(s_nan, 32767); // (0 + 4.0) * 0.5 clamped to i16::MAX
        assert_eq!(s_clip, 32767);
    }

    #[test]
    fn ring_buffer_preserves_order_and_bounds_capacity() {
        let ring = PacketRing::new();
        for i in 0..RING_SLOTS {
            let mut pkt = [0u8; PACKET_LEN];
            pkt[8..10].copy_from_slice(&(i as u16).to_le_bytes());
            assert!(ring.push(&pkt, 9));
        }
        assert!(!ring.push(&[0u8; PACKET_LEN], 10));
        for i in 0..RING_SLOTS {
            let next = ring.pop().unwrap();
            assert_eq!(next.generation, 9);
            let pkt = next.bytes;
            assert_eq!(u16::from_le_bytes(pkt[8..10].try_into().unwrap()), i as u16);
        }
        assert!(ring.pop().is_none());
    }

    #[test]
    fn bitset_isolates_only_selected_voice_ids() {
        let set: [AtomicU64; BITSET_WORDS] = [const { AtomicU64::new(0) }; BITSET_WORDS];
        bitset_replace(&set, &[3, 65, 1023, u16::MAX]);
        assert!(bitset_contains(&set, 3));
        assert!(bitset_contains(&set, 65));
        assert!(bitset_contains(&set, 1023));
        assert!(!bitset_contains(&set, 4));
        assert!(!bitset_contains(&set, 0));
        bitset_clear(&set);
        assert!(!bitset_contains(&set, 3));
    }

    #[test]
    fn walker_resolves_speech_voice_and_excludes_baseline_ambient_conv() {
        use std::collections::BTreeMap;
        let base = 0x1_0000_0000usize;
        let mgr = 0x2_0000_0000usize;
        let pool = 0x2_1000_0000usize;
        let bucket_data = 0x2_1100_0000usize;
        let stride = 0x280usize;
        let mut mem: BTreeMap<usize, u8> = BTreeMap::new();
        let w_u8 = |m: &mut BTreeMap<usize, u8>, a: usize, v: u8| {
            m.insert(a, v);
        };
        let w_u16 = |m: &mut BTreeMap<usize, u8>, a: usize, v: u16| {
            for (i, &b) in v.to_le_bytes().iter().enumerate() {
                m.insert(a + i, b);
            }
        };
        let w_u32 = |m: &mut BTreeMap<usize, u8>, a: usize, v: u32| {
            for (i, &b) in v.to_le_bytes().iter().enumerate() {
                m.insert(a + i, b);
            }
        };
        let w_u64 = |m: &mut BTreeMap<usize, u8>, a: usize, v: usize| {
            for (i, &b) in v.to_le_bytes().iter().enumerate() {
                m.insert(a + i, b);
            }
        };

        w_u64(&mut mem, base + SCRIPTED_CONV_MGR_RVA, mgr);
        w_u64(&mut mem, base + SOUND_POOL_PTR_RVA, pool);
        w_u32(&mut mem, base + SOUND_STRIDE_RVA, stride as u32);
        w_u32(&mut mem, base + VOICE_TABLE_COUNT_RVA, 512);
        w_u64(&mut mem, pool + SOUND_BUCKET_DATA_OFF, bucket_data);
        // Sound slot 2 (wrapper) -> child slot 5 (simple sound with voice_id=19)
        w_u32(&mut mem, pool + SOUND_BUCKET_TAGS_OFF + 2 * 4, 0xaaaa);
        let wrapper = bucket_data + 2 * stride;
        w_u16(&mut mem, wrapper + SOUND_CHILD_OFF, 5);
        w_u8(&mut mem, wrapper + SOUND_CHILD_BUCKET_OFF, 0);
        let simple = bucket_data + 5 * stride;
        w_u64(&mut mem, simple, base + SIMPLE_VTABLE_RVA);
        w_u16(&mut mem, simple + SOUND_CHILD_OFF, u16::MAX);
        w_u16(&mut mem, simple + SIMPLE_SOUND_VOICE_OFF, 19);

        // Ambient conv 0x11 (voice 4) + Phone call conv 0x22 (voice 19).
        let conv_amb = 0x2_2000_0000usize;
        let conv_call = 0x2_2100_0000usize;
        let lines_call = 0x2_2200_0000usize;
        let speech_call = 0x2_2300_0000usize;
        w_u32(&mut mem, mgr + CONV_MGR_COUNT_OFF, 1);
        w_u64(&mut mem, mgr + CONV_MGR_LIST_OFF, conv_amb);
        w_u32(&mut mem, conv_amb + CONV_ID_OFF, 0x11);
        w_u32(&mut mem, conv_amb + CONV_STATE_OFF, 6);

        let read_mem = |m: &BTreeMap<usize, u8>, addr: usize, out: &mut [u8]| {
            for (i, dst) in out.iter_mut().enumerate() {
                *dst = *m.get(&(addr + i)).unwrap_or(&0);
            }
            true
        };

        let mut tracker = VoiceTracker::default();
        tracker.update(
            &|a, o| read_mem(&mem, a, o),
            base,
            None,
            Some(-1),
            false,
            &|_| {},
        );
        assert_eq!(tracker.ambient_baseline, vec![0x11]);

        // Now add phone call conversation 0x22 referencing wrapper sound slot 2 (tag 0xaaaa).
        w_u32(&mut mem, mgr + CONV_MGR_COUNT_OFF, 2);
        w_u64(&mut mem, mgr + CONV_MGR_LIST_OFF + 8, conv_call);
        w_u32(&mut mem, conv_call + CONV_ID_OFF, 0x22);
        w_u32(&mut mem, conv_call + CONV_STATE_OFF, 6);
        w_u8(&mut mem, conv_call + CONV_FLAGS_OFF, 0x0e);
        w_u64(&mut mem, conv_call + CONV_LINES_PTR_OFF, lines_call);
        w_u16(&mut mem, conv_call + CONV_LINE_COUNT_OFF, 2);
        w_u32(&mut mem, conv_call + CONV_CUR_LINE_OFF, 0);
        w_u32(&mut mem, lines_call + LINE_SUB_COUNT_OFF, 1);
        w_u64(&mut mem, lines_call + SLOT_SPEECH_OFF, speech_call);
        w_u32(&mut mem, speech_call + SPEECH_STATE_OFF, 1);
        let playback = 0x2_2400_0000usize;
        w_u64(&mut mem, speech_call + SPEECH_PLAYBACK_OFF, playback);
        w_u64(&mut mem, playback, base + PLAYBACK_VTABLE_RVA);
        w_u32(&mut mem, playback + PLAYBACK_SOUND_OFF, 0xaaaa);
        w_u16(&mut mem, playback + PLAYBACK_SOUND_OFF + 4, 2);
        w_u8(&mut mem, playback + PLAYBACK_SOUND_OFF + 6, 0);

        // Ringtone slot 3 -> sound slot 5 (voice 19 for test simplicity)
        w_u32(&mut mem, pool + SOUND_BUCKET_TAGS_OFF + 5 * 4, 0xbbbb);
        let entry = base + SOUNDBANK_TABLE_RVA + 3 * SOUNDBANK_ENTRY_STRIDE;
        w_u32(&mut mem, entry + SOUNDBANK_REF_OFF, 0xbbbb);
        w_u16(&mut mem, entry + SOUNDBANK_REF_OFF + 4, 5);
        w_u8(&mut mem, entry + SOUNDBANK_REF_OFF + 6, 0);

        let reader = |a: usize, o: &mut [u8]| read_mem(&mem, a, o);
        assert_eq!(ringtone_voice_id(&reader, base, 3), Some(19));
        tracker.update(&reader, base, None, Some(4), true, &|_| {});
        assert_eq!(tracker.claimed_conv_id, Some(0x22));
        assert!(bitset_contains(&CALL_VOICES, 19));
        assert!(!bitset_contains(&CALL_VOICES, 4));
        w_u32(&mut mem, entry + 0x8c, 1);
        w_u32(&mut mem, entry + 0x94, 73);
        let slot = base + 0x0aae_c160 + 2 * 0x260;
        w_u32(&mut mem, slot + 0x3e64, 73);
        w_u32(&mut mem, slot + 0x3e38, 0xbbbb);
        w_u16(&mut mem, slot + 0x3e3c, 5);
        assert_eq!(
            ringtone_voice_id(&|a, o| read_mem(&mem, a, o), base, 3),
            Some(19)
        );
        w_u32(&mut mem, slot + 0x3e64, 74);
        assert_eq!(
            ringtone_voice_id(&|a, o| read_mem(&mem, a, o), base, 3),
            None
        );
        w_u64(&mut mem, playback, 0);
        assert!(
            scan_active_conversations(&|a, o| read_mem(&mem, a, o), base)[1]
                .voices
                .is_empty()
        );
        bitset_clear(&CALL_VOICES);
    }

    #[test]
    fn exclusive_selection_never_follows_ambient_or_unrelated_lines() {
        let mut tracker = VoiceTracker {
            ambient_baseline: vec![1],
            ..Default::default()
        };
        let phone = |conv_id| ConvSummary {
            conv_id,
            state: 6,
            flags: 0xe,
            ..Default::default()
        };
        assert!(tracker.select(&[phone(1)]).is_none());
        assert!(tracker.select(&[phone(2), phone(3)]).is_none());
        assert!(
            tracker
                .select(&[ConvSummary {
                    flags: 0x8,
                    ..phone(2)
                }])
                .is_none()
        );
        assert_eq!(tracker.select(&[phone(1), phone(2)]).unwrap().conv_id, 2);
        assert!(tracker.select(&[phone(3)]).is_none());
        assert!(tracker.select(&[]).is_none());
        assert_eq!(tracker.select(&[phone(2)]).unwrap().conv_id, 2);
    }
}
