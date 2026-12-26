//! Observe phone sound starts in title scripts. Never tap or modify mixed game audio.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::cues::Cue;
use pengvin_mod::native_watch::{NativeWatchApi, NativeWatchDesc};
use pengvin_mod::{Host, LogLevel};

// PengVIn's native catalog, AUDIO::_AUDIO_SOUNDBANK_*.
const BANK_CREATE: u64 = 0x7597_4c32_670b_a685;
const BANK_CLEANUP: u64 = 0x8cef_1452_c8bf_afa2;
const SOUND_CREATE: u64 = 0xea8b_dd2e_7da9_31ba;
const SOUND_CLEANUP: u64 = 0x0640_0395_7193_92fd;
const SOUND_PLAY: u64 = 0x8ec3_ab43_b3c1_28b2;
const OPS: [u64; 5] = [
    BANK_CLEANUP,
    SOUND_CLEANUP,
    BANK_CREATE,
    SOUND_CREATE,
    SOUND_PLAY,
];

// Phone_SoundSet_Default (VISE game_ui_runtime.hpp and game_ui.cpp) and
// cellphone_ringtones / cellphone_ringtone_01..10 (VICEHUSTLING drug_ring.luau).
const PHONE: u32 = 0x028c_8633;
const RINGTONES: u32 = 0x346a_89ab;
const RINGS: [u32; 10] = [
    0x5f82_227d,
    0x1aac_98d3,
    0x40cc_e513,
    0xa850_3420,
    0x9697_90af,
    0x5596_0ea5,
    0x843a_ebee,
    0xc53d_edf7,
    0xb306_4988,
    0x2175_2790,
];

#[derive(Clone, Copy)]
struct Played {
    bank: u32,
    name: u32,
    at: Instant,
}

