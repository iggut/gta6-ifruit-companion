//! A map is produced only while requested by an authenticated standby viewer.
//! Absolute game coordinates require an explicit request for a fresh fix.
//! The title thread validates the exact scene and player pin again before use.
use super::{Bridge, Native, base_addr, copy, gps, host, ptr_ok, u64_at};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

#[path = "gps_roads.rs"]
mod roads;

type Point = (f32, f32);
const DISPLAY: Duration = Duration::from_millis(1600);
const CONFIRM: Duration = Duration::from_secs(6);
const QUEUE: Duration = Duration::from_millis(450);

#[derive(Clone, Copy)]
struct Fix {
    player: [u64; 2],
    position: Point,
    pin: Option<Point>,
    heading: f32,
}
fn valid((x, y): Point) -> bool {
    (-10500.0..=8000.0).contains(&x) && (-9000.0..=10500.0).contains(&y)
}
fn fix(invoke: &Native<'_>) -> Option<Fix> {
    let player @ [a, b] = invoke(0x6471f11ff69d8a77, &[])?;
    if player == [0; 2] {
        return None;
    }
    let xy = |v: u64| (f32::from_bits(v as u32), f32::from_bits((v >> 32) as u32));
    let position = xy(invoke(0x6c660bb25792a0f9, &[a, b, 1])?[0]);
    let heading = -f32::from_bits(invoke(0x91d0aaf83dcf226a, &[a, b])?[0] as u32).to_degrees();
    let pin = if invoke(0x3954a11bdfd4e440, &[])?[0] & 1 != 0 {
        let p = xy(invoke(0x3c0878c4d64cf2f8, &[])?[0]);
        if !valid(p) || p == (0., 0.) {
            return None;
        }
        Some(p)
    } else {
        None
    };
    if !valid(position) || !heading.is_finite() {
        return None;
    }
    Some(Fix {
        player,
        position,
        pin,
        heading: heading.rem_euclid(360.),
    })
}

struct Seen {
    id: u64,
    revision: u32,
    when: Instant,
    fix: Fix,
}
struct Pending {
    id: u64,
    when: Instant,
    fix: Fix,
    target: Option<Point>,
}
#[derive(Default)]
struct State {
    // Stable through pauses, reconnects and pin changes. A new bridge gets
    // a new reference so clients can discard images anchored in an old game.
    origin: Option<(Point, String)>,
    interested: Option<Instant>,
    roads: roads::Roads,
    sampled: Option<(Instant, Fix, Value)>,
    places: Option<(Instant, Vec<Place>)>,
    revision: u32,
    seen: VecDeque<Seen>,
    pending: Option<Pending>,
}
impl State {
    fn reset(&mut self) {
        self.sampled = None;
        self.pending = None;
        self.seen.clear();
    }
}
#[derive(Default)]
pub(crate) struct Map(Mutex<State>);

