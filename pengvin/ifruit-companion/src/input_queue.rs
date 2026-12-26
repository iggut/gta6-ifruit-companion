use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::server::{self, Bridge, Control};

pub(crate) const WAIT_AFTER_PRESS: Duration = Duration::from_millis(25);
pub(crate) const WAIT_AFTER_SAME_KEY: Duration = Duration::from_millis(45);
pub(crate) const WAKE_TIMEOUT: Duration = Duration::from_millis(1200);
pub(crate) const STOW_RETRY_INTERVAL: Duration = Duration::from_millis(340);
pub(crate) const STOW_MAX_PRESSES: u8 = 8;

pub(crate) struct InputQueue {
    pub(crate) held: Option<(u8, Instant, bool)>,
    last_key: Option<u8>,
    last_release: Instant,
    next_key: Instant,
    stow_remaining: u8,
    next_stow_at: Instant,
    was_visible: bool,
    reopen_at: Instant,
    wake_retry: bool,
}

impl InputQueue {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            held: None,
            last_key: None,
            last_release: now,
            next_key: now,
            stow_remaining: 0,
            next_stow_at: now,
            was_visible: false,
            reopen_at: now,
            wake_retry: false,
        }
    }

    pub(crate) fn tick(
        &mut self,
        now: Instant,
        mut inject: impl FnMut(u8, bool) -> bool,
        bridge: &Bridge,
        visible: bool,
        interactive_open: bool,
        ready: bool,
    ) {
        // The game reports hidden before the hand has put the phone away.
        // An early Up can leave the UI open with state -1, so hold only a
        // new wake through that animation. A lock can still cancel it.
        if self.was_visible && !visible {
            self.reopen_at = now + Duration::from_millis(1100);
        }
        self.was_visible = visible;
        // Read the front, inject and consume under one lock so a simultaneous
        // replace/lock cannot release a stale command or discard a fresh one.
        let mut pending = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        // A stow retry or wake on the new screen could answer or reject a
        // call. Release any key we held and retire the old session instead.
        #[cfg(unix)]
        let ready = ready && !pending.call_only;
        pending.ready = ready;
        let server::PendingControls {
            queue,
            opening_until,
            ..
        } = &mut *pending;
        let wake_expired = opening_until.is_some_and(|end| now >= end);
        // Camera exit can swallow the next Up even after the hand is down.
        // Retry a still-unanswered conditional wake once. A lock, a visible
        // frame, lost focus or a disconnected viewer cancels the retry.
        if !ready || visible || !bridge.has_viewer() || !queue.is_empty() {
            self.wake_retry = false;
        }
        let retry = wake_expired && self.wake_retry;
        if wake_expired {
            self.wake_retry = false;
            queue.retain(|c| *c != Control::Stow);
        }
        if !ready || interactive_open || wake_expired {
            *opening_until = None;
        }
        if !ready {
            queue.clear();
        } else if !interactive_open {
            // During the stow animation the phone can still be visible, but
            // X, Y, Esc, etc. would already act on the game or pause menu.
            // A lock after an injected wake may wait only for that wake.
            let backing_out =
                visible && self.stow_remaining != 0 && now < self.next_stow_at + WAKE_TIMEOUT;
            queue.retain(|c| match c {
                Control::Open => !visible,
                Control::Stow => opening_until.is_some() || backing_out,
                Control::Button(..) => false,
            });
        }
        if queue.front() != Some(&Control::Stow) {
            bridge.stow_active.store(false, Ordering::Relaxed);
            self.stow_remaining = 0;
        }
        if let Some((key, release, opening)) = self.held {
            if (now >= release || !ready || (!interactive_open && !opening)) && inject(key, false) {
                self.held = None;
                self.last_key = Some(key);
                self.last_release = now;
                self.next_key = now + WAIT_AFTER_PRESS;
            }
            return;
        }
        if now < self.next_key {
            return;
        }
        if retry {
            queue.push_back(Control::Open);
        }
        let Some(control) = queue.front().copied() else {
            #[cfg(unix)]
            if ready
                && visible
                && interactive_open
                && bridge.has_viewer()
                && now >= self.last_release + WAIT_AFTER_SAME_KEY
                && let Some(key) = {
                    bridge
                        .grid
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take(now)
                }
                && (key != 0x1b || bridge.accepts_native_touch())
                && inject(key, true)
            {
                let hold = if key == 0x1b {
                    bridge.back_presses.fetch_add(1, Ordering::Relaxed);
                    bridge.phone_key_sound(key);
                    // The title can miss a 55 ms pulse while closing the
                    // list. Span several input polls with one key-down.
                    // The usual release path still cuts it short on exit.
                    130
                } else {
                    55
                };
                self.held = Some((key, now + Duration::from_millis(hold), false));
            }
            return;
        };
        if control == Control::Open && now < self.reopen_at && !visible {
            return;
        }
        if control == Control::Stow {
            if !interactive_open {
                return;
            }
            if self.stow_remaining == 0 {
                self.stow_remaining = STOW_MAX_PRESSES;
            } else if now < self.next_stow_at {
                return;
            }
        }
        let Some((key, duration)) = control.key(visible) else {
            queue.pop_front();
            return;
        };
        if self.last_key == Some(key) && now < self.last_release + WAIT_AFTER_SAME_KEY {
            return;
        }
        if !inject(key, true) {
            if retry {
                queue.pop_front();
            }
            return;
        }
        if matches!(control, Control::Button(..))
            && visible
            && interactive_open
            && !bridge.app_screen.load(Ordering::Acquire)
        {
            bridge.phone_key_sound(key);
        }
        if matches!(control, Control::Button(0x1b, _)) {
            bridge.back_presses.fetch_add(1, Ordering::Relaxed);
        }
        self.held = Some((key, now + duration, control == Control::Open));
        if control == Control::Open {
            self.wake_retry = !retry && bridge.has_viewer();
            *opening_until = Some(now + WAKE_TIMEOUT);
        } else if control == Control::Stow {
            self.stow_remaining -= 1;
            self.next_stow_at = now + STOW_RETRY_INTERVAL;
            if self.stow_remaining > 0 {
                return;
            }
            bridge.stow_active.store(false, Ordering::Relaxed);
        }
        queue.pop_front();
    }
}
