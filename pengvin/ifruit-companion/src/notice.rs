//! Only the current phone banner lives here. It never owns a screen or
//! input. The status watch holds its local sequence number, not contact data.
use super::cues::Cue;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub(crate) const NOTIFY: &str = "vise.phone.notify";
pub(crate) const PREVIEW: &str = "ifruit:notice_v1";
pub(crate) const CALL_STARTED: &str = "vise.phone.call_started";
pub(crate) const CALL_ENDED: &str = "vise.phone.call_ended";
pub(crate) const MAX_EVENT: usize = 2048;

#[derive(Deserialize)]
struct Event {
    id: String,
    name: String,
    body: Option<String>,
    direction: Option<String>,
    // Third-party events may contain unrelated fields of arbitrary type.
    // Only the boolean false on a message changes the default.
    #[serde(default)]
    vibrate: Value,
    #[serde(default)]
    duration_ms: Value,
}

enum Source {
    Message { vibrate: bool, yield_at: Instant },
    Call,
    TitleRing,
}

// PhoneComms may post a text before call_ended. The visible banner can
// change, but a text must not make a ringing phone eligible for replies.
struct Incoming {
    id: String,
    name: String,
    until: Instant,
}

struct Banner {
    source: Source,
    name: String,
    body: String,
    until: Instant,
}

#[derive(Default, Clone, Copy)]
enum TitleRing {
    #[default]
    Idle,
    Waiting(Instant),
    // A message already occupies the card. Preserve the original deadline.
    Confirmed(Instant),
    // A banner can time out or be superseded before ringing stops. Do
    // not allocate another ID (or another haptic) during the same ring.
    Shown,
}

#[derive(Default)]
struct Slot {
    sequence: u32,
    current: Option<Banner>,
    incoming: Option<Incoming>,
    ring: TitleRing,
}

impl Slot {
    fn expire(&mut self, now: Instant) {
        if self.current.as_ref().is_some_and(|b| now >= b.until) {
            self.current = None;
        }
        if self.incoming.as_ref().is_some_and(|c| now >= c.until) {
            self.incoming = None;
        }
    }

    fn active(&self) -> bool {
        self.current.is_some() || self.ringing()
    }

    fn ringing(&self) -> bool {
        self.incoming.is_some() || !matches!(self.ring, TitleRing::Idle)
    }

    fn end_incoming(&mut self) {
        self.incoming = None;
        if matches!(self.current.as_ref().map(|b| &b.source), Some(Source::Call)) {
            self.current = None;
        }
    }

    fn show(&mut self, banner: Banner) {
        self.sequence = self.sequence % i32::MAX as u32 + 1;
        self.current = Some(banner);
    }
}

pub(crate) struct Notices {
    // The per-tick status check needs no lock while idle.
    active: AtomicBool,
    slot: Mutex<Slot>,
}

impl Default for Notices {
    fn default() -> Self {
        // Android can remain on the waiting screen across game restarts.
        // It keeps the last ID and deadline to avoid replaying a dismissed
        // preview on reconnect. Start each game in a fresh sequence.
        Self::with_sequence(super::cues::session_sequence())
    }
}