impl Map {
    pub(crate) fn snapshot(
        &self,
        id: u64,
        now: Instant,
        world: bool,
        tile: Option<[i16; 2]>,
    ) -> Value {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.interested = Some(now);
        let Some((at, fix, mut value)) = s
            .sampled
            .clone()
            .filter(|(t, _, _)| now.saturating_duration_since(*t) < DISPLAY)
        else {
            return json!({"t":"gps","revision":0});
        };
        let revision = s.revision;
        if !s.seen.iter().any(|r| r.id == id && r.revision == revision) {
            if s.seen.len() >= 96 {
                s.seen.pop_front();
            }
            s.seen.push_back(Seen {
                id,
                revision,
                when: at,
                fix,
            });
        }
        value["ttl_ms"] = json!((DISPLAY - now.saturating_duration_since(at)).as_millis());
        value["revision"] = json!(revision);
        // Add this only to the requesting socket's copy. Do not change the
        // common sample, relative waypoint protocol or standby dashboard.
        if world {
            value["world"] = json!(fix.position);
            value["road_step"] = json!(roads::STEP);
            if let Some(key) = tile
                && let Some(bits) = s.roads.request(key, fix.position, now)
            {
                value["roads"] = json!([key[0], key[1], bits]);
            }
        }
        value
    }
    pub(crate) fn queue(
        &self,
        id: u64,
        revision: u32,
        offset: Option<Point>,
        now: Instant,
    ) -> bool {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.pending.is_some()
            || !s
                .sampled
                .as_ref()
                .is_some_and(|(t, _, _)| now.saturating_duration_since(*t) < DISPLAY)
        {
            return false;
        }
        let Some(seen) = s.seen.iter().find(|r| {
            r.id == id && r.revision == revision && now.saturating_duration_since(r.when) < CONFIRM
        }) else {
            return false;
        };
        let fix = seen.fix;
        let target = match offset {
            Some((x, y)) => {
                let target = (fix.position.0 + x, fix.position.1 + y);
                if !valid(target) || target == (0., 0.) {
                    return false;
                }
                Some(target)
            }
            None if fix.pin.is_some() => None,
            _ => return false,
        };
        s.reset();
        s.pending = Some(Pending {
            id,
            when: now,
            fix,
            target,
        });
        true
    }
    pub(crate) fn disconnect(&self, id: u64) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.seen.retain(|r| r.id != id);
        if s.pending.as_ref().is_some_and(|p| p.id == id) {
            s.pending = None;
        }
    }
    pub(crate) fn tick(&self, b: &Bridge, playing: bool, now: Instant, invoke: &Native<'_>) {
        // Never wait on the network thread. A delayed action expires in the queue.
        let Ok(mut s) = self.0.try_lock() else { return };
        let Some(last) = s.interested else { return };
        if !playing
            || now.saturating_duration_since(last) > DISPLAY
            || !b.call_available()
            || b.visible.load(Ordering::Acquire)
            || b.stow_active.load(Ordering::Acquire)
            || !b.ready.load(Ordering::Acquire)
            || b.calls.protected(now)
            || b.notices.ringing(now)
            || crate::server::reverse::active()
        {
            s.reset();
            s.places = None;
            s.interested = None;
            s.roads = roads::Roads::default();
            return;
        }
        if let Some(change) = s.pending.take() {
            if now.saturating_duration_since(change.when) < QUEUE
                && let Some(current) = fix(invoke)
                && current.player == change.fix.player
                && current.pin == change.fix.pin
                && (current.position.0 - change.fix.position.0)
                    .hypot(current.position.1 - change.fix.position.1)
                    < 350.
            {
                // Void natives need no return value. The next fresh read is authoritative.
                if let Some((x, y)) = change.target {
                    invoke(
                        0x43d5f41aed047ff0,
                        &[u64::from(x.to_bits()), u64::from(y.to_bits()), 0, 0],
                    );
                } else {
                    invoke(0xfdf2cbc60573be17, &[]);
                }
            }
            return;
        }
        if let Some((_, previous, _)) = &s.sampled {
            let position = previous.position;
            s.roads.tick(position, now, invoke);
        }
        if s.sampled
            .as_ref()
            .is_some_and(|(t, _, _)| now.saturating_duration_since(*t) < Duration::from_millis(350))
        {
            return;
        }
        let Some(fix) = fix(invoke) else {
            gps::reset();
            s.reset();
            return;
        };
        if let Some((at, prior, _)) = &s.sampled
            && (prior.player != fix.player
                || prior.pin != fix.pin
                || now.saturating_duration_since(*at) >= DISPLAY)
        {
            s.seen.clear();
        }
        let mut line = Vec::new();
        if let Some(goal) = fix.pin {
            gps::read_route(fix.player, fix.position, goal, Some(&mut line));
        } else {
            gps::reset();
        }
        if s.places
            .as_ref()
            .is_none_or(|(t, _)| now.saturating_duration_since(*t) >= Duration::from_secs(5))
        {
            s.places = Some((now, places().unwrap_or_default()));
        }
        let here = fix.position;
        let nearby = nearby(here, &s.places.as_ref().unwrap().1);
        let (origin, tag) = s.origin.get_or_insert_with(|| {
            use std::hash::{BuildHasher, RandomState};
            let id = RandomState::new().hash_one("gps");
            (here, format!("{id:016x}"))
        });
        let offset = [
            (here.0 - origin.0).round() as i32,
            (here.1 - origin.1).round() as i32,
        ];
        let tag = tag.clone();
        let pin = fix
            .pin
            .map(|p| [(p.0 - here.0).round() as i32, (p.1 - here.1).round() as i32]);
        s.revision = s.revision.wrapping_add(1).max(1);
        s.sampled = Some((
            now,
            fix,
            json!({"t":"gps","heading":fix.heading.round() as i32,
            "origin":tag,"offset":offset,"pin":pin,"places":nearby,"route":line}),
        ));
    }
}

