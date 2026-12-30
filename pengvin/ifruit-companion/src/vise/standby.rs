//! Short-lived controls shared by PhoneComms calls and opt-in text offers.
//! Each has an independent slot. A call always takes priority over a text.
//! No title key, phone route, or mutable game state is involved.
use super::notice::{MAX_EVENT, Notices, plain};
#[cfg(unix)]
use super::plugin;
use crate::server::Bridge;
#[cfg(unix)]
use pengvin_mod::{Host, events::EVENT_EXCLUDE_SELF};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

pub(super) const CALL: &str = "ifruit:call_v1";
pub(super) const OFFER: &str = "ifruit:offer_v1";
const LEASE: Duration = Duration::from_millis(1400);
const TAP: Duration = Duration::from_millis(250);
// Match the SDK's 400 ms heartbeat and its 100 ms handover grace.
const FRESH: Duration = Duration::from_millis(500);
const GRACE: Duration = Duration::from_millis(100);

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Dialing,
    Ringing,
    Connected,
    Open,
    Closed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    owner: u32,
    revision: u32,
    name: String,
    phase: Phase,
    // An outgoing attempt belongs to one VISE event subscription.
    // Its owner is a per-subscription serial, not a native call handle.
    dialer: Option<std::num::NonZeroU32>,
    elapsed_s: Option<u32>,
    avatar: Option<String>,
    #[serde(default)]
    default_ring: bool,
    #[serde(skip)]
    offer: Option<Offer>,
}

