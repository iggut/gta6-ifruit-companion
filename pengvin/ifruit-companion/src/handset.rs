#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connected_requires_a_fresh_incoming_call() {
        for end in [None, Some(5), Some(-1), Some(0)] {
            let h = Handset::default();
            let now = Instant::now();
            let observe = |t, state, call| {
                h.sample(t, call, state, vec![], None);
                let mut v = json!({});
                h.write(&mut v);
                v
            };
            let ring = Call {
                object: 37,
                tone: 2,
                name: "Contact".into(),
                icon: 0,
            };
            assert!(observe(now, Some(4), None)["story_call"].is_null());
            let id = observe(now, Some(15), Some(ring.clone()))["game_call"]["id"].clone();
            assert!(id.is_number());
            let ringing_sc = observe(now, Some(15), Some(ring.clone()))["story_call"].clone();
            assert_eq!(ringing_sc["id"], id);
            assert_eq!(ringing_sc["phase"], "ringing");
            assert_eq!(ringing_sc["name"], "Contact");
            assert_eq!(ringing_sc["can_answer"], true);
            assert_eq!(ringing_sc["can_decline"], true);
            assert_eq!(ringing_sc["can_hangup"], false);
            for _ in 0..2 {
                let v = observe(now, Some(4), None);
                assert!(v["game_call"].is_null());
                assert_eq!(v["story_call"]["id"], id);
                assert_eq!(v["story_call"]["phase"], "connected");
                assert_eq!(v["story_call"]["name"], "Contact");
                assert_eq!(v["story_call"]["can_answer"], false);
                assert_eq!(v["story_call"]["can_hangup"], true);
                assert!(!h.permits("ring2", now));
            }
            let epoch = h.epoch();
            assert!(observe(now, end, None)["story_call"].is_null());
            assert!(h.epoch() > epoch);
            assert!(observe(now, Some(4), None)["story_call"].is_null());
            observe(now, Some(15), Some(ring));
            assert!(observe(now + TTL, Some(4), None)["story_call"].is_null());
        }
    }
    #[test]
    fn whatup_emoji_matches_the_game_in_latest_and_batched_texts() {
        let h = Handset::default();
        let text = "Café ~BLIP_EMOJI_SILLY~ ~BLIP_EMOJI_SILLY~ 🙂";
        h.update(
            Instant::now(),
            None,
            vec![("A".into(), "first".into()), ("B".into(), text.into())],
            None,
        );
        let mut v = json!({});
        h.write(&mut v);
        assert_eq!(v["game_message"]["body"], "Café 🙃 🙃 🙂");
        assert_eq!(v["game_messages"][1], v["game_message"]);
    }
    #[test]
    fn native_texts_survive_coalescing_and_expire_independently() {
        let h = Handset::default();
        let now = Instant::now();
        h.update(
            now,
            None,
            vec![("A".into(), "one".into()), ("B".into(), "two".into())],
            None,
        );
        let mut v = json!({});
        h.write(&mut v);
        assert_eq!(v["game_messages"][0]["body"], "one");
        assert_eq!(v["game_messages"][1], v["game_message"]);
        assert_ne!(v["game_messages"][0]["id"], v["game_message"]["id"]);
        h.update(
            now + Duration::from_secs(2),
            None,
            vec![("B".into(), "two".into())],
            None,
        );
        let mut w = json!({});
        h.write(&mut w);
        assert_eq!(w["game_messages"].as_array().unwrap().len(), 3);
        assert_ne!(w["game_message"]["id"], v["game_message"]["id"]);
        h.update(now + Duration::from_secs(8), None, vec![], None);
        let mut last = json!({});
        h.write(&mut last);
        assert_eq!(last["game_message"]["body"], "two");
        assert!(last.get("game_messages").is_none());
        h.update(now + Duration::from_secs(10), None, vec![], None);
        let mut cleared = json!({});
        h.write(&mut cleared);
        assert!(cleared.get("game_message").is_none());
    }

    #[test]
    fn ring_edges_bypass_throttling_and_contact_does_not_restart_audio() {
        let h = Handset::default();
        let start = Instant::now();
        h.update(start, None, vec![], None);
        let ringing = start + Duration::from_millis(30);
        assert!(!h.due(ringing, false));
        assert!(h.due(ringing, true));
        let mut call = Call {
            object: 37,
            tone: 2,
            name: "iFruit".into(),
            icon: 0,
        };
        h.update(ringing, Some(call.clone()), vec![], None);
        assert!(h.permits("ring2", ringing));
        let mut early = json!({});
        h.write(&mut early);
        call.icon = 0x123;
        call.name = "Contact".into();
        h.update(ringing + Duration::from_secs(2), Some(call), vec![], None);
        let mut late = json!({});
        h.write(&mut late);
        assert!(early["game_call"]["id"].is_number());
        assert_eq!(early["game_call"]["id"], late["game_call"]["id"]);
        assert_eq!(late["game_call"]["name"], "Contact");
        let ended = ringing + Duration::from_millis(2020);
        assert!(h.due(ended, true));
        h.update(ended, None, vec![], None);
        assert!(!h.permits("ring2", ended));
    }

    #[test]
    fn stale_events_cannot_authorize_assets() {
        let h = Handset::default();
        let now = Instant::now();
        h.update(
            now,
            Some(Call {
                object: 42,
                name: "Test".into(),
                icon: 0x123,
                tone: 1,
            }),
            vec![],
            None,
        );
        assert!(h.permits("ring1", now));
        assert!(h.permits("0000000000000123", now));
        assert!(!h.permits("ring2", now));
        assert!(!h.permits("ring1", now + Duration::from_secs(4)));
        assert!(!h.permits("../audio.rpf", now));
        h.update(now, None, vec![], None);
        assert!(!h.permits("ring1", now));
    }
    #[test]
    fn speed_needs_two_recent_fixes_and_never_sends_world_coordinates() {
        let h = Handset::default();
        let now = Instant::now();
        let car = |x, id| {
            Some(Vehicle {
                player: [id, 7],
                entity: None,
                position: Some((x, 10.)),
                waypoint: None,
                road: None,
                speed: None,
            })
        };
        let fix = |ms, car| {
            h.update(now + Duration::from_millis(ms), None, vec![], car);
            let mut packet = json!({});
            h.write(&mut packet);
            packet
        };
        assert!(fix(0, car(0., 1))["drive"].get("ground_mps").is_none());
        let p = fix(500, car(5., 1));
        assert_eq!(p["drive"]["ground_mps"], 10.);
        assert_eq!(p["drive"].as_object().unwrap().len(), 3);
        assert_eq!(fix(1000, car(5., 1))["drive"]["ground_mps"], 0.);
        assert!(fix(1500, None).get("drive").is_none());
        for (ms, x, player) in [
            (2000, 6., 1),
            (2500, 7., 2),
            (2550, 7., 2),
            (4000, 9., 2),
            (4500, 500., 2),
            (5000, f32::NAN, 2),
        ] {
            assert!(fix(ms, car(x, player))["drive"].get("ground_mps").is_none());
        }
    }

    #[test]
    fn navigation_is_relative_and_does_not_outlive_the_pin() {
        let h = Handset::default();
        let now = Instant::now();
        let mut car = Vehicle {
            player: [71, 72],
            entity: Some([88, 99]),
            position: Some((42., 55.)),
            waypoint: Some((560., 168.)),
            road: Some(Road {
                remaining: 1718.,
                turn: Some(("right", 494.)),
                then: Some(("left", 70.)),
            }),
            speed: Some(20.),
        };
        h.update(now, None, vec![], Some(car));
        let mut v = json!({});
        h.write(&mut v);
        let d = &v["drive"];
        assert_eq!(d["turn"], "right");
        assert_eq!(d["turn_m"], 494.);
        assert_eq!(d["road_m"], 1718.);
        assert_eq!(d["vehicle_mps"], 20.);
        assert_eq!(d["then"], "left");
        assert_eq!(d["then_m"], 70.);
        assert_eq!(d.as_object().unwrap().len(), 10);
        car.waypoint = None;
        h.update(now, None, vec![], Some(car));
        h.write(&mut v);
        assert!(v["drive"].get("turn").is_none());
        assert!(v["drive"].get("road_m").is_none());
    }

    #[test]
    fn clockwise_driver_bearings() {
        assert_eq!(directions((0., 0.), (100., 0.), 0.), Some((100., 90.)));
        // Game heading is counterclockwise from north, in radians.
        // A northbound waypoint appears on the right when facing west.
        for (heading, expected) in [
            (std::f32::consts::FRAC_PI_2, 90.0),
            (-std::f32::consts::FRAC_PI_2, -90.0),
            (std::f32::consts::PI, 180.0),
        ] {
            let (distance, bearing) = directions((1., 1.), (1., 11.), heading).unwrap();
            assert_eq!(distance, 10.);
            assert!(
                (bearing - expected).abs() < 0.001,
                "{bearing} != {expected}"
            );
        }
        assert_eq!(directions((0., 0.), (f32::NAN, 1.), 0.), None);
    }
    #[test]
    #[ignore = "requires local installation"]
    fn installed_game_media() {
        for n in 1..=10 {
            assert!(
                load(&format!("ring{n}"))
                    .expect("audio")
                    .starts_with(b"OggS")
            );
        }
        for name in [
            "001a3674d21708b0",
            "0027340e90b8dcfc",
            "007ab3cf7ab4b684",
            "00ff600f5f02fd9c",
        ] {
            assert!(load(name).expect(name).starts_with(b"\x89PNG"));
        }
    }
}