struct Place {
    position: Point,
    name: &'static str,
}
fn nearby(here: Point, places: &[Place]) -> Vec<Value> {
    let mut selected: Vec<_> = places
        .iter()
        .map(|place| {
            let x = (place.position.0 - here.0).round() as i32;
            let y = (place.position.1 - here.1).round() as i32;
            (x * x + y * y, place.name, x, y)
        })
        .collect();
    selected.sort_unstable();
    selected.dedup();
    selected
        .into_iter()
        .take(80)
        .map(|(_, name, x, y)| json!({"name":name,"x":x,"y":y}))
        .collect()
}

fn label(sprite: u32, shape: u32) -> Option<&'static str> {
    fn hash(name: &str) -> u32 {
        let mut h = 0u32;
        for byte in name.bytes() {
            h = h.wrapping_add(u32::from(byte));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }
    // Local labels only. No game images, scripts, text or map tiles are exported.
    for (key, name) in [
        ("blip_store_food", "Food"),
        ("blip_store_clothes", "Clothing"),
        ("blip_store_gun", "Weapons"),
        ("blip_garage", "Garage"),
        ("blip_location_bank", "Bank"),
        ("blip_house", "House"),
        ("blip_store_mod_boat", "Boat workshop"),
        ("blip_store_paynspray", "Vehicle respray"),
        ("blip_gas_station", "Fuel"),
        ("blip_store_gas", "Fuel"),
        ("blip_safehouse", "Safehouse"),
        ("blip_hospital", "Hospital"),
        ("blip_store_barber", "Barber"),
        ("blip_store_tattoo", "Tattoo"),
        ("blip_mission_bg", "Mission"),
    ] {
        if sprite == hash(key) {
            return Some(name);
        }
    }
    if shape == hash("blip_mission_bg") {
        Some("Mission")
    } else if shape == hash("blip_location_bg") {
        Some("Shop or activity")
    } else if shape == hash("blip_gang_bg") {
        Some("Landmark")
    } else {
        None
    }
}

