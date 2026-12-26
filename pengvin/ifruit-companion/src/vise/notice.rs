//! Only the current PhoneComms banner lives here. It never owns a screen or
//! input. The status watch holds its local sequence number, not contact data.
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub(super) const NOTIFY: &str = "vise.phone.notify";
pub(super) const CALL_STARTED: &str = "vise.phone.call_started";
pub(super) const CALL_ENDED: &str = "vise.phone.call_ended";
pub(super) const MAX_EVENT: usize = 2048;

#[derive(Deserialize)]
struct Event {
    id: String,
    name: String,
    body: Option<String>,
    direction: Option<String>,
}

struct Banner {
    // Only calls need the original contact ID, to match call_ended.
    caller: Option<String>,
    name: String,
    body: String,
    until: Instant,
}

#[derive(Default)]
struct Slot {
    sequence: u32,
    current: Option<Banner>,
}

#[derive(Default)]
pub(crate) struct Notices {
    // The per-tick status check needs no lock while idle.
    active: AtomicBool,
    slot: Mutex<Slot>,
}

fn plain(text: &str, max_bytes: usize) -> String {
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
    pub(crate) fn receive(&self, topic: &str, payload: &str, now: Instant) {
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
        let (caller, body, seconds) = match topic {
            // The public event does not distinguish app notices from SMS.
            NOTIFY => {
                let body = plain(event.body.as_deref().unwrap_or_default(), 240);
                if body.is_empty() {
                    return;
                }
                (None, body, 4)
            }
            CALL_STARTED if incoming => (Some(event.id), String::new(), 10),
            CALL_ENDED if incoming => {
                let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
                // Contact IDs are local to each script. PhoneComms snapshots
                // the name at call start and repeats that same name at end.
                if slot
                    .current
                    .as_ref()
                    .is_some_and(|n| n.caller.as_ref() == Some(&event.id) && n.name == name)
                {
                    slot.current = None;
                    self.active.store(false, Ordering::Release);
                }
                return;
            }
            _ => return,
        };
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.sequence = slot.sequence % i32::MAX as u32 + 1;
        slot.current = Some(Banner {
            caller,
            name,
            body,
            until: now + Duration::from_secs(seconds),
        });
        self.active.store(true, Ordering::Release);
    }

    pub(super) fn clear(&self) {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.current = None;
        self.active.store(false, Ordering::Release);
    }

    fn current<T>(&self, now: Instant, read: impl FnOnce(u32, &Banner) -> T) -> Option<T> {
        if !self.active.load(Ordering::Acquire) {
            return None;
        }
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let banner = slot.current.as_ref()?;
        if now >= banner.until {
            slot.current = None;
            self.active.store(false, Ordering::Release);
            return None;
        }
        Some(read(slot.sequence, banner))
    }

    pub(crate) fn id(&self, now: Instant) -> u32 {
        self.current(now, |id, _| id).unwrap_or(0)
    }

    pub(crate) fn json(&self, now: Instant) -> Value {
        self.current(now, |id, n| {
            json!({
                "id": id,
                "kind": if n.caller.is_some() { "call" } else { "notice" },
                "name": n.name,
                "body": n.body,
                "remaining_ms": n.until.saturating_duration_since(now).as_millis().clamp(1, 10_000) as u32,
            })
        }).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str =
        r#"{"id":"contact_one","native_id":1827,"name":"Corner Shop","body":"Open now"}"#;
    const CALL: &str = r#"{"id":"contact_one","name":"Corner Shop","direction":"in"}"#;
    const END: &str =
        r#"{"id":"contact_one","name":"Corner Shop","direction":"in","reason":"decline"}"#;

    #[test]
    fn only_visible_notifications_are_mirrored_and_expire() {
        let notices = Notices::default();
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
    fn only_a_matching_incoming_call_ends_the_current_banner() {
        let notices = Notices::default();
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
        let notices = Notices::default();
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
        let notices = Notices::default();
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