pub(crate) fn plain(text: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let ch = if ch.is_whitespace() { ' ' } else { ch };
        if ch.is_control()
            || matches!(ch, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            || (ch == ' ' && (out.is_empty() || out.ends_with(' ')))
        {
            continue;
        }
        if out.len() + ch.len_utf8() > max_bytes {
            break;
        }
        out.push(ch);
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

impl Notices {
    fn with_sequence(sequence: u32) -> Self {
        Self {
            active: AtomicBool::new(false),
            slot: Mutex::new(Slot {
                sequence,
                ..Slot::default()
            }),
        }
    }

    // In the title the ringtone can start almost a second before the phone
    // enters state 15. Neither a preview sound nor that state alone is a
    // call signal. Never infer caller, direction or controls from either.
    pub(crate) fn title_ring(&self, state: Option<i32>, cue: Option<Cue>, now: Instant) {
        if cue != Some(Cue::Ring) && !self.active.load(Ordering::Acquire) {
            return;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.expire(now);
        if cue == Some(Cue::End)
            || !matches!(state, Some(-1 | 15))
            || (matches!(slot.ring, TitleRing::Shown | TitleRing::Confirmed(_))
                && state != Some(15))
        {
            slot.ring = TitleRing::Idle;
            if matches!(
                slot.current.as_ref().map(|b| &b.source),
                Some(Source::TitleRing)
            ) {
                slot.current = None;
            }
        } else if slot.incoming.is_none() {
            if cue == Some(Cue::Ring) && matches!(slot.ring, TitleRing::Idle) {
                slot.ring = TitleRing::Waiting(now);
            }
            if let TitleRing::Waiting(start) = slot.ring {
                if now.saturating_duration_since(start) > Duration::from_secs(2) {
                    slot.ring = TitleRing::Idle;
                } else if state == Some(15) {
                    slot.ring = TitleRing::Confirmed(start + Duration::from_secs(10));
                }
            }
            if let TitleRing::Confirmed(until) = slot.ring {
                if now >= until {
                    slot.ring = TitleRing::Shown;
                } else if slot.current.as_ref().is_none_or(|banner| {
                    // Never make the native call wait longer than a default preview.
                    matches!(banner.source, Source::Message { yield_at, .. } if now >= yield_at)
                }) {
                    slot.ring = TitleRing::Shown;
                    slot.show(Banner {
                        source: Source::TitleRing,
                        name: String::new(),
                        body: String::new(),
                        until,
                    });
                }
            }
        }
        self.active.store(slot.active(), Ordering::Release);
    }

    pub(crate) fn receive(&self, topic: &str, payload: &str, now: Instant) {
        self.receive_guarded(topic, payload, now, || {});
    }

    pub(crate) fn receive_guarded(
        &self,
        topic: &str,
        payload: &str,
        now: Instant,
        before_incoming: impl FnOnce(),
    ) {
        if payload.len() > MAX_EVENT || !payload.trim_start().starts_with('{') {
            return;
        }
        let Ok(event) = serde_json::from_str::<Event>(payload) else {
            return;
        };
        if event.id.is_empty()
            || event.id.len() > 64
            || !event
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return;
        }
        let name = plain(&event.name, 64);
        if name.is_empty() {
            return;
        }
        let incoming = event.direction.as_deref() == Some("in");
        let (source, body, duration) = match topic {
            // The public event does not distinguish app notices from SMS.
            NOTIFY | PREVIEW => {
                let body = plain(event.body.as_deref().unwrap_or_default(), 240);
                if body.is_empty() {
                    return;
                }
                let default = Duration::from_secs(4);
                // VISE accepts up to a minute. The handset accepts at most ten seconds.
                let duration = event
                    .duration_ms
                    .as_u64()
                    .filter(|ms| (1..=60_000).contains(ms))
                    .map(|ms| Duration::from_millis(ms.min(10_000)))
                    .unwrap_or(default);
                (
                    Source::Message {
                        yield_at: now + default,
                        vibrate: event.vibrate != false,
                    },
                    body,
                    duration,
                )
            }
            CALL_STARTED if incoming => (Source::Call, String::new(), Duration::from_secs(10)),
            CALL_ENDED if incoming => {
                let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
                // Contact IDs are local to each script. PhoneComms snapshots
                // the name at call start and repeats that same name at end.
                if slot
                    .incoming
                    .as_ref()
                    .is_some_and(|c| c.id == event.id && c.name == name)
                {
                    slot.end_incoming();
                    self.active.store(slot.active(), Ordering::Release);
                }
                return;
            }
            _ => return,
        };
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.expire(now);
        let until = now + duration;
        if matches!(source, Source::Call) {
            // Revoke the first wake before publishing the caller. The
            // callback must not take any locks while the slot is held.
            before_incoming();
            slot.ring = TitleRing::Idle;
            slot.incoming = Some(Incoming {
                id: event.id,
                name: name.clone(),
                until,
            });
        } else if topic == PREVIEW && slot.ringing() {
            // Optional previews never cover an incoming call.
            return;
        }
        slot.show(Banner {
            source,
            name,
            body,
            until,
        });
        self.active.store(true, Ordering::Release);
    }

    /// A live PhoneComms control card replaces that caller's passive preview.
    pub(crate) fn claim_call(&self, name: &str) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.incoming.as_ref().is_some_and(|c| c.name == name) {
            slot.end_incoming();
            self.active.store(slot.active(), Ordering::Release);
        }
    }

    pub(crate) fn clear(&self) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        // VISE is unloading. A native title ring has its own lifetime.
        slot.incoming = None;
        if !matches!(
            slot.current.as_ref().map(|b| &b.source),
            Some(Source::TitleRing)
        ) {
            slot.current = None;
        }
        self.active.store(slot.active(), Ordering::Release);
    }

    fn current<T>(&self, now: Instant, read: impl FnOnce(u32, &Banner) -> T) -> Option<T> {
        if !self.active.load(Ordering::Acquire) {
            return None;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.expire(now);
        self.active.store(slot.active(), Ordering::Release);
        Some(read(slot.sequence, slot.current.as_ref()?))
    }

    pub(crate) fn ringing(&self, now: Instant) -> bool {
        if !self.active.load(Ordering::Acquire) {
            return false;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.expire(now);
        self.active.store(slot.active(), Ordering::Release);
        slot.ringing()
    }

    pub(crate) fn id(&self, now: Instant) -> u32 {
        self.current(now, |id, _| id).unwrap_or(0)
    }

    pub(crate) fn json(&self, now: Instant) -> Value {
        self.current(now, |id, n| {
            let mut notice = json!({
                "id": id,
                "kind": match n.source {
                    Source::Message { .. } => "notice",
                    Source::Call => "call",
                    Source::TitleRing => "ring",
                },
                "name": n.name,
                "body": n.body,
                "remaining_ms": n.until.saturating_duration_since(now).as_millis().clamp(1, 10_000) as u32,
            });
            if matches!(n.source, Source::Message { vibrate: false, .. }) {
                notice["vibrate"] = false.into();
            }
            notice
        }).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str =
        r#"{"id":"contact_one","native_id":1827,"name":"Corner Shop","body":"Open now"}"#;

    #[test]
    fn messages_use_bounded_milliseconds_without_restarting_on_status_reads() {
        let t = Instant::now();
        let mut msg: Value = serde_json::from_str(MESSAGE).unwrap();
        for topic in [NOTIFY, PREVIEW] {
            for (duration, expected) in [
                (json!(2750), 2750),
                (json!(8000), 8000),
                (json!(12000), 10000),
                (json!(60000), 10000),
                (json!(60001), 4000),
                (json!(0), 4000),
                (json!(-1), 4000),
                (json!(2.75), 4000),
                (json!("8000"), 4000),
                (Value::Null, 4000),
                (json!(false), 4000),
            ] {
                let n = Notices::with_sequence(0);
                msg["duration_ms"] = duration;
                n.receive(topic, &msg.to_string(), t);
                let status = n.json(t);
                assert_eq!(status["remaining_ms"], expected);
                assert!(status.get("duration_ms").is_none());
                let end = t + Duration::from_millis(expected);
                assert_eq!(n.json(end - Duration::from_millis(1))["remaining_ms"], 1);
                assert_eq!(n.id(end), 0);
            }
        }
    }

    #[test]
    fn long_previews_do_not_extend_the_wait_for_a_call() {
        let t = Instant::now();
        let n = Notices::with_sequence(0);
        let mut msg: Value = serde_json::from_str(MESSAGE).unwrap();
        msg["duration_ms"] = json!(12000);
        n.receive(PREVIEW, &msg.to_string(), t);
        n.title_ring(Some(15), Some(Cue::Ring), t + Duration::from_secs(1));
        assert_eq!(n.json(t + Duration::from_secs(3))["kind"], "notice");
        let handoff = t + Duration::from_secs(4);
        n.title_ring(Some(15), None, handoff);
        assert_eq!(n.json(handoff)["kind"], "ring");
        assert_eq!(n.json(handoff)["remaining_ms"], 7000);
        n.title_ring(Some(-1), Some(Cue::End), handoff);
        n.receive(NOTIFY, &msg.to_string(), handoff);
        let mut call: Value = serde_json::from_str(CALL).unwrap();
        call["duration_ms"] = json!(100);
        n.receive(CALL_STARTED, &call.to_string(), handoff);
        assert_eq!(n.json(handoff)["kind"], "call");
        assert_eq!(n.json(handoff)["remaining_ms"], 10000);
    }

    #[test]
    fn only_explicit_message_opt_out_suppresses_vibration() {
        let n = Notices::with_sequence(0);
        let t = Instant::now();
        for topic in [NOTIFY, PREVIEW] {
            let mut message: Value = serde_json::from_str(MESSAGE).unwrap();
            message["vibrate"] = false.into();
            n.receive(topic, &message.to_string(), t);
            let status = n.json(t);
            assert_eq!(status["vibrate"], false);
            assert_eq!(status["body"], "Open now");
            assert_eq!(status["remaining_ms"], 4000);
            for mode in [json!(true), json!("false"), Value::Null] {
                message["vibrate"] = mode;
                n.receive(topic, &message.to_string(), t);
                assert!(n.json(t).get("vibrate").is_none());
            }
        }
        let mut call: Value = serde_json::from_str(CALL).unwrap();
        call["vibrate"] = false.into();
        n.receive(CALL_STARTED, &call.to_string(), t);
        assert!(n.json(t).get("vibrate").is_none());
        assert_eq!(n.json(t)["kind"], "call");
    }

    #[test]
    fn optional_previews_never_cover_a_call_and_legacy_guards_expire() {
        let n = Notices::with_sequence(0);
        let t = Instant::now();
        n.receive(PREVIEW, MESSAGE, t);
        assert_eq!(n.json(t)["kind"], "notice");
        n.receive(CALL_STARTED, CALL, t);
        n.receive(PREVIEW, MESSAGE, t);
        assert_eq!(n.json(t)["kind"], "call");
        n.receive(NOTIFY, MESSAGE, t);
        assert_eq!(n.json(t)["kind"], "notice");
        assert!(n.ringing(t + Duration::from_secs(7)));
        let later = t + Duration::from_secs(10);
        assert!(!n.ringing(later));
        n.title_ring(Some(-1), Some(Cue::Ring), later);
        n.receive(PREVIEW, MESSAGE, later);
        assert_eq!(n.id(later), 0);
        n.title_ring(Some(-1), None, later + Duration::from_secs(3));
        assert!(!n.ringing(later + Duration::from_secs(3)));
    }

    #[test]
    fn native_ring_requires_both_recent_audio_and_a_matching_phone_state() {
        let n = Notices::with_sequence(0);
        let now = Instant::now();
        n.title_ring(Some(15), None, now);
        assert_eq!(n.id(now), 0);
        n.title_ring(Some(-1), Some(Cue::Ring), now);
        assert_eq!(n.id(now), 0);
        let active = now + Duration::from_millis(900);
        n.title_ring(Some(15), None, active);
        assert_eq!(
            n.json(active),
            json!({
                "id": 1, "kind": "ring", "name": "", "body": "", "remaining_ms": 9100
            })
        );
        n.title_ring(Some(15), Some(Cue::Ring), active);
        assert_eq!(n.id(active), 1);
        n.title_ring(Some(15), Some(Cue::End), active);
        assert_eq!(n.id(active), 0);
        for exit in [None, Some(-1), Some(5), Some(9)] {
            n.title_ring(Some(15), Some(Cue::Ring), now);
            assert_ne!(n.id(now), 0);
            n.title_ring(exit, None, active);
            assert_eq!(n.id(active), 0);
        }
    }

    #[test]
    fn overlapping_message_leaves_the_remaining_native_ring_once() {
        for message_first in [true, false] {
            let n = Notices::with_sequence(0);
            let t = Instant::now();
            let at = |ms| t + Duration::from_millis(ms);
            if message_first {
                n.receive(NOTIFY, MESSAGE, t);
            }
            n.title_ring(Some(-1), Some(Cue::Ring), at(1000));
            if !message_first {
                n.receive(NOTIFY, MESSAGE, at(1300));
            }
            n.title_ring(Some(15), None, at(1900));
            assert_eq!(n.json(at(2100))["kind"], "notice");
            n.title_ring(Some(15), None, at(5400));
            assert_eq!(n.json(at(5400))["kind"], "ring");
            assert_eq!(n.json(at(5400))["remaining_ms"], 5600);
            n.receive(NOTIFY, MESSAGE, at(5500));
            n.title_ring(Some(15), Some(Cue::Ring), at(9800));
            assert_eq!(n.id(at(9800)), 0);
        }
    }

    #[test]
    fn native_ring_ending_under_a_message_cannot_come_back() {
        let n = Notices::with_sequence(0);
        let t = Instant::now();
        n.receive(NOTIFY, MESSAGE, t);
        n.title_ring(Some(15), Some(Cue::Ring), t);
        n.title_ring(Some(15), Some(Cue::End), t);
        assert_eq!(n.json(t)["kind"], "notice");
        let later = t + Duration::from_secs(5);
        n.title_ring(Some(15), None, later);
        assert_eq!(n.id(later), 0);
    }

    #[test]
    fn title_ring_respects_expiry_without_repeating_a_dismissed_call() {
        let n = Notices::with_sequence(0);
        let now = Instant::now();
        n.receive(NOTIFY, MESSAGE, now);
        let start = now + Duration::from_secs(4);
        // No observer has checked the four-second message since it arrived.
        n.title_ring(Some(15), Some(Cue::Ring), start);
        assert_eq!(n.json(start)["kind"], "ring");
        n.clear(); // VISE unload is independent of native ringing.
        assert_eq!(n.id(start), 2);
        let late = start + Duration::from_secs(11);
        assert_eq!(n.id(late), 0);
        n.title_ring(Some(15), Some(Cue::Ring), late);
        assert_eq!(n.id(late), 0);
        n.title_ring(Some(-1), None, late);
        n.title_ring(Some(15), Some(Cue::Ring), late);
        assert_eq!(n.id(late), 3);
    }

    #[test]
    fn a_preview_or_a_late_sample_cannot_claim_or_replace_a_comms_banner() {
        let n = Notices::with_sequence(0);
        let now = Instant::now();
        for state in [None, Some(9), Some(13), Some(14)] {
            n.title_ring(state, Some(Cue::Ring), now);
            n.title_ring(Some(15), None, now);
            assert_eq!(n.id(now), 0);
        }
        n.title_ring(Some(-1), Some(Cue::Ring), now);
        let late = now + Duration::from_secs(3);
        n.title_ring(Some(15), None, late);
        assert_eq!(n.id(late), 0);
        n.title_ring(Some(-1), Some(Cue::Ring), late);
        n.receive(CALL_STARTED, CALL, late);
        n.title_ring(Some(15), None, late);
        n.title_ring(Some(15), Some(Cue::Ring), late);
        n.title_ring(Some(15), Some(Cue::End), late);
        assert_eq!(n.json(late)["kind"], "call");
        n.receive(CALL_ENDED, END, late);
        n.title_ring(Some(15), None, late);
        assert_eq!(n.id(late), 0);
        n.title_ring(Some(15), Some(Cue::Ring), late);
        n.receive(NOTIFY, MESSAGE, late);
        n.title_ring(None, None, late);
        assert_eq!(n.json(late)["kind"], "notice");
    }
    const CALL: &str = r#"{"id":"contact_one","name":"Corner Shop","direction":"in"}"#;
    const END: &str =
        r#"{"id":"contact_one","name":"Corner Shop","direction":"in","reason":"decline"}"#;

    #[test]
    fn first_preview_after_restart_has_its_own_deadline_and_id() {
        let now = Instant::now();
        let first = Notices::with_sequence(0);
        first.receive(PREVIEW, MESSAGE, now);
        let old_id = first.id(now);
        let later = now + Duration::from_secs(8);
        assert!(first.json(later).is_null());

        let next = Notices::default();
        next.receive(PREVIEW, MESSAGE, later);
        let id = next.id(later);
        assert_ne!(id, old_id);
        assert!((1..=i32::MAX as u32).contains(&id));
        assert_eq!(next.json(later)["remaining_ms"], 4000);
        assert_eq!(next.id(later + Duration::from_secs(1)), id);
    }

    #[test]
    fn only_visible_notifications_are_mirrored_and_expire() {
        let notices = Notices::with_sequence(0);
        let now = Instant::now();
        notices.receive("vise.phone.sms_received", MESSAGE, now);
        assert_eq!(notices.id(now), 0);
        notices.receive(NOTIFY, MESSAGE, now);
        assert_eq!(
            notices.json(now),
            json!({
                "id": 1, "kind": "notice", "name": "Corner Shop", "body": "Open now", "remaining_ms": 4000
            })
        );
        let until = now + Duration::from_secs(4);
        assert_eq!(
            notices.json(until - Duration::from_nanos(1))["remaining_ms"],
            1
        );
        assert_eq!(notices.id(until), 0);
        assert!(notices.json(until).is_null());
    }

    #[test]
    fn first_wake_tracks_call_ownership_even_when_a_text_replaces_the_banner() {
        let notices = Notices::with_sequence(0);
        let now = Instant::now();
        notices.receive(CALL_STARTED, CALL, now);
        notices.receive(NOTIFY, MESSAGE, now);
        notices.receive(CALL_ENDED, &END.replace("contact_one", "other"), now);
        let later = now + Duration::from_secs(5);
        assert!(notices.json(later).is_null());
        assert!(notices.ringing(later));
        notices.receive(CALL_ENDED, END, later);
        assert!(!notices.ringing(later));

        // Missing call_ended cannot strand the first connection.
        notices.receive(CALL_STARTED, CALL, later);
        assert!(!notices.ringing(later + Duration::from_secs(10)));
    }

    #[test]
    fn only_a_matching_incoming_call_ends_the_current_banner() {
        let notices = Notices::with_sequence(0);
        let now = Instant::now();
        let outgoing = CALL.replace("\"in\"", "\"out\"");
        notices.receive(CALL_STARTED, &outgoing, now);
        assert_eq!(notices.id(now), 0);
        notices.receive(CALL_STARTED, CALL, now);
        notices.receive(CALL_ENDED, &outgoing, now);
        notices.receive(CALL_ENDED, &END.replace("contact_one", "other"), now);
        notices.receive(CALL_ENDED, &END.replace("Corner Shop", "Other Shop"), now);
        assert_eq!(
            notices.json(now),
            json!({
                "id": 1, "kind": "call", "name": "Corner Shop", "body": "", "remaining_ms": 10000
            })
        );
        notices.receive(CALL_ENDED, END, now);
        assert_eq!(notices.id(now), 0);
        notices.receive(CALL_STARTED, CALL, now);
        // PhoneComms posts "Missed call" before its call_ended event.
        notices.receive(NOTIFY, MESSAGE, now);
        notices.receive(CALL_ENDED, END, now);
        assert_eq!(notices.id(now), 3);
        notices.clear();
        assert!(notices.json(now).is_null());
        notices.receive(CALL_STARTED, CALL, now);
        assert_eq!(notices.id(now), 4);
        assert_eq!(notices.id(now + Duration::from_secs(10)), 0);
    }

    #[test]
    fn malformed_or_oversized_events_leave_current_notice_intact() {
        let notices = Notices::with_sequence(0);
        let now = Instant::now();
        notices.receive(NOTIFY, MESSAGE, now);
        for payload in [
            "{}",
            "invalid",
            r#"["one","name","body",null]"#,
            r#"{"id":"","name":"Name","body":"Text"}"#,
            r#"{"id":"one","name":"\u0000","body":"Text"}"#,
            r#"{"id":"one","name":"Name","body":"  \u202e "}"#,
            r#"{"id":"one","name":"Name","body":123}"#,
            &format!("{MESSAGE}{}", " ".repeat(MAX_EVENT)),
        ] {
            notices.receive(NOTIFY, payload, now);
        }
        assert_eq!(notices.id(now), 1);
    }

    #[test]
    fn output_is_plain_bounded_utf8_and_uses_positive_local_ids() {
        let notices = Notices::with_sequence(0);
        notices.slot.lock().unwrap().sequence = i32::MAX as u32 - 1;
        let now = Instant::now();
        let payload = json!({
            "id":"a",
            "name": format!("  A\n \t\u{2066}\u{0000}{}", "猫".repeat(80)),
            "body": format!("B\u{202e} {}", "🌤".repeat(65)),
        })
        .to_string();
        notices.receive(NOTIFY, &payload, now);
        let banner = notices.json(now);
        assert_eq!(banner["id"], i32::MAX);
        assert_eq!(banner["name"], format!("A {}", "猫".repeat(20)));
        assert_eq!(banner["body"], format!("B {}", "🌤".repeat(59)));
        notices.receive(NOTIFY, &payload, now);
        assert_eq!(notices.id(now), 1);
    }
}
