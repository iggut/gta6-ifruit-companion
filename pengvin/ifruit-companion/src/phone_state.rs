//! PengVIn phone availability and live UI detection on the script thread.
use super::Companion;
use pengvin_mod::Host;

#[derive(Clone, Copy)]
struct PhoneAccess {
    loading: bool,
    can_use: bool,
    task_running: bool,
}

impl PhoneAccess {
    fn ready(self) -> bool {
        !self.loading && self.can_use && !self.task_running
    }
}

/// The 1.0.2.1 phone grid has a unique Reminders prompt. Check the same
/// active label list as PengVIn's rico::keyboard_events::phone_app_grid.
/// Use checked host reads: prompts can be replaced while the UI updates.
fn reminders_prompt(host: Host) -> bool {
    const MANAGER: usize = 0x09e2_5800;
    if host.title_base() == 0 || (host.title_image_size() as usize) < MANAGER + 8 {
        return false;
    }
    let memory = host.memory();
    has_reminders(host.title_base().saturating_add(MANAGER), |at, out| {
        memory.read(at, out)
    })
}

fn has_reminders(manager_slot: usize, read: impl Fn(usize, &mut [u8]) -> bool) -> bool {
    const REMINDERS: u32 = 0x8bc2_dc0b;
    let pointer = |addr| {
        let mut bytes = [0; 8];
        let ok = read(addr, &mut bytes);
        let ptr = usize::from_le_bytes(bytes);
        (ok && (0x10000..=usize::MAX - 0xb64).contains(&ptr)).then_some(ptr)
    };
    let Some(manager) = pointer(manager_slot) else {
        return false;
    };
    let Some(list) = pointer(manager + 0x118) else {
        return false;
    };
    let mut count = [0; 2];
    if !read(manager + 0x120, &mut count) {
        return false;
    }
    (0..usize::from(u16::from_le_bytes(count)).min(64)).any(|i| {
        let mut label = [0; 4];
        pointer(list + i * 8).is_some_and(|prompt| {
            read(prompt + 0xb60, &mut label) && u32::from_le_bytes(label) == REMINDERS
        })
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PhoneStatus {
    pub(super) visible: bool,
    pub(super) interactive: bool,
    pub(super) ready: bool,
}

fn phone_status(
    active: bool,
    state: i32,
    access: Option<PhoneAccess>,
    was_visible: bool,
    grid: impl FnOnce() -> bool,
) -> PhoneStatus {
    // During a fast reopen, state can go 9 -> -1 while the live grid is
    // still on the screen. The task alone also covers a real stow, when
    // Esc would pause the game. Require positive UI evidence to restore input.
    let continuing = access.is_some_and(|a| !a.loading && a.task_running);
    let interactive = is_phone_interactive(state) || !active && continuing && grid();
    // The grid prompt itself can disappear while the UI is updating.
    // Keep an established stream alive until the game releases the task.
    let visible = is_phone_visible(active, state) || interactive || was_visible && continuing;
    PhoneStatus {
        visible,
        interactive,
        ready: visible || access.is_some_and(PhoneAccess::ready),
    }
}

/// Phone is visually/functionally open (ignore `mode`, which stays 1 after stow).
#[inline]
fn is_phone_visible(active: bool, state: i32) -> bool {
    active || state >= 0
}

/// Phone is in an interactive state where Esc acts as Back rather than Pause.
#[inline]
fn is_phone_interactive(state: i32) -> bool {
    state >= 0
}

impl Companion {
    pub(super) fn phone_status(&self, ped: &[u64; 2], active: bool, state: i32) -> PhoneStatus {
        let access = if state < 0 {
            self.phone_access(ped)
        } else {
            None
        };
        let was_visible = self
            .bridge
            .visible
            .load(std::sync::atomic::Ordering::Relaxed);
        phone_status(active, state, access, was_visible, || {
            reminders_prompt(self.host)
        })
    }

    // Read the game signals on the script thread with the same two-cell
    // ped handle as the visible state. A missing sample must not authorize Up.
    fn phone_access(&self, ped: &[u64; 2]) -> Option<PhoneAccess> {
        let natives = self.host.natives();
        let flag = |id, args: &[u64]| unsafe {
            natives
                .call::<1>(id, args)
                .map(|result| result[0] as u8 != 0)
        };
        let task_running = flag(self.phone_task, &[ped[0], ped[1], 0])?;
        let loading = flag(self.loading_screen, &[])?;
        Some(PhoneAccess {
            loading,
            can_use: !loading
                && !task_running
                && flag(self.faded_in, &[])?
                && self
                    .wake
                    .as_ref()
                    .is_some_and(|w| w.allowed(self.host, ped)),
            task_running,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input_queue::InputQueue,
        server::{self, Bridge},
    };
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    #[test]
    fn startup_waits_for_both_loading_and_phone_permission() {
        let mut access = PhoneAccess {
            loading: true,
            can_use: true,
            task_running: false,
        };
        // The first player sample can say yes even with the loading screen up.
        assert!(!access.ready());
        access.can_use = false;
        access.loading = false;
        assert!(!access.ready(), "the player still cannot use the phone");
        access.can_use = true;
        assert!(access.ready());
    }

    #[test]
    fn reopened_grid_survives_negative_state_but_real_stow_blocks_escape() {
        let task = PhoneAccess {
            loading: false,
            can_use: true,
            task_running: true,
        };
        let open = PhoneStatus {
            visible: true,
            interactive: true,
            ready: true,
        };
        // Recorded on a rapid reopen: 9 for one frame, then -1 even as
        // the UI, Reminders prompt and the ped's phone task remain live.
        assert_eq!(phone_status(true, 9, None, false, || false), open);
        assert!(phone_status(true, -1, Some(task), false, || true).visible);
        assert_eq!(phone_status(false, -1, Some(task), false, || true), open);
        let stowing = phone_status(true, -1, Some(task), false, || false);
        assert!(stowing.visible);
        assert!(!stowing.interactive);
        assert_eq!(
            phone_status(false, -1, Some(task), false, || false),
            PhoneStatus::default()
        );
        // A stale prompt cannot keep a closed phone alive.
        let done = PhoneAccess {
            task_running: false,
            ..task
        };
        let closed = phone_status(false, -1, Some(done), false, || panic!("no task"));
        assert!(closed.ready && !closed.visible && !closed.interactive);
        assert_eq!(
            phone_status(false, -1, None, false, || true),
            PhoneStatus::default()
        );
    }

    #[test]
    fn a_missing_grid_prompt_preserves_video_but_never_grants_input() {
        let task = PhoneAccess {
            loading: false,
            can_use: true,
            task_running: true,
        };
        let mut status = phone_status(true, 9, None, false, || false);
        for _ in 0..300 {
            status = phone_status(false, -1, Some(task), status.visible, || false);
            assert!(status.visible && status.ready && !status.interactive);
        }
        assert!(phone_status(false, -1, Some(task), status.visible, || true).interactive);
        for end in [
            Some(PhoneAccess {
                task_running: false,
                ..task
            }),
            Some(PhoneAccess {
                loading: true,
                ..task
            }),
            None,
        ] {
            let closed = phone_status(false, -1, end, true, || panic!("no live task"));
            assert!(!closed.visible && !closed.interactive);
            assert!(!phone_status(false, -1, Some(task), closed.visible, || false).visible);
        }
    }

    #[test]
    fn grid_confirmation_requires_a_readable_active_reminders_label() {
        let grid = |label: u32, count: u16, entry: usize| {
            has_reminders(0x10000, |addr, bytes| {
                match addr {
                    0x10000 => bytes.copy_from_slice(&0x20000usize.to_le_bytes()),
                    0x20118 => bytes.copy_from_slice(&0x30000usize.to_le_bytes()),
                    0x20120 => bytes.copy_from_slice(&count.to_le_bytes()),
                    0x30008 => bytes.copy_from_slice(&entry.to_le_bytes()),
                    0x40b60 => bytes.copy_from_slice(&label.to_le_bytes()),
                    _ => return false,
                }
                true
            })
        };
        assert!(grid(0x8bc2_dc0b, 2, 0x40000));
        assert!(!grid(0x8bc2_dc0b, 1, 0x40000));
        assert!(!grid(0, 2, 0x40000));
        assert!(!grid(0x8bc2_dc0b, u16::MAX, usize::MAX));
        assert!(!has_reminders(0x10000, |_, _| false));
    }

    #[test]
    fn fresh_pairing_waits_for_the_previous_phone_task_to_finish() {
        let bridge = Bridge::new(server::Config::test_config());
        let _viewer = bridge.latest.subscribe();
        let start = Instant::now();
        let mut input = InputQueue::new(start);
        let mut edges = Vec::new();
        let mut wake_sent = false;
        // Replay a new viewer during the gap between the screen disappearing
        // and the game releasing the ped's phone task, even across a long stall.
        for ms in [0, 1500, 30_000, 30_001, 30_100] {
            let access = PhoneAccess {
                loading: false,
                can_use: true,
                task_running: ms < 30_000,
            };
            let ready = phone_status(false, -1, Some(access), false, || false).ready;
            bridge.ready.store(ready, Ordering::Relaxed);
            input.tick(
                start + Duration::from_millis(ms),
                |key, down| {
                    edges.push((ms, key, down));
                    true
                },
                &bridge,
                false,
                false,
                ready,
            );
            if !wake_sent && bridge.status_snapshot().ready {
                assert!(bridge.try_enqueue(&[server::Control::Open], false).is_ok());
                wake_sent = true;
            }
        }
        assert_eq!(edges, [(30_001, 0x26, true), (30_100, 0x26, false)]);
    }

    #[test]
    fn phone_visibility_ignores_stale_mode_and_guards_esc() {
        // Observed live tuples from GTA VI 1.0.2.1 on PengVIn:
        assert!(!is_phone_visible(false, -1));
        assert!(!is_phone_interactive(-1));
        // During stow animation: visually still active, but state is already -1 -> no Esc!
        assert!(is_phone_visible(true, -1));
        assert!(!is_phone_interactive(-1));
        // Open / app states (including state == 0):
        assert!(is_phone_visible(false, 0));
        assert!(is_phone_visible(true, 0));
        assert!(is_phone_visible(false, 5));
        assert!(is_phone_visible(false, 9));
        assert!(is_phone_visible(true, 9));
        assert!(is_phone_interactive(0));
        assert!(is_phone_interactive(5));
        assert!(is_phone_interactive(9));
    }
}