impl Played {
    fn cue(&self) -> Option<Cue> {
        match (self.bank, self.name) {
            (PHONE, 0x175d_347a) => Some(Cue::Message),
            (PHONE, 0xe078_da14) => Some(Cue::Ring),
            (PHONE, 0xc458_24e7) => Some(Cue::End),
            (RINGTONES, n) if RINGS.contains(&n) => Some(Cue::Ring),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Creation {
    op: u64,
    first: u32,
    second: u32,
}

thread_local! {
    // As in PengVIn's phone watches, the VM can store a return value over
    // argument zero. Copy only the two scalar cells, never a pointer.
    static CREATING: Cell<Option<Creation>> = const { Cell::new(None) };
}

const BURST: usize = 16;

#[derive(Default)]
struct Ledger {
    banks: [Option<(u32, u32)>; 8],
    sounds: [Option<(u32, u32, u32)>; 32],
    played: [Option<Played>; BURST],
}

impl Ledger {
    fn record(&mut self, op: u64, id: u32, creation: Option<Creation>) {
        if (id as i32) < 0 {
            return;
        }
        // Reuse by *any* bank/sound invalidates the old association.
        match op {
            BANK_CLEANUP | BANK_CREATE => {
                for slot in &mut self.banks {
                    if slot.is_some_and(|(b, _)| b == id) {
                        *slot = None;
                    }
                }
                for slot in &mut self.sounds {
                    if slot.is_some_and(|(_, b, _)| b == id) {
                        *slot = None;
                    }
                }
                if let Some(c) = creation
                    && matches!(c.first, PHONE | RINGTONES)
                    && let Some(slot) = self.banks.iter_mut().find(|s| s.is_none())
                {
                    *slot = Some((id, c.first));
                }
            }
            SOUND_CLEANUP | SOUND_CREATE => {
                for slot in &mut self.sounds {
                    if slot.is_some_and(|(s, _, _)| s == id) {
                        *slot = None;
                    }
                }
                if let Some(c) = creation
                    && self.banks.iter().flatten().any(|&(b, _)| b == c.first)
                    && let Some(slot) = self.sounds.iter_mut().find(|s| s.is_none())
                {
                    *slot = Some((id, c.first, c.second));
                }
            }
            SOUND_PLAY => {
                if let Some(&(_, bank, name)) = self.sounds.iter().flatten().find(|s| s.0 == id)
                    && let Some(&(_, bank)) = self.banks.iter().flatten().find(|b| b.0 == bank)
                    && let Some(slot) = self.played.iter_mut().find(|s| s.is_none())
                {
                    *slot = Some(Played {
                        bank,
                        name,
                        at: Instant::now(),
                    });
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Shared {
    ledger: Mutex<Ledger>,
    missed: AtomicBool,
}

impl Shared {
    fn take(&self) -> [Option<Played>; BURST] {
        let Ok(mut state) = self.ledger.try_lock() else {
            return [None; BURST];
        };
        std::mem::take(&mut state.played)
    }
}

unsafe extern "C" fn before(_: usize, op: u64, args: *const u64, argc: u32, _: *mut u64) -> bool {
    let _ = CREATING.try_with(|pending| {
        // A nested native or another watch skipping a call makes the
        // pairing ambiguous. Drop both instead of guessing their owner.
        if pending.take().is_none() && argc >= 2 && !args.is_null() {
            // SAFETY: the host lends argc cells until the callback returns.
            let first = unsafe { args.cast::<u32>().read_unaligned() };
            let second = unsafe { args.add(1).cast::<u32>().read_unaligned() };
            pending.set(Some(Creation { op, first, second }));
        }
    });
    false // never skip a native
}

unsafe extern "C" fn after(user: usize, op: u64, args: *const u64, argc: u32, result: *const u64) {
    if user == 0 {
        return;
    }
    // SAFETY: the owner keeps the Arc alive until every watch is removed.
    let shared = unsafe { &*(user as *const Shared) };
    let (cell, creation) = if matches!(op, BANK_CREATE | SOUND_CREATE) {
        (
            result,
            CREATING
                .try_with(Cell::take)
                .ok()
                .flatten()
                .filter(|c| c.op == op),
        )
    } else {
        (args, None)
    };
    if argc == 0 || cell.is_null() {
        shared.missed.store(true, Ordering::Release);
        return;
    }
    // SAFETY: the create natives return an i32 handle. For play and cleanup
    // we read only the first non-null argument cell, even for void calls.
    let id = unsafe { cell.cast::<u32>().read_unaligned() };
    let Ok(mut ledger) = shared.ledger.try_lock() else {
        // If cleanup was missed, do not trust any cached handles next time.
        shared.missed.store(true, Ordering::Release);
        return;
    };
    if shared.missed.swap(false, Ordering::AcqRel) {
        *ledger = Ledger::default();
    }
    ledger.record(op, id, creation);
}

pub(crate) struct PhoneAudio {
    api: NativeWatchApi,
    handles: [AtomicU64; OPS.len()],
    shared: Arc<Shared>,
    trace: Option<Host>,
}

impl PhoneAudio {
    pub(crate) fn install(host: Host) -> Self {
        let trace = std::env::var_os("IFRUIT_TRACE_PHONE_CUES").is_some_and(|v| v == "1");
        Self::listen(host.raw().native_watch, trace.then_some(host))
    }

    fn listen(api: NativeWatchApi, trace: Option<Host>) -> Self {
        let audio = Self {
            api,
            handles: [const { AtomicU64::new(0) }; OPS.len()],
            shared: Arc::default(),
            trace,
        };
        for (hash, handle) in OPS.into_iter().zip(&audio.handles) {
            let desc = NativeWatchDesc {
                size: NativeWatchDesc::SIZE_V1_6,
                hash,
                pre: if matches!(hash, BANK_CREATE | SOUND_CREATE) {
                    Some(before)
                } else {
                    None
                },
                post: Some(after),
                user: Arc::as_ptr(&audio.shared) as usize,
            };
            // SAFETY: the descriptor is copied now. The owner of the shared
            // state unregisters every callback before freeing it.
            let id = unsafe { (api.watch)(api.ctx, &desc) };
            if id == 0 {
                audio.shutdown();
                if let Some(host) = trace {
                    host.log(LogLevel::Info, "iFruit phone sound watches unavailable");
                }
                return audio;
            }
            handle.store(id, Ordering::Release);
        }
        if let Some(host) = trace {
            host.log(LogLevel::Info, "iFruit phone sound watches installed");
        }
        audio
    }

    pub(crate) fn drain(&self, mut emit: impl FnMut(Cue)) {
        // The final watch installs last and unregisters first.
        if self.handles[OPS.len() - 1].load(Ordering::Acquire) == 0 {
            return;
        }
        for played in self.shared.take().into_iter().flatten() {
            if played.at.elapsed() > Duration::from_millis(300) {
                continue;
            }
            let cue = played.cue();
            if let Some(host) = self.trace {
                let kind = if cue.is_some() { "mapped" } else { "unmapped" };
                host.log(
                    LogLevel::Info,
                    &format!(
                        "iFruit {kind} phone sound bank={:#010x} cue={:#010x}",
                        played.bank, played.name
                    ),
                );
            }
            if let Some(cue) = cue {
                emit(cue);
            }
        }
    }

    pub(crate) fn shutdown(&self) {
        for handle in self.handles.iter().rev() {
            let id = handle.swap(0, Ordering::AcqRel);
            if id != 0 {
                // SAFETY: outside callbacks, unwatch waits for in-flight calls.
                unsafe { (self.api.unwatch)(self.api.ctx, id) };
            }
        }
    }
}

impl Drop for PhoneAudio {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHIME: u32 = 0x175d_347a;

    fn play(state: &Shared, op: u64, first: u32, second: u32, result: u32) {
        let user = std::ptr::from_ref(state) as usize;
        let mut args = [first as u64, second as u64, 0];
        if matches!(op, BANK_CREATE | SOUND_CREATE) {
            let a = args.as_mut_ptr();
            // The VM may use argument zero for the return value.
            // SAFETY: both callbacks are synchronous and the cells are live.
            assert!(!unsafe { before(user, op, a, 3, a) });
            assert_eq!(args[0], first as u64);
            args[0] = result as u64;
        }
        // SAFETY: same synchronous call with the result in the first cell.
        unsafe { after(user, op, args.as_ptr(), 3, args.as_ptr()) };
    }

    #[test]
    fn require_play_and_both_phone_identifiers_even_if_result_overwrites_argument() {
        let state = Shared::default();
        play(&state, BANK_CREATE, PHONE, 0, 0);
        play(&state, SOUND_CREATE, 0, CHIME, 1);
        assert!(state.take().into_iter().flatten().next().is_none());
        play(&state, SOUND_PLAY, 1, 0, 0);
        play(&state, SOUND_CREATE, 0, 0x1234, 2);
        play(&state, SOUND_PLAY, 2, 0, 0);
        play(&state, BANK_CREATE, 77, 0, 3);
        play(&state, SOUND_CREATE, 3, CHIME, 4);
        play(&state, SOUND_PLAY, 4, 0, 0);
        let mut events = state.take().into_iter().flatten();
        assert!(matches!(events.next().unwrap().cue(), Some(Cue::Message)));
        assert!(events.all(|s| s.cue().is_none()));
        assert_eq!(state.take().into_iter().flatten().count(), 0);
    }

    #[test]
    fn untracked_reuse_and_cleanup_retire_the_old_sound() {
        for (op, id, out) in [
            (BANK_CLEANUP, 9, 0),
            (BANK_CREATE, 123, 9),
            (SOUND_CLEANUP, 8, 0),
            (SOUND_CREATE, 123, 8),
        ] {
            let state = Shared::default();
            play(&state, BANK_CREATE, RINGTONES, 0, 9);
            play(&state, SOUND_CREATE, 9, RINGS[0], 8);
            play(&state, SOUND_PLAY, 8, 0, 0);
            play(&state, op, id, 0, out);
            play(&state, SOUND_PLAY, 8, 0, 0);
            let mut events = state.take().into_iter().flatten();
            assert!(matches!(events.next().unwrap().cue(), Some(Cue::Ring)));
            assert!(events.next().is_none());
        }
    }

    #[test]
    fn missed_cleanup_and_overlapping_native_calls_fail_closed() {
        let state = Shared::default();
        let user = std::ptr::from_ref(&state) as usize;
        play(&state, BANK_CREATE, PHONE, 0, 1);
        play(&state, SOUND_CREATE, 1, CHIME, 2);
        let lock = state.ledger.lock().unwrap();
        play(&state, SOUND_CLEANUP, 2, 0, 0);
        drop(lock);
        play(&state, SOUND_PLAY, 2, 0, 0);
        let mut args = [PHONE as u64, 0];
        let a = args.as_mut_ptr();
        // SAFETY: live argument cells. A neighboring watch could skip the inner call.
        assert!(!unsafe { before(user, BANK_CREATE, a, 2, a) });
        play(&state, BANK_CREATE, 42, 0, 3);
        // SAFETY: the outer call returned, reusing the same result cell.
        unsafe { after(user, BANK_CREATE, a, 2, a) };
        play(&state, SOUND_CREATE, 3, CHIME, 4);
        play(&state, SOUND_PLAY, 4, 0, 0);
        assert_eq!(state.take().into_iter().flatten().count(), 0);
    }

    #[test]
    fn watch_refusal_rolls_back_and_shutdown_unregisters_once() {
        #[derive(Default)]
        struct Fake {
            attempts: u64,
            refuse: u64,
            removed: Vec<u64>,
        }
        unsafe extern "C" fn watch(ctx: usize, _: *const NativeWatchDesc) -> u64 {
            // SAFETY: the test keeps a private Fake alive until drop.
            let f = unsafe { &mut *(ctx as *mut Fake) };
            f.attempts += 1;
            if f.attempts == f.refuse {
                0
            } else {
                f.attempts
            }
        }
        unsafe extern "C" fn unwatch(ctx: usize, id: u64) -> bool {
            // SAFETY: same Fake, synchronous calls on this thread only.
            unsafe { &mut *(ctx as *mut Fake) }.removed.push(id);
            true
        }
        for refuse in [1, 3, 0] {
            let mut f = Fake {
                refuse,
                ..Fake::default()
            };
            let api = NativeWatchApi {
                ctx: std::ptr::from_mut(&mut f) as usize,
                watch,
                unwatch,
            };
            let audio = PhoneAudio::listen(api, None);
            if refuse != 0 {
                assert_eq!(f.removed.len() as u64, refuse - 1);
            }
            play(&audio.shared, BANK_CREATE, PHONE, 0, 5);
            play(&audio.shared, SOUND_CREATE, 5, 0xc458_24e7, 6);
            play(&audio.shared, SOUND_PLAY, 6, 0, 0);
            let mut ended = 0;
            audio.drain(|cue| {
                assert!(matches!(cue, Cue::End));
                ended += 1;
            });
            assert_eq!(ended, i32::from(refuse == 0));
            play(&audio.shared, SOUND_PLAY, 6, 0, 0);
            audio.shutdown();
            audio.drain(|_| panic!("late cue after shutdown"));
            drop(audio);
            f.removed.sort_unstable();
            let count = if refuse != 0 {
                refuse - 1
            } else {
                OPS.len() as u64
            };
            assert_eq!(f.removed, (1..=count).collect::<Vec<_>>());
        }
    }
}