// Pool layout and visibility criteria from mavis140/phone-maps src/icons.rs
// (7a4327e, GPL-3.0-or-later). A bounded scan runs only while the map is open.
// Keep world coordinates, blip handles and texture identifiers on the PC.
fn places() -> Option<Vec<Place>> {
    let host = host()?;
    #[cfg(not(windows))]
    if host.title_timestamp() != 0x6af783d4 {
        return None;
    }
    let pool_addr = base_addr() as u64 + 0x7bc6828;
    let pool = u64_at(pool_addr);
    if !ptr_ok(pool) {
        return None;
    }
    let head = copy::<56>(pool)?;
    let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let ptr = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let start = ptr(&head, 0);
    let count = word(&head, 12) as usize;
    let flags = ptr(&head, 40);
    let mask = word(&head, 48);
    if !ptr_ok(start)
        || !ptr_ok(flags)
        || word(&head, 8) != 0x150
        || !(1..=20_000).contains(&count)
        || mask == 0
    {
        return None;
    }
    let mut slots = vec![0; 4 * count];
    if !host.memory().read(flags as usize, &mut slots) {
        return None;
    }
    let mut result = Vec::new();
    for i in 0..count {
        let f = word(&slots, i * 4);
        if f & mask != mask || f >> 31 != 0 {
            continue;
        }
        let Some(b) = copy::<0x150>(start + 0x150 * i as u64) else {
            continue;
        };
        if word(&b, 0x140) != ((i as u32) << 8 | f >> 24)
            || b[0x114] & 1 == 0
            || b[0x14a] != 0
            || word(&b, 0x110) == 0
            || (word(&b, 0x8c) as i32 == -88 && word(&b, 0x90) as i32 == -88)
        {
            continue;
        }
        let position = (
            f32::from_bits(word(&b, 0xd0)),
            f32::from_bits(word(&b, 0xd4)),
        );
        if !valid(position) || position == (0., 0.) {
            continue;
        }
        let Some(pic) = copy::<12>(ptr(&b, 0x128)) else {
            continue;
        };
        let plate = copy::<88>(ptr(&b, 0xe0)).map_or(0, |p| word(&p, 84));
        if let Some(name) = label(word(&pic, 8), plate) {
            result.push(Place { position, name });
        }
    }
    (u64_at(pool_addr) == pool && copy::<56>(pool)? == head).then_some(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Config;
    use std::cell::{Cell, RefCell};

    #[test]
    fn nearby_places_use_local_categories_and_bounded_relative_offsets() {
        assert_eq!(label(0x881d1193, 0), Some("Food"));
        assert_eq!(label(0x3b82b0c7, 0), Some("Clothing"));
        // Static icon IDs documented by Kerosene (kerosene_addon.h) and
        // ViceGarage Boats (port/filter_rules.h).
        assert_eq!(label(0x8a7166bc, 0), Some("Bank"));
        assert_eq!(label(0x9386a142, 0), Some("House"));
        assert_eq!(label(0x79b23f08, 0), Some("Garage"));
        assert_eq!(label(0xb3c891a9, 0), Some("Boat workshop"));
        assert_eq!(label(0x40523e2e, 0), Some("Vehicle respray"));
        assert_eq!(label(0, 0), None);
        let mut places: Vec<_> = (1..=100)
            .rev()
            .map(|i| Place {
                position: (800. + i as f32, 200.),
                name: "Food",
            })
            .collect();
        places.push(Place {
            position: (801., 200.),
            name: "Food",
        });
        let found = nearby((800., 204.), &places);
        assert_eq!(found.len(), 80);
        assert_eq!(found[0], json!({"name":"Food","x":1,"y":-4}));
        assert_eq!(found[79], json!({"name":"Food","x":80,"y":-4}));
    }

    #[test]
    fn a_pin_uses_the_seen_origin_and_only_the_same_live_socket_once() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let now = Instant::now();
        let combine = |x: f32, y: f32| u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32;
        let player = Cell::new([1234, 5678]);
        let x = Cell::new(345.);
        let y = Cell::new(500.);
        let pin = Cell::new(None);
        let actions = RefCell::new(Vec::new());
        let native = |n, args: &[u64]| {
            Some(match n {
                0x6471f11ff69d8a77 => player.get(),
                0x6c660bb25792a0f9 => [combine(x.get(), y.get()), 0],
                0x91d0aaf83dcf226a => [0, 0],
                0x3954a11bdfd4e440 => [u64::from(pin.get().is_some()), 0],
                0x3c0878c4d64cf2f8 => [pin.get()?, 0],
                0x43d5f41aed047ff0 | 0xfdf2cbc60573be17 => {
                    actions.borrow_mut().push((n, args.to_vec()));
                    return None;
                }
                _ => return None,
            })
        };
        let poll = |socket, at| b.gps.snapshot(socket, at, false, None);
        let tick = |ms| {
            b.gps
                .tick(&b, true, now + Duration::from_millis(ms), &native)
        };
        let rev = |at| {
            poll(1, now + Duration::from_millis(at))["revision"]
                .as_u64()
                .unwrap() as u32
        };
        let set = |socket, r, ms| {
            b.gps.queue(
                socket,
                r,
                Some((120., -50.)),
                now + Duration::from_millis(ms),
            )
        };
        assert_eq!(rev(0), 0);
        tick(1);
        let start = poll(1, now + Duration::from_millis(9));
        assert!(start.get("world").is_none());
        let exact = b
            .gps
            .snapshot(1, now + Duration::from_millis(9), true, None);
        assert_eq!(exact["world"], json!([345.0, 500.0]));
        assert!(
            poll(1, now + Duration::from_millis(9))
                .get("world")
                .is_none()
        );
        assert_eq!(start["offset"], json!([0, 0]));
        assert_eq!(start["origin"].as_str().unwrap().len(), 16);
        let r = rev(10);
        assert_ne!(r, 0);
        assert!(!set(2, r, 15));
        assert!(!b.gps.queue(1, r, None, now));
        assert!(!b.gps.queue(1, r, Some((f32::NAN, 3.)), now));
        x.set(348.);
        assert!(set(1, r, 20));
        assert!(!set(1, r, 21));
        tick(40);
        assert_eq!(
            *actions.borrow(),
            vec![(
                0x43d5f41aed047ff0,
                vec![465f32.to_bits() as u64, 450f32.to_bits() as u64, 0, 0]
            )]
        );
        assert!(!set(1, r, 50));
        tick(550);
        let old = rev(560);
        assert!(set(1, old, 565));
        pin.set(Some(combine(500., 400.)));
        tick(570);
        assert_eq!(actions.borrow().len(), 1);
        tick(1090);
        let current = rev(1100);
        let map = poll(1, now + Duration::from_millis(1100));
        assert_eq!(map["pin"], json!([152, -100]));
        assert_eq!(map["origin"], start["origin"]);
        assert_eq!(map["offset"], json!([3, 0]));
        assert!(map.get("player").is_none());
        let exact = b
            .gps
            .snapshot(1, now + Duration::from_millis(1100), true, None);
        assert_eq!(exact["world"], json!([348.0, 500.0]));
        assert_eq!(exact["pin"], map["pin"]);
        assert!(
            b.gps
                .queue(1, current, None, now + Duration::from_millis(1105))
        );
        b.gps.disconnect(1);
        tick(1110);
        assert_eq!(actions.borrow().len(), 1);
        tick(1650);
        assert!(
            b.gps
                .queue(1, rev(1660), None, now + Duration::from_millis(1665))
        );
        tick(1680);
        assert_eq!(actions.borrow().last().unwrap().0, 0xfdf2cbc60573be17);
        tick(2200);
        assert!(set(1, rev(2210), 2220));
        player.set([9999, 5678]);
        tick(2240);
        tick(2750);
        assert!(set(1, rev(2760), 2770));
        b.window_focused.store(false, Ordering::Release);
        tick(2780);
        b.window_focused.store(true, Ordering::Release);
        tick(3310);
        assert_eq!(rev(3320), 0);
        y.set(480.);
        tick(3330);
        let resumed = poll(1, now + Duration::from_millis(3335));
        assert_eq!(resumed["origin"], start["origin"]);
        assert_eq!(resumed["offset"], json!([3, -20]));
        let recent = rev(3340);
        assert!(set(1, recent, 3350));
        tick(3800); // A blocked game tick must not replay an old tap.
        tick(3810);
        let old = rev(3820);
        assert_ne!(old, 0);
        assert!(!set(1, old, 10_000));
        assert_eq!(actions.borrow().len(), 2);
    }
}
