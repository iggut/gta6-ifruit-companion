//! A content-free signal to a manually installed VISE sidecar. No text,
//! identifiers or deferred notifications cross the game thread boundary.
use super::{Bridge, TouchSession, reverse};
use serde::Deserialize;
use std::sync::{Mutex, atomic::Ordering};
use std::time::{Duration, Instant};

pub(crate) const READY: &str = "ifruit:phone_alert_ready_v1";
const LEASE: Duration = Duration::from_millis(900);
const FRESH: Duration = Duration::from_millis(150);
const COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Heartbeat {
    ready: bool,
}

struct Pulse {
    socket: u64,
    epoch: u64,
    at: Instant,
}

#[derive(Default)]
struct State {
    sidecar: Option<Instant>,
    gameplay: Option<Instant>,
    last: Option<Instant>,
    pulse: Option<Pulse>,
}

impl State {
    fn eligible(&self, now: Instant) -> bool {
        self.sidecar
            .is_some_and(|at| now.saturating_duration_since(at) < LEASE)
            && self
                .gameplay
                .is_some_and(|at| now.saturating_duration_since(at) < FRESH)
            && self
                .last
                .is_none_or(|at| now.saturating_duration_since(at) >= COOLDOWN)
    }
}

#[derive(Default)]
pub(crate) struct Alerts(Mutex<State>);

impl Alerts {
    pub(crate) fn heartbeat(&self, payload: &[u8], now: Instant) {
        let Ok(beat) = serde_json::from_slice::<Heartbeat>(payload) else {
            return;
        };
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.sidecar = beat.ready.then_some(now);
        if !beat.ready {
            state.gameplay = None;
            state.pulse = None;
        }
    }

    pub(crate) fn disconnect(&self, id: u64) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.pulse.as_ref().is_some_and(|p| p.socket == id) {
            state.pulse = None;
        }
    }
}

impl Bridge {
    fn alert_safe(&self, now: Instant) -> bool {
        #[cfg(unix)]
        if self.vise_overlay.load(Ordering::Acquire) {
            return false;
        }
        self.ready.load(Ordering::Acquire)
            && self.call_available()
            && !self.visible.load(Ordering::Acquire)
            && !self.cell_cam_active.load(Ordering::Acquire)
            && !self.stow_active.load(Ordering::Acquire)
            && !self.calls.protected(now)
            && !self.notices.ringing(now)
            && !reverse::active()
            && self
                .commands
                .try_lock()
                .is_ok_and(|pending| !pending.call_only)
    }

    pub(super) fn alert_available(&self, now: Instant) -> bool {
        let state = self.alerts.0.lock().unwrap_or_else(|e| e.into_inner());
        state.pulse.is_none() && state.eligible(now) && self.alert_safe(now)
    }

    // One handoff to the next title tick. Take and discard on every failure.
    pub(crate) fn alert_tick(&self, playing: bool, now: Instant) -> bool {
        let mut state = self.alerts.0.lock().unwrap_or_else(|e| e.into_inner());
        let pulse = state.pulse.take();
        if !playing
            || state
                .sidecar
                .is_none_or(|t| now.saturating_duration_since(t) >= LEASE)
            || !self.alert_safe(now)
        {
            state.gameplay = None;
            return false;
        }
        state.gameplay = Some(now);
        if let Some(pulse) = pulse
            && state.eligible(now)
            && now.saturating_duration_since(pulse.at) < FRESH
            && pulse.epoch == self.auth_epoch.load(Ordering::Acquire)
        {
            state.last = Some(now);
            return true;
        }
        false
    }
}