use serde_json::{Value, json};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
const TTL: Duration = Duration::from_secs(3);
#[derive(PartialEq, Clone)]
pub(crate) struct Call {
    pub object: u64,
    pub name: String,
    pub icon: u64,
    pub tone: u8,
}
// The identity and coordinates stay on the host. Only relative guidance and
// speed go on the wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Road {
    pub remaining: f32,
    pub turn: Option<(&'static str, f32)>,
    pub then: Option<(&'static str, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vehicle {
    pub player: [u64; 2],
    pub entity: Option<[u64; 2]>,
    pub position: Option<(f32, f32)>,
    pub waypoint: Option<(f32, f32)>,
    pub road: Option<Road>,
    pub speed: Option<f32>,
}
pub(crate) type Drive = Option<Vehicle>;

#[cfg(not(feature = "standalone"))]
fn ground_speed(last: Drive, current: Drive, interval: Duration) -> Option<f32> {
    let (a, b) = (last?, current?);
    // Reject extra samples taken during call transitions, stalls and jumps.
    // A player can change vehicles between polls. Two missing handles
    // still allow estimates on hosts without a vehicle lookup.
    if a.player != b.player || a.entity != b.entity || !(250..=1200).contains(&interval.as_millis())
    {
        return None;
    }
    let ((x, y), (x2, y2)) = (a.position?, b.position?);
    let mps = (x2 - x).hypot(y2 - y) / interval.as_secs_f32();
    (mps <= 120.).then_some(mps)
}

#[derive(Clone)]
struct ConnectedCall {
    id: u32,
    revision: u32,
    name: String,
    icon: u64,
    tone: u8,
    started_at: Instant,
}
#[derive(Default)]
struct State {
    last: Option<Instant>,
    call: Option<Call>,
    connected: Option<ConnectedCall>,
    drive: Drive,
    speed: Option<f32>,
    id: u32,
    call_revision: u32,
    #[cfg(not(feature = "standalone"))]
    message_id: u32,
    messages: std::collections::VecDeque<(Instant, Value)>,
}
#[derive(Default)]
pub(crate) struct Handset {
    data: Mutex<State>,
    epoch: AtomicU64,
}
impl Handset {
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Relaxed)
    }
    #[cfg(not(feature = "standalone"))]
    pub fn due(&self, now: Instant, ring_transition: bool) -> bool {
        ring_transition
            || self
                .data
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .last
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(450))
    }
    #[cfg(not(feature = "standalone"))]
    pub fn tracking_call(&self) -> bool {
        let s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        s.call.is_some() || s.connected.is_some()
    }
    #[cfg(not(feature = "standalone"))]
    pub fn call_snapshot(&self, now: Instant) -> Option<(u32, u32, bool)> {
        let s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if !s.last.is_some_and(|t| now.duration_since(t) < TTL) {
            return None;
        }
        if let Some(c) = &s.connected {
            Some((c.id, c.revision, true))
        } else if s.call.is_some() {
            Some((s.id, s.call_revision, false))
        } else {
            None
        }
    }
    #[cfg(test)]
    pub fn update(
        &self,
        now: Instant,
        call: Option<Call>,
        messages: Vec<(String, String)>,
        drive: Drive,
    ) {
        self.sample(now, call, None, messages, drive);
    }
    #[cfg(not(feature = "standalone"))]
    pub fn sample(
        &self,
        now: Instant,
        call: Option<Call>,
        mobile: Option<i32>,
        messages: Vec<(String, String)>,
        drive: Drive,
    ) {
        let mut s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let active = s.connected.is_some()
            || s.call.is_some()
            || s.drive.is_some()
            || call.is_some()
            || drive.is_some()
            || !messages.is_empty();
        // State 4 alone can also be an outgoing call. Only follow a fresh ring.
        let fresh_prev = s.last.is_some_and(|t| now.duration_since(t) < TTL);
        let prev_ring_object = s.call.as_ref().map(|c| c.object);
        s.connected = if mobile == Some(4) && call.is_none() && fresh_prev {
            if let Some(existing) = s.connected.take() {
                Some(existing)
            } else if let Some(prev) = s.call.clone() {
                s.call_revision = s.call_revision.wrapping_add(1).max(1);
                Some(ConnectedCall {
                    id: s.id,
                    revision: s.call_revision,
                    name: prev.name,
                    icon: prev.icon,
                    tone: prev.tone,
                    started_at: now,
                })
            } else {
                None
            }
        } else {
            None
        };
        if call.as_ref().map(|c| c.object) != prev_ring_object
            || s.last.is_some_and(|t| now.duration_since(t) > TTL)
        {
            s.id = (s.id % 0x7fffffff) + 1;
            s.call_revision = s.call_revision.wrapping_add(1).max(1);
        } else if let (Some(next_c), Some(prev_c)) = (&call, &s.call)
            && (next_c.name != prev_c.name
                || next_c.icon != prev_c.icon
                || next_c.tone != prev_c.tone)
        {
            s.call_revision = s.call_revision.wrapping_add(1).max(1);
        }
        s.speed = s
            .last
            .and_then(|t| ground_speed(s.drive, drive, now.saturating_duration_since(t)));
        s.last = Some(now);
        s.call = call;
        s.drive = drive;
        let expired = s.messages.front().is_some_and(|(t, _)| now >= *t);
        s.messages.retain(|(t, _)| now < *t);
        for (name, body) in messages {
            // WhatUp renders this inline blip as an upside-down smile.
            // Convert after row deduplication so identity stays unchanged.
            let body = body.replace("~BLIP_EMOJI_SILLY~", "🙃");
            s.message_id = (s.message_id % 0x7fffffff) + 1;
            let id = s.message_id;
            if s.messages.len() == 8 {
                s.messages.pop_front();
            }
            s.messages.push_back((
                now + Duration::from_secs(8),
                json!({"id":id,"kind":"sms","name":name,"body":body}),
            ));
        }
        if active || expired {
            self.epoch.fetch_add(1, Ordering::Relaxed);
        }
    }
    pub fn write(&self, v: &mut Value) {
        let now = Instant::now();
        let s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let Some(left) = s.last.and_then(|t| TTL.checked_sub(now.duration_since(t))) else {
            return;
        };
        if let Some(c) = &s.call {
            let icon = format!("{:016x}", c.icon);
            v["game_call"] = json!({"id":s.id,"remaining_ms":left.as_millis() as u64,"name":c.name,"icon":icon,"tone":c.tone});
            v["story_call"] = json!({
                "id": s.id,
                "revision": s.call_revision.max(1),
                "phase": "ringing",
                "name": c.name,
                "icon": icon,
                "tone": c.tone,
                "elapsed_s": 0u64,
                "remaining_ms": left.as_millis() as u64,
                "can_answer": true,
                "can_decline": true,
                "can_hangup": false,
            });
        }
        if let Some(c) = &s.connected {
            let icon = format!("{:016x}", c.icon);
            v["story_call"] = json!({
                "id": c.id,
                "revision": c.revision.max(1),
                "phase": "connected",
                "name": c.name,
                "icon": icon,
                "tone": c.tone,
                "elapsed_s": now.saturating_duration_since(c.started_at).as_secs(),
                "remaining_ms": left.as_millis() as u64,
                "can_answer": false,
                "can_decline": false,
                "can_hangup": true,
            });
        }
        // The watch channel can coalesce snapshots. Preserve recent messages
        // across updates and keep the newest one for single-message clients.
        let mut batch = Vec::new();
        for (t, msg) in &s.messages {
            if *t > now {
                let mut value = msg.clone();
                value["remaining_ms"] = json!(t.duration_since(now).as_millis() as u64);
                batch.push(value);
            }
        }
        if let Some(msg) = batch.last() {
            v["game_message"] = msg.clone();
            if batch.len() > 1 {
                v["game_messages"] = Value::Array(batch);
            }
        }
        if let Some(d) = s.drive {
            let mut vehicle = json!({"vehicle":true, "remaining_ms": left.as_millis() as u64});
            if let Some((distance, bearing)) = d.waypoint {
                vehicle["distance"] = json!(distance);
                vehicle["bearing"] = json!(bearing);
                if let Some(road) = d.road {
                    vehicle["road_m"] = json!(road.remaining);
                    if let Some((turn, ahead)) = road.turn {
                        vehicle["turn"] = json!(turn);
                        vehicle["turn_m"] = json!(ahead);
                        if let Some((then, gap)) = road.then {
                            vehicle["then"] = json!(then);
                            vehicle["then_m"] = json!(gap);
                        }
                    }
                }
            }
            if let Some(speed) = d.speed {
                vehicle["vehicle_mps"] = json!(speed);
            }
            if let Some(speed) = s.speed {
                vehicle["ground_mps"] = json!(speed);
            }
            v["drive"] = vehicle;
        }
    }
    pub fn permits(&self, key: &str, now: Instant) -> bool {
        let s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        s.last.is_some_and(|t| now.duration_since(t) < TTL)
            && (s.call.as_ref().is_some_and(|c| {
                (1..=10).contains(&c.tone) && key == format!("ring{}", c.tone)
                    || !matches!(c.icon, 0 | 0x54632661c87478b8)
                        && key == format!("{:016x}", c.icon)
            }) || s.connected.as_ref().is_some_and(|c| {
                !matches!(c.icon, 0 | 0x54632661c87478b8) && key == format!("{:016x}", c.icon)
            }))
    }
}
#[cfg(not(feature = "standalone"))]
pub(crate) fn directions(
    (x, y): (f32, f32),
    (tx, ty): (f32, f32),
    heading_radians: f32,
) -> Option<(f32, f32)> {
    let dx = tx - x;
    let dy = ty - y;
    let d = dx.hypot(dy);
    // atan2f on recent Linux links to GLIBC_2.43. Use the portable double ABI.
    // The title measures heading counterclockwise in radians. Android
    // expects degrees clockwise relative to the direction of travel.
    let relative = f64::from(dx).atan2(f64::from(dy)) + f64::from(heading_radians);
    let a = relative.to_degrees() as f32;
    (d < 100000. && a.is_finite()).then_some((d, a))
}

#[cfg(any(unix, all(feature = "gallery", not(feature = "standalone"))))]
#[path = "handset_media.rs"]
mod media;
#[cfg(any(unix, all(feature = "gallery", not(feature = "standalone"))))]
pub(super) use media::load;
#[cfg(all(windows, any(not(feature = "gallery"), feature = "standalone")))]
pub(super) fn load(_: &str) -> Option<Vec<u8>> {
    None
}
