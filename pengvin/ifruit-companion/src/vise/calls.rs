//! Short-lived controls for an incoming call positively identified by PhoneComms.
//! No title key, phone route, or mutable game state is involved.
use super::notice::{MAX_EVENT, Notices, plain};
use super::plugin;
use crate::server::Bridge;
use pengvin_mod::{Host, events::EVENT_EXCLUDE_SELF};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

pub(super) const TOPIC: &str = "ifruit:call_v1";
const LEASE: Duration = Duration::from_millis(1400);
const TAP: Duration = Duration::from_millis(250);
// Match PhoneComms' 400 ms heartbeat and its 100 ms handover grace.
const FRESH: Duration = Duration::from_millis(500);
const GRACE: Duration = Duration::from_millis(100);

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Ringing,
    Connected,
    Closed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    owner: u32,
    revision: u32,
    name: String,
    phase: Phase,
}

struct Request {
    socket: u64,
    revision: u32,
    action: &'static str,
    at: Instant,
}

struct Live {
    report: Report,
    id: u32,
    updated: Instant,
    previous: Option<u32>,
    conflict: bool,
    pending: Option<Request>,
    sent: Option<Instant>,
}

impl Live {
    fn accepts(&self, revision: u32, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.updated);
        (revision == self.report.revision && age <= FRESH)
            || (self.previous == Some(revision) && age <= GRACE)
    }
}

#[derive(Default)]
pub(crate) struct Calls {
    active: AtomicBool,
    slot: Mutex<Option<Live>>,
}

impl Calls {
    pub(crate) fn report(&self, body: &str, notices: &Notices, now: Instant) {
        if body.len() > MAX_EVENT || !body.trim_start().starts_with('{') {
            return;
        }
        let Ok(mut r) = serde_json::from_str::<Report>(body) else {
            return;
        };
        if r.owner == 0 || r.revision == 0 {
            return;
        }
        r.name = plain(&r.name, 64);
        if r.name.is_empty() {
            return;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if r.phase == Phase::Closed {
            if slot
                .as_ref()
                .is_some_and(|c| c.report.owner == r.owner && c.report.revision <= r.revision)
            {
                *slot = None;
                self.active.store(false, Ordering::Release);
            }
            return;
        }
        if let Some(c) = slot.as_mut()
            && now < c.updated + LEASE
        {
            if c.conflict {
                return;
            }
            if c.report.owner != r.owner || c.report.name != r.name {
                // The VISE phone has one native slot. Never choose between
                // conflicting scripts while either can still receive a tap.
                c.pending = None;
                c.conflict = true;
                return;
            }
            if r.revision <= c.report.revision {
                return;
            }
            if c.report.phase == r.phase {
                c.previous = (now <= c.updated + FRESH).then_some(c.report.revision);
                c.report.revision = r.revision;
                c.updated = now;
                return;
            }
            if c.report.phase == Phase::Connected {
                return;
            }
        }
        notices.claim_call(&r.name);
        // Use a new public ID for every phase, including reconnect after
        // expiry. Never expose the underlying mod handle to the handset.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed) % i32::MAX as u32 + 1;
        *slot = Some(Live {
            report: r,
            id,
            updated: now,
            previous: None,
            conflict: false,
            pending: None,
            sent: None,
        });
        self.active.store(true, Ordering::Release);
    }

    pub(super) fn clear(&self) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
        self.active.store(false, Ordering::Release);
    }

    fn with_live<T>(&self, now: Instant, f: impl FnOnce(&mut Live) -> T) -> Option<T> {
        if !self.active.load(Ordering::Acquire) {
            return None;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let c = slot.as_mut()?;
        if now >= c.updated + LEASE {
            *slot = None;
            self.active.store(false, Ordering::Release);
            return None;
        }
        (!c.conflict).then(|| f(c))
    }

    pub(crate) fn protected(&self, now: Instant) -> bool {
        // In a conflict neither script gets controls, but neither should
        // receive ordinary launcher input until the conflict has expired.
        self.with_live(now, |_| ());
        self.active.load(Ordering::Acquire)
    }

    pub(crate) fn version(&self, now: Instant) -> Option<(u32, u32)> {
        self.with_live(now, |c| (c.id, c.report.revision))
    }

    pub(crate) fn json(&self, now: Instant) -> Value {
        self.with_live(now, |c| json!({
            "id": c.id,
            "revision": c.report.revision,
            "name": c.report.name,
            "phase": c.report.phase,
            "remaining_ms": (c.updated + LEASE).saturating_duration_since(now).as_millis().max(1)
        })).unwrap_or(Value::Null)
    }

    pub(crate) fn queue(
        &self,
        socket: u64,
        id: u32,
        revision: u32,
        action: &str,
        now: Instant,
    ) -> bool {
        self.with_live(now, |c| {
            if c.id != id
                || !c.accepts(revision, now)
                || c.pending.is_some()
                || c.sent.is_some_and(|at| {
                    now.saturating_duration_since(at) < Duration::from_millis(600)
                })
            {
                return false;
            }
            let action = match (c.report.phase, action) {
                (Phase::Ringing, "answer") => "answer",
                (Phase::Ringing, "decline") => "decline",
                (Phase::Connected, "hangup") => "hangup",
                _ => return false,
            };
            c.pending = Some(Request {
                socket,
                revision,
                action,
                at: now,
            });
            true
        })
        .unwrap_or(false)
    }

    pub(crate) fn disconnect(&self, socket: u64) {
        self.with_live(Instant::now(), |c| {
            if c.pending.as_ref().is_some_and(|p| p.socket == socket) {
                c.pending = None;
            }
        });
    }

    pub(crate) fn take(&self, enabled: bool, now: Instant) -> Option<String> {
        self.with_live(now, |c| {
            let p = c.pending.take()?;
            if !enabled || !c.accepts(p.revision, now) || now.saturating_duration_since(p.at) > TAP
            {
                return None;
            }
            c.sent = Some(now);
            Some(
                json!({"name":"ifruit:call_input_v1","payload":{
                    "owner":c.report.owner,"phase":c.report.phase,
                    "revision":p.revision,"action":p.action
                }})
                .to_string(),
            )
        })
        .flatten()
    }
}

impl Bridge {
    pub(crate) fn call_available(&self) -> bool {
        self.window_focused.load(Ordering::Acquire)
            && !self.has_viewer()
            && !self.camera_active.load(Ordering::Acquire)
            && !self.app_screen.load(Ordering::Acquire)
            && !self.stopping.load(Ordering::Acquire)
    }