impl TouchSession<'_> {
    pub(crate) fn phone_alert(&self, now: Instant) -> bool {
        let Some(epoch) = self.alert_epoch else {
            return false;
        };
        let mut state = self
            .bridge
            .alerts
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if state.pulse.is_some()
            || !state.eligible(now)
            || epoch != self.bridge.auth_epoch.load(Ordering::Acquire)
            || !self.bridge.alert_safe(now)
        {
            return false;
        }
        state.pulse = Some(Pulse {
            socket: self.id,
            epoch,
            at: now,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Config;

    #[test]
    fn phone_alert_rechecks_each_game_tick_and_never_replays() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let mut s = TouchSession::new(&b);
        s.alert_epoch = Some(0);
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let pulse = |ms| b.alerts.heartbeat(br#"{"ready":true}"#, at(ms));
        let refresh = |ms| {
            pulse(ms);
            assert!(!b.alert_tick(true, at(ms)));
        };
        b.alerts
            .heartbeat(br#"{"ready":true,"body":"private"}"#, now);
        assert!(!b.alert_tick(true, now));
        assert!(!s.phone_alert(now));
        pulse(1);
        assert!(!s.phone_alert(at(2))); // no sample of this session yet
        assert!(!b.alert_tick(true, at(3)));
        assert!(!s.phone_alert(at(153))); // stale gameplay
        assert!(!b.alert_tick(true, at(901)));
        assert!(!s.phone_alert(at(902))); // stale capability
        refresh(1000);
        assert!(s.phone_alert(at(1001)));
        assert!(!b.alert_tick(true, at(1151))); // delayed script tick
        assert!(!b.alert_tick(true, at(1152)));
        assert!(s.phone_alert(at(1153)));
        assert!(!b.alert_tick(false, at(1154)));
        assert!(!b.alert_tick(true, at(1155)));
        for (gate, blocked) in [
            (&b.window_focused, false),
            (&b.ready, false),
            (b.visible.as_ref(), true),
            (&b.camera_active, true),
            (&b.app_screen, true),
            (&b.vise_overlay, true),
            (&b.stow_active, true),
            (&b.cell_cam_active, true),
            (&b.stopping, true),
        ] {
            assert!(s.phone_alert(at(1160)));
            gate.store(blocked, Ordering::Release);
            assert!(!b.alert_tick(true, at(1161)));
            assert!(!s.phone_alert(at(1161)));
            gate.store(!blocked, Ordering::Release);
            assert!(!b.alert_tick(true, at(1162)));
        }
        assert!(s.phone_alert(at(1170)));
        let viewer = b.latest.subscribe();
        assert!(!b.alert_tick(true, at(1171)));
        drop(viewer);
        b.commands.lock().unwrap().call_only = true;
        assert!(!b.alert_tick(true, at(1172)));
        assert!(!s.phone_alert(at(1173)));
        b.commands.lock().unwrap().call_only = false;
        refresh(1180);
        assert!(s.phone_alert(at(1181)));
        b.alerts.heartbeat(br#"{"ready":false}"#, at(1182));
        assert!(!b.alert_tick(true, at(1183)));
        refresh(1190);
        assert!(s.phone_alert(at(1191)));
        b.auth_epoch.fetch_add(1, Ordering::Release);
        assert!(!b.alert_tick(true, at(1192)));
        assert!(!s.phone_alert(at(1193)));
        s.alert_epoch = Some(1);
        assert!(s.phone_alert(at(1194)));
        assert!(b.alert_tick(true, at(1200)));
        let mut other = TouchSession::new(&b);
        other.alert_epoch = Some(1);
        refresh(31199);
        assert!(!other.phone_alert(at(31199)));
        assert!(other.phone_alert(at(31200)));
        assert!(b.alert_tick(true, at(31201)));
    }

    #[test]
    fn phone_alert_cannot_interrupt_a_call() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let mut s = TouchSession::new(&b);
        s.alert_epoch = Some(0);
        let now = Instant::now();
        b.alerts.heartbeat(br#"{"ready":true}"#, now);
        assert!(!b.alert_tick(true, now));
        assert!(s.phone_alert(now));
        b.notices.receive(
            "vise.phone.call_started",
            r#"{"name":"Test","id":"test","direction":"in"}"#,
            now,
        );
        assert!(b.notices.ringing(now));
        assert!(!b.alert_tick(true, now));
        assert!(!s.phone_alert(now));
    }
}