struct Offer {
    app: String,
    body: String,
    seconds: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextReport {
    app: String,
    owner: u32,
    revision: u32,
    phase: Phase,
    name: String,
    body: String,
    seconds: u16,
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Option<T> {
    if body.len() > MAX_EVENT || !body.trim_start().starts_with('{') {
        return None;
    }
    serde_json::from_str(body).ok()
}

impl Report {
    fn app(&self) -> Option<&str> {
        self.offer.as_ref().map(|t| t.app.as_str())
    }

    fn same_owner(&self, other: &Self) -> bool {
        self.owner == other.owner && self.dialer == other.dialer && self.app() == other.app()
    }

    fn icon(&self) -> Option<String> {
        let hex = self.avatar.as_deref()?.strip_prefix("0x")?;
        if hex.len() > 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        match u64::from_str_radix(hex, 16).ok()? {
            0 | 0x54632661c87478b8 => None,
            key => Some(format!("{key:016x}")),
        }
    }

    fn same_contents(&self, other: &Self) -> bool {
        self.name == other.name
            && self.offer.as_ref().map(|t| &t.body) == other.offer.as_ref().map(|t| &t.body)
    }
}

// Both offsets are sampled by the host at authenticated socket receipt.
// A renewal never rewrites the handset revision or restarts the tap clock.
enum Admission {
    Current(u32),
    Previous(u32),
}

struct Request {
    socket: u64,
    revision: u32,
    admission: Admission,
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
pub(crate) struct Actions {
    active: AtomicBool,
    slot: Mutex<Option<Live>>,
    ended: Mutex<Option<(u32, Instant)>>,
}

impl Actions {
    pub(crate) fn report(&self, body: &str, notices: &Notices, now: Instant) {
        if let Some(r) = parse::<Report>(body)
            && match r.phase {
                Phase::Dialing => r.dialer.is_some(),
                Phase::Ringing => r.dialer.is_none(),
                Phase::Connected | Phase::Closed => true,
                Phase::Open => false,
            }
        {
            self.update(r, Some(notices), now);
        }
    }

    pub(crate) fn offer(&self, body: &str, now: Instant) {
        let Some(t) = parse::<TextReport>(body) else {
            return;
        };
        if t.app.is_empty()
            || t.app.len() > 24
            || t.name.len() > 64
            || t.body.len() > 240
            || t.app.trim() != t.app
            || !t
                .app
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-'))
            || !matches!(
                (t.phase, t.seconds),
                (Phase::Open, 1..=3600) | (Phase::Closed, 0)
            )
        {
            return;
        }
        let body = plain(&t.body, 240);
        if body.is_empty() {
            return;
        }
        let offer = Offer {
            app: t.app,
            body,
            seconds: t.seconds,
        };
        self.update(
            Report {
                owner: t.owner,
                revision: t.revision,
                name: t.name,
                phase: t.phase,
                dialer: None,
                elapsed_s: None,
                avatar: None,
                default_ring: false,
                offer: Some(offer),
            },
            None,
            now,
        );
    }

    fn update(&self, mut r: Report, notices: Option<&Notices>, now: Instant) {
        if r.owner == 0 || r.revision == 0 {
            return;
        }
        r.name = plain(&r.name, 64);
        if r.name.is_empty() {
            return;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if r.phase == Phase::Closed {
            if let Some(c) = slot.as_ref()
                && c.report.same_owner(&r)
                && c.report.revision <= r.revision
            {
                // A withdrawn, conflicted or expired prompt is not evidence
                // that the caller actually finished. Only echo a public ID.
                if notices.is_some()
                    && !c.conflict
                    && now < c.updated + LEASE
                    && c.report.name == r.name
                    && r.revision > c.report.revision
                {
                    *self.ended.lock().unwrap_or_else(|e| e.into_inner()) = Some((c.id, now));
                }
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
            if !c.report.same_owner(&r) {
                // Each slot handles one request at a time. Never choose between
                // conflicting scripts while either can still receive a tap.
                c.pending = None;
                c.conflict = true;
                return;
            }
            if r.revision <= c.report.revision {
                return;
            }
            if !c.report.same_contents(&r) {
                // Never retarget a held press when an app edits the prompt.
                c.pending = None;
                c.conflict = true;
                return;
            }
            if c.report.phase == r.phase {
                c.previous = (now <= c.updated + FRESH).then_some(c.report.revision);
                c.report = r;
                c.updated = now;
                return;
            }
            if c.report.phase == Phase::Connected {
                return;
            }
        }
        if let Some(notices) = notices {
            *self.ended.lock().unwrap_or_else(|e| e.into_inner()) = None;
            notices.claim_call(&r.name);
        }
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

    pub(crate) fn clear(&self) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
        *self.ended.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.active.store(false, Ordering::Release);
    }

    pub(crate) fn ended_call(&self, now: Instant) -> Option<u32> {
        let (id, at) = (*self.ended.lock().unwrap_or_else(|e| e.into_inner()))?;
        (now < at + FRESH && !self.active.load(Ordering::Acquire)).then_some(id)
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

    pub(crate) fn permits(&self, key: &str, now: Instant) -> bool {
        self.with_live(now, |c| {
            c.report.icon().as_deref() == Some(key)
                || (key == "ring1" && c.report.phase == Phase::Ringing && c.report.default_ring)
        })
        .unwrap_or(false)
    }

    pub(crate) fn json(&self, now: Instant) -> Value {
        self.with_live(now, |c| {
            let mut value = json!({
                "id": c.id,
                "revision": c.report.revision,
                "name": c.report.name,
                "remaining_ms": (c.updated + LEASE).saturating_duration_since(now).as_millis().clamp(1,1400)
            });
            if let Some(offer) = &c.report.offer {
                value["app"] = json!(offer.app);
                value["body"] = json!(offer.body);
                value["seconds"] = json!(offer.seconds);
            } else {
                value["phase"] = json!(c.report.phase);
                if let Some(icon)=c.report.icon(){ value["icon"]=json!(icon); }
                if c.report.phase==Phase::Ringing && c.report.default_ring { value["tone"]=json!(1); }
                if c.report.phase == Phase::Connected && let Some(seconds) = c.report.elapsed_s {
                    value["elapsed_s"] = json!(seconds);
                }
            }
            value
        }).unwrap_or(Value::Null)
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
                (Phase::Dialing, "cancel") => "cancel",
                (Phase::Ringing, "answer") => "answer",
                (Phase::Ringing | Phase::Open, "decline") => "decline",
                (Phase::Open, "accept") => "accept",
                (Phase::Open, "later") => "later",
                (Phase::Connected, "hangup") => "hangup",
                _ => return false,
            };
            let offset = now.saturating_duration_since(c.updated).as_millis() as u32;
            let admission = if revision == c.report.revision {
                Admission::Current(offset)
            } else if revision.checked_add(1) == Some(c.report.revision) {
                Admission::Previous(offset)
            } else {
                return false;
            };
            c.pending = Some(Request {
                socket,
                revision,
                admission,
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

    #[cfg(unix)]
    pub(crate) fn take(&self, enabled: bool, now: Instant) -> Option<String> {
        let (topic, data) = self.take_payload(enabled, now)?;
        Some(json!({"name":topic,"payload":data}).to_string())
    }

    fn take_payload(&self, enabled: bool, now: Instant) -> Option<(&'static str, Value)> {
        self.with_live(now, |c| {
            let p = c.pending.take()?;
            // Allow at most one heartbeat since the displayed revision.
            // A tap admitted in GRACE already spent that renewal.
            let previous = p.revision.checked_add(1) == Some(c.report.revision);
            let current = match p.admission {
                Admission::Current(_) => c.report.revision == p.revision || previous,
                Admission::Previous(_) => previous,
            };
            if !enabled || !current || now.saturating_duration_since(p.at) > TAP {
                return None;
            }
            c.sent = Some(now);
            let mut data = json!({"owner":c.report.owner,"revision":p.revision,"action":p.action});
            match p.admission {
                Admission::Current(ms) => data["received_ms"] = json!(ms),
                Admission::Previous(ms) => data["renewed_ms"] = json!(ms),
            }
            let topic = if let Some(app) = c.report.app() {
                data["app"] = json!(app);
                "ifruit:offer_input_v1"
            } else {
                data["phase"] = json!(c.report.phase);
                if let Some(token) = c.report.dialer {
                    data["dialer"] = json!(token);
                }
                "ifruit:call_input_v1"
            };
            Some((topic, data))
        })
        .flatten()
    }
}

impl Bridge {
    // VISE's native bus takes the topic separately, unlike PengVIn's event envelope.
    #[cfg(any(windows, test))]
    pub(crate) fn take_call_input(&self) -> Option<String> {
        let (_, data) = self
            .calls
            .take_payload(self.call_available(), Instant::now())?;
        Some(data.to_string())
    }

    pub(crate) fn call_available(&self) -> bool {
        self.window_focused.load(Ordering::Acquire)
            && !self.has_viewer()
            && !self.camera_active.load(Ordering::Acquire)
            && !self.app_screen.load(Ordering::Acquire)
            && !self.stopping.load(Ordering::Acquire)
    }

    #[cfg(unix)]
    pub(crate) fn offer_available(&self, now: Instant) -> bool {
        self.call_available()
            && self.ready.load(Ordering::Acquire)
            && !self.visible.load(Ordering::Acquire)
            && !self.vise_overlay.load(Ordering::Acquire)
            && !self.stow_active.load(Ordering::Acquire)
            && !self.calls.protected(now)
            && !self.notices.ringing(now)
            && !self
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .call_only
    }

    // Retire the public ID on a competing screen, not just its pending
    // button. A later heartbeat can then present a fresh card safely.
    #[cfg(unix)]
    pub(crate) fn take_offer(&self, ready: bool, now: Instant) -> Option<String> {
        if !self.offers.active.load(Ordering::Acquire) {
            return None;
        }
        if !ready || !self.offer_available(now) {
            self.offers.clear();
            return None;
        }
        self.offers.take(true, now)
    }

    // Script thread only. Do not hold locks while calling the VISE event bus.
    #[cfg(unix)]
    pub(crate) fn deliver_standby(&self, host: Host) {
        let ready = plugin::READY.load(Ordering::Acquire);
        let now = Instant::now();
        let call = self.calls.take(self.call_available() && ready, now);
        let offer = self.take_offer(ready, now);
        if let Some(event) = call.or(offer) {
            host.events()
                .emit("vise:emit_event", &event, EVENT_EXCLUDE_SELF);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(calls: &Actions, owner: u32, revision: u32, phase: &str, at: Instant) {
        let body = json!({"name":"Marina","owner":owner,"revision":revision,"phase":phase});
        calls.report(&body.to_string(), &Notices::default(), at);
    }

    #[test]
    fn scripted_media_follows_call_lifetime() {
        let calls = Actions::default();
        let now = Instant::now();
        let msg = json!({"name":"Marina","owner":1,"revision":1,"phase":"ringing","avatar":"0x001A3674D21708B0","default_ring":true});
        calls.report(&msg.to_string(), &Notices::default(), now);
        assert_eq!(calls.json(now)["icon"], "001a3674d21708b0");
        assert_eq!(calls.json(now)["tone"], 1);
        assert!(calls.permits("001a3674d21708b0", now));
        assert!(!calls.permits("ring2", now));
        assert!(!calls.permits("ring1", now + LEASE));
        report(&calls, 1, 2, "closed", now);
        assert!(!calls.permits("001a3674d21708b0", now));
    }

    #[test]
    fn only_the_current_dialer_can_cancel_before_connection() {
        let calls = Actions::default();
        let now = Instant::now();
        let beat = |dialer, revision, phase| {
            let msg = json!({"name":"Marina","owner":1,"dialer":dialer,"revision":revision,"phase":phase});
            calls.report(&msg.to_string(), &Notices::default(), now);
        };
        report(&calls, 1, 1, "dialing", now);
        beat(0, 1, "dialing");
        beat(22, 1, "ringing");
        assert!(calls.version(now).is_none());
        beat(22, 1, "dialing");
        let (id, _) = calls.version(now).unwrap();
        assert_eq!(calls.json(now)["phase"], "dialing");
        assert!(calls.json(now).get("dialer").is_none());
        for action in ["decline", "answer", "hangup"] {
            assert!(!calls.queue(1, id, 1, action, now));
        }
        assert!(calls.queue(1, id, 1, "cancel", now));
        let sent: Value = serde_json::from_str(&calls.take(true, now).unwrap()).unwrap();
        assert_eq!(sent["payload"]["dialer"], 22);
        assert_eq!(sent["payload"]["action"], "cancel");
        beat(23, 2, "closed");
        assert_eq!(calls.version(now), Some((id, 1)));
        beat(22, 2, "connected");
        let (fresh, _) = calls.version(now).unwrap();
        assert_ne!(fresh, id);
        assert!(!calls.queue(1, id, 1, "cancel", now));
        assert!(!calls.queue(1, fresh, 2, "cancel", now));
        assert!(calls.queue(1, fresh, 2, "hangup", now));
        beat(22, 3, "closed");
        assert!(calls.take(true, now).is_none());
        beat(22, 4, "dialing");
        beat(23, 4, "dialing");
        assert!(calls.version(now).is_none());
        assert!(calls.protected(now));
    }

    #[test]
    fn connected_timer_updates_do_not_replace_or_retarget_a_hangup() {
        let calls = Actions::default();
        let start = Instant::now();
        let beat = start + Duration::from_millis(400);
        let update = |revision, elapsed, at| {
            let body = json!({"name":"Marina","owner":42,"revision":revision,
                              "phase":"connected","elapsed_s":elapsed});
            calls.report(&body.to_string(), &Notices::default(), at);
        };
        update(1, 59, start);
        let (id, _) = calls.version(start).unwrap();
        assert_eq!(calls.json(start)["elapsed_s"], 59);
        assert!(!calls.queue(1, id, 1, "answer", start));
        assert!(calls.queue(1, id, 1, "hangup", start + Duration::from_millis(380)));
        update(2, 60, beat);
        assert_eq!(calls.version(beat), Some((id, 2)));
        assert_eq!(calls.json(beat)["elapsed_s"], 60);
        let sent: Value = serde_json::from_str(&calls.take(true, beat).unwrap()).unwrap();
        assert_eq!(sent["payload"]["revision"], 1);
        assert_eq!(sent["payload"]["action"], "hangup");
        report(&calls, 42, 3, "closed", beat);
        report(&calls, 43, 1, "ringing", beat);
        assert!(calls.json(beat).get("elapsed_s").is_none());
    }

    #[test]
    fn heartbeat_does_not_rewrite_a_tap_or_revive_a_delayed_packet() {
        let calls = Actions::default();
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
            json!({"name":"ifruit:call_input_v1","payload":{"owner":42,"revision":1,"phase":"ringing","action":"answer","received_ms":390}})
        );
        assert!(!calls.queue(4, id, 2, "decline", at(430)));
        report(&calls, 42, 3, "ringing", at(800));
        report(&calls, 42, 4, "ringing", at(1200));
        assert!(!calls.queue(3, id, 2, "answer", at(1200)));
        assert!(calls.queue(3, id, 3, "answer", at(1210)));
        calls.disconnect(3);
        assert!(calls.take(true, at(1301)).is_none());
        assert!(!calls.queue(3, id, 3, "answer", at(1301)));
        assert!(calls.queue(3, id, 4, "decline", at(1301)));
        assert!(calls.take(true, at(1552)).is_none());
        assert!(!calls.queue(3, id, 4, "decline", at(1701)));
    }

    #[test]
    fn call_grace_is_checked_at_receipt_even_when_the_next_frame_is_late() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for (dispatch, renew, valid) in [
            (615, false, true),
            (750, false, true),
            (751, false, false),
            (615, true, false),
        ] {
            let calls = Actions::default();
            report(&calls, 42, 1, "connected", start);
            let id = calls.version(start).unwrap().0;
            report(&calls, 42, 2, "connected", at(400));
            assert!(calls.queue(7, id, 1, "hangup", at(500)));
            if renew {
                report(&calls, 42, 3, "connected", at(600));
            }
            let event = calls.take(true, at(dispatch));
            assert_eq!(event.is_some(), valid);
            if let Some(body) = event {
                let event: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    event["payload"],
                    json!({"owner":42, "revision":1,
                    "phase":"connected", "action":"hangup", "renewed_ms":100})
                );
            }
            assert!(calls.take(true, at(dispatch)).is_none());
        }
    }

    #[test]
    fn timed_reply_keeps_socket_receipt_across_at_most_one_refresh() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for (receipt, dispatch, renew, valid) in [
            (499, 501, false, true),
            (500, 750, false, true),
            (499, 750, false, false),
            (499, 710, true, false),
        ] {
            let offers = Actions::default();
            let report = |rev, ms| offers.offer(&text_offer(41, rev, 14).to_string(), at(ms));
            report(1, 0);
            let id = offers.version(start).unwrap().0;
            report(2, 400);
            assert!(offers.queue(7, id, 1, "accept", at(receipt)));
            if renew {
                report(3, 700);
            }
            let sent = offers.take(true, at(dispatch));
            assert_eq!(sent.is_some(), valid);
            if let Some(body) = sent {
                let event: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    event["payload"],
                    json!({"owner":41, "app":"TRAP",
                    "revision":1, "action":"accept", "renewed_ms":receipt-400})
                );
            }
            assert!(offers.take(true, at(dispatch)).is_none());
        }
        let offers = Actions::default();
        offers.offer(&text_offer(41, 1, 15).to_string(), start);
        let id = offers.version(start).unwrap().0;
        offers.offer(&text_offer(41, 2, 14).to_string(), at(400));
        assert!(!offers.queue(7, id, 1, "accept", at(501)));
    }

    #[test]
    fn call_tap_age_starts_at_admission_and_cannot_cross_two_renewals() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for (updates, dispatch, valid) in [
            (&[][..], 545, true),
            (&[480][..], 591, true),
            (&[522][..], 591, true),
            (&[400, 560][..], 591, false),
            (&[480][..], 601, false),
        ] {
            let calls = Actions::default();
            report(&calls, 42, 8, "connected", start);
            let id = calls.version(start).unwrap().0;
            assert!(calls.queue(1, id, 8, "hangup", at(350)));
            for (index, &ms) in updates.iter().enumerate() {
                report(&calls, 42, 9 + index as u32, "connected", at(ms));
            }
            let event = calls.take(true, at(dispatch));
            assert_eq!(event.is_some(), valid, "{updates:?} at {dispatch}");
            if let Some(body) = event {
                let event: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(event["payload"]["revision"], 8);
                assert_eq!(event["payload"]["received_ms"], 350);
            }
            assert!(calls.take(true, at(dispatch)).is_none());
        }
    }

    #[test]
    fn loss_of_focus_expiry_and_reuse_cannot_resurrect_a_call() {
        let calls = Actions::default();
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
        let calls = Actions::default();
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

    fn text_offer(owner: u32, revision: u32, seconds: u16) -> Value {
        json!({"app":"TRAP","owner":owner,"revision":revision,"phase":if seconds==0 {"closed"} else {"open"},"name":"Marina","body":"Still available?","seconds":seconds})
    }

    #[test]
    fn text_requires_a_complete_bounded_offer_and_cannot_pose_as_a_call() {
        let card = Actions::default();
        let now = Instant::now();
        let valid = text_offer(44, 1, 10);
        for (field, value) in [
            ("app", json!("TRAP\n")),
            ("app", json!("<html>")),
            ("app", json!("_".repeat(25))),
            ("owner", json!(0)),
            ("revision", json!(0)),
            ("phase", json!("ringing")),
            ("name", json!(" ")),
            ("name", json!("é".repeat(33))),
            ("body", json!(" ")),
            ("body", json!("a".repeat(241))),
            ("seconds", json!(0)),
            ("seconds", json!(3601)),
            ("command", json!("B")),
        ] {
            let mut malformed = valid.clone();
            malformed[field] = value;
            card.offer(&malformed.to_string(), now);
            assert!(card.json(now).is_null(), "{field}");
        }
        card.report(&valid.to_string(), &Notices::default(), now);
        report(&card, 44, 1, "open", now);
        assert!(card.version(now).is_none());
        let mut padded = valid;
        padded["name"] = json!("  M\u{202e}arina   ");
        padded["body"] = json!("Still\n  available?");
        card.offer(&padded.to_string(), now);
        let id = card.version(now).unwrap().0;
        assert_eq!(
            card.json(now),
            json!({"app":"TRAP","id":id,"revision":1,"name":"Marina","body":"Still available?","seconds":10,"remaining_ms":1400})
        );
        assert!(!card.queue(3, id, 1, "answer", now));
        assert!(!card.queue(3, id, 1, "hangup", now));
    }

    #[test]
    fn countdown_preserves_the_choice_but_replacement_with_the_same_sender_cannot() {
        let card = Actions::default();
        let now = Instant::now();
        let next = now + Duration::from_millis(400);
        card.offer(&text_offer(41, 1, 15).to_string(), now);
        let id = card.version(now).unwrap().0;
        assert!(card.queue(7, id, 1, "accept", now + Duration::from_millis(390)));
        card.offer(&text_offer(41, 2, 14).to_string(), next);
        assert_eq!(card.version(next), Some((id, 2)));
        assert_eq!(card.json(next)["seconds"], 14);
        assert!(!card.queue(8, id, 2, "later", next));
        let mut foreign = text_offer(41, 3, 0);
        foreign["app"] = json!("Harbor");
        card.offer(&foreign.to_string(), next);
        assert_eq!(card.version(next), Some((id, 2)));
        card.offer(&text_offer(41, 3, 0).to_string(), next);
        card.offer(&text_offer(42, 1, 15).to_string(), next);
        let fresh = card.version(next).unwrap().0;
        assert_ne!(id, fresh);
        assert!(!card.queue(7, id, 1, "accept", next));
        assert!(card.take(true, next).is_none());
        assert!(card.queue(7, fresh, 1, "later", next));
        let mut edited = text_offer(42, 2, 14);
        edited["body"] = json!("Changed terms");
        card.offer(&edited.to_string(), next);
        assert!(card.take(true, next).is_none());
        assert_eq!(card.version(next), None);
    }
}