    // Script thread only. Do not hold locks while calling the VISE event bus.
    pub(crate) fn deliver_call(&self, host: Host) {
        if let Some(event) = self.calls.take(
            self.call_available() && plugin::READY.load(Ordering::Acquire),
            Instant::now(),
        ) {
            host.events()
                .emit("vise:emit_event", &event, EVENT_EXCLUDE_SELF);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(calls: &Calls, owner: u32, revision: u32, phase: &str, at: Instant) {
        let body = json!({"name":"Marina","owner":owner,"revision":revision,"phase":phase});
        calls.report(&body.to_string(), &Notices::default(), at);
    }

    #[test]
    fn heartbeat_does_not_rewrite_a_tap_or_revive_a_delayed_packet() {
        let calls = Calls::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        report(&calls, 42, 1, "ringing", start);
        let (id, _) = calls.version(start).unwrap();
        assert!(calls.queue(3, id, 1, "answer", at(390)));
        report(&calls, 42, 2, "ringing", at(400));
        assert_eq!(calls.version(at(400)), Some((id, 2)));
        let event: Value = serde_json::from_str(&calls.take(true, at(410)).unwrap()).unwrap();
        assert_eq!(
            event,
            json!({"name":"ifruit:call_input_v1","payload":{"owner":42,"revision":1,"phase":"ringing","action":"answer"}})
        );
        assert!(!calls.queue(4, id, 2, "decline", at(430)));
        report(&calls, 42, 3, "ringing", at(800));
        report(&calls, 42, 4, "ringing", at(1200));
        assert!(!calls.queue(3, id, 2, "answer", at(1200)));
        assert!(calls.queue(3, id, 3, "answer", at(1210)));
        assert!(calls.take(true, at(1301)).is_none());
        assert!(!calls.queue(3, id, 3, "answer", at(1301)));
        assert!(calls.queue(3, id, 4, "decline", at(1301)));
        assert!(calls.take(true, at(1552)).is_none());
        assert!(!calls.queue(3, id, 4, "decline", at(1701)));
    }

    #[test]
    fn loss_of_focus_expiry_and_reuse_cannot_resurrect_a_call() {
        let calls = Calls::default();
        let now = Instant::now();
        report(&calls, 41, 2, "connected", now);
        let id = calls.version(now).unwrap().0;
        assert!(calls.queue(2, id, 2, "hangup", now));
        assert!(calls.take(false, now).is_none());
        assert!(calls.take(true, now).is_none());
        report(&calls, 41, 1, "closed", now);
        report(&calls, 41, 3, "ringing", now);
        report(&calls, 41, 2, "connected", now + FRESH);
        assert_eq!(calls.version(now + FRESH), Some((id, 2)));
        assert!(calls.json(now + LEASE).is_null());
        assert!(!calls.protected(now + LEASE));
        report(&calls, 41, 4, "connected", now + LEASE);
        assert_ne!(calls.version(now + LEASE).unwrap().0, id);
        assert!(!calls.queue(2, id, 4, "hangup", now + LEASE));
        calls.clear();
        assert_eq!(calls.version(now + LEASE), None);
    }

    #[test]
    fn ambiguous_calls_block_both_buttons_and_generic_input_until_expiry() {
        let calls = Calls::default();
        let now = Instant::now();
        report(&calls, 1, 1, "ringing", now);
        let id = calls.version(now).unwrap().0;
        assert!(calls.queue(2, id, 1, "answer", now));
        report(&calls, 2, 1, "ringing", now);
        report(&calls, 1, 2, "ringing", now);
        assert!(calls.take(true, now).is_none());
        assert!(calls.json(now).is_null());
        assert!(calls.protected(now));
        assert!(!calls.queue(2, id, 1, "answer", now));
        assert!(!calls.protected(now + LEASE));
        report(&calls, 2, 5, "ringing", now + LEASE);
        assert_ne!(calls.version(now + LEASE).unwrap().0, id);
    }
}
