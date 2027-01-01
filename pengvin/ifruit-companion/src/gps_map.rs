// SPDX-License-Identifier: GPL-3.0-or-later
//! A live GPS fix is produced while requested by an authenticated companion viewer
//! (standby or live iFruit when no camera/call/stow/reverse-share is active).
//! Absolute game coordinates require an explicit request for a fresh fix.
//! The title thread validates the exact scene, player, and pin before use.
//!
//! Blip pool layout, map vector geometry, road graph, and BC7 icon decoding
//! adapted from mavis140/phone-maps (7a4327e, GPL-3.0-or-later).
use super::{Bridge, Native, base_addr, copy, gps, host, ptr_ok, u64_at};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

#[path = "gps_icons.rs"]
mod icons;
#[cfg(unix)]
#[path = "map_pressure.rs"]
mod map_pressure;
#[path = "gps_roads.rs"]
mod roads;
#[path = "gps_shapes.rs"]
mod shapes;
#[path = "gps_tiles.rs"]
mod tiles;
#[path = "gps_world.rs"]
mod world;

type Point = (f32, f32);
const DISPLAY: Duration = Duration::from_millis(1600);
const CONFIRM: Duration = Duration::from_secs(6);
const QUEUE: Duration = Duration::from_millis(450);
const SCAN_INTERVAL: Duration = Duration::from_millis(1500);
const TP_TIMEOUT_SEC: f64 = 8.0;
const TP_SETTLE_SEC: f64 = 0.15;
const TP_STATUS_TTL: Duration = Duration::from_secs(2);
const MAX_PLACES: usize = 200;

// Verified GTA VI 1.0.2.1 natives for safe streaming teleport.
const N_PLAYER_PED_ID: u64 = 0x6471f11ff69d8a77;
const N_GET_ENTITY_COORDS: u64 = 0x6c660bb25792a0f9;
const N_GET_ENTITY_HEADING: u64 = 0x91d0aaf83dcf226a;
const N_IS_WAYPOINT_ACTIVE: u64 = 0x3954a11bdfd4e440;
const N_GET_WAYPOINT_COORDS: u64 = 0x3c0878c4d64cf2f8;
const N_SET_NEW_WAYPOINT: u64 = 0x43d5f41aed047ff0;
const N_SET_WAYPOINT_OFF: u64 = 0xfdf2cbc60573be17;
const N_IS_PED_IN_ANY_VEHICLE: u64 = 0xe2da35f466854298;
const N_IS_SCREEN_FADED_IN: u64 = 0x0430b50dc8065bd9;
const N_GET_IS_LOADING_SCREEN_ACTIVE: u64 = 0x6f9a64f38e2b40a7;
const N_IS_PED_RUNNING_MOBILE_PHONE_TASK: u64 = 0x7d0da88ad501ad08;
const N_GET_VEHICLE_PED_IS_USING: u64 = 0xe5d157829f6b52fe;
const N_DOES_ENTITY_EXIST: u64 = 0xd1f0e9882bd42914;
const N_FREEZE_ENTITY_POSITION: u64 = 0x294e68ab82610485;
const N_SET_ENTITY_COORDS_NO_OFFSET: u64 = 0x53e25c7adc65ccae;
const N_SET_ENTITY_VELOCITY: u64 = 0x91692e90e3664484;
const N_PLACE_ENTITY_ON_GROUND_PROPERLY: u64 = 0x6188d2d66a786ec4;
const N_SET_FOCUS_POS_AND_VEL: u64 = 0x99babf1dda091077;
const N_CLEAR_FOCUS: u64 = 0x1b6c104179335083;
const N_REQUEST_COLLISION_AT_COORD: u64 = 0x9d5fcc36f5c8df0e;
const N_IS_LOAD_SCENE_ACTIVE: u64 = 0x3888a0d530ba20af;
const N_LOAD_SCENE_START_SPHERE: u64 = 0x40d0e830aec0755a;
const N_IS_LOAD_SCENE_LOADED: u64 = 0xa3f8f868f6f608e4;
// CRITICAL: Never use NEW_LOAD_SCENE_STOP (0x0027EED4D15D9B32); it does not stop the scene.
const N_LOAD_SCENE_STOP: u64 = 0x63c1863ca574fee6;
const N_IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xad6886e212df34e0;
const N_HAS_COLLISION_LOADED_AT_POS: u64 = 0xec63ba54940423b9;
const N_GET_GROUND_Z_AND_NORMAL: u64 = 0x9ce61954d5d63565;
const N_GET_WATER_HEIGHT_NO_WAVES: u64 = 0x5d9d3fc0230c96f5;
const N_HEIGHT: u64 = 0x12754704d63db404;

#[repr(C, align(16))]
#[derive(Default)]
struct Aligned4([f32; 4]);

#[derive(Clone, Copy)]
struct Fix {
    player: [u64; 2],
    vehicle: Option<[u64; 2]>,
    position: Point,
    pin: Option<Point>,
    heading: f32,
}

fn valid((x, y): Point) -> bool {
    x.is_finite()
        && y.is_finite()
        && (-10500.0..=8000.0).contains(&x)
        && (-9000.0..=10500.0).contains(&y)
}

fn pack_xy(x: f32, y: f32) -> u64 {
    u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32)
}

fn pack_z(z: f32) -> u64 {
    u64::from(z.to_bits())
}

fn fix(invoke: &Native<'_>) -> Option<Fix> {
    let player @ [a, b] = invoke(N_PLAYER_PED_ID, &[])?;
    if player == [0; 2] {
        return None;
    }
    let xy = |v: u64| (f32::from_bits(v as u32), f32::from_bits((v >> 32) as u32));
    let position = xy(invoke(N_GET_ENTITY_COORDS, &[a, b, 1])?[0]);
    let heading = -f32::from_bits(invoke(N_GET_ENTITY_HEADING, &[a, b])?[0] as u32).to_degrees();
    let pin = if invoke(N_IS_WAYPOINT_ACTIVE, &[])?[0] & 1 != 0 {
        let p = xy(invoke(N_GET_WAYPOINT_COORDS, &[])?[0]);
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
    let vehicle =
        if invoke(N_IS_PED_IN_ANY_VEHICLE, &[a, b, 0, 0, 0]).is_some_and(|v| v[0] & 1 != 0) {
            invoke(N_GET_VEHICLE_PED_IS_USING, &[a, b, 0]).filter(|v| *v != [0; 2])
        } else {
            None
        };
    Some(Fix {
        player,
        vehicle,
        position,
        pin,
        heading: heading.rem_euclid(360.),
    })
}

// The phone can lock before the player gets in and stay locked after they
// get out. Track the same player through either edge, even without a pin.
// A direct change between two occupied vehicles is a scene discontinuity.
fn same_trip(previous: Fix, current: Fix, invoke: &Native<'_>) -> bool {
    let [a, b] = current.player;
    previous.player == current.player
        && !matches!((previous.vehicle, current.vehicle), (Some(a), Some(b)) if a != b)
        && (current.position.0 - previous.position.0)
            .hypot(current.position.1 - previous.position.1)
            < 350.
        && previous.pin == current.pin
        && invoke(N_IS_PLAYER_SWITCH_IN_PROGRESS, &[]).is_some_and(|v| v[0] & 1 == 0)
        && invoke(N_GET_IS_LOADING_SCREEN_ACTIVE, &[]).is_some_and(|v| v[0] & 1 == 0)
        && invoke(N_IS_SCREEN_FADED_IN, &[]).is_some_and(|v| v[0] & 1 != 0)
        && invoke(N_IS_PED_RUNNING_MOBILE_PHONE_TASK, &[a, b, 0]).is_some_and(|v| v[0] & 1 == 0)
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

struct TeleportJob {
    id: u64,
    queued_at: Instant,
    last_tick: Instant,
    target: Point,
    origin_player: [u64; 2],
    origin_vehicle: Option<[u64; 2]>,
    started: bool,
    froze: bool,
    load_scene_started: bool,
    load_scene_ready: bool,
    moved: bool,
    fallback_z: f32,
    elapsed_sec: f64,
    settle_sec: f64,
    ready_samples: u8,
}

impl TeleportJob {
    fn cleanup(&mut self, invoke: &Native<'_>) {
        if !self.started {
            return;
        }
        if self.load_scene_started
            || invoke(N_IS_LOAD_SCENE_ACTIVE, &[]).is_some_and(|r| r[0] & 1 != 0)
        {
            let _ = invoke(N_LOAD_SCENE_STOP, &[]);
            self.load_scene_started = false;
        }
        let _ = invoke(N_CLEAR_FOCUS, &[]);
        let entity = self.origin_vehicle.unwrap_or(self.origin_player);
        if self.froze && invoke(N_DOES_ENTITY_EXIST, &entity).is_some_and(|r| r[0] & 1 != 0) {
            let _ = invoke(N_FREEZE_ENTITY_POSITION, &[entity[0], entity[1], 0]);
        }
        self.froze = false;
        self.started = false;
    }

    fn finish(
        mut self,
        invoke: &Native<'_>,
        label: &'static str,
        now: Instant,
    ) -> (&'static str, Instant) {
        self.cleanup(invoke);
        (label, now)
    }
}

#[derive(Default)]
struct Geometry {
    shapes: shapes::Shapes,
    world: world::World,
}

impl Geometry {
    fn open(dir: Option<&std::path::Path>) -> Self {
        let Some(dir) = dir else {
            return Self::default();
        };
        Self {
            shapes: shapes::Shapes::open(&dir.join("shapes.bin")),
            world: world::World::open(&dir.join("roads.bin")),
        }
    }

    fn snapshot(&self) -> Arc<Self> {
        Arc::new(Self {
            shapes: self.shapes.snapshot(),
            world: self.world.snapshot(),
        })
    }

    fn revision(&self) -> u64 {
        (2u64 << 32)
            .wrapping_add(self.shapes.revision)
            .wrapping_add(self.world.revision)
    }

    fn scan(
        &mut self,
        read: shapes::Read<'_>,
        base: usize,
        limit: usize,
        center: Option<Point>,
    ) -> bool {
        let mut root = [0; 8];
        let mut changed = self.shapes.scan(read, base, limit, center) > 0;
        if let Some(addr) = base.checked_add(world::TABLE_ROOT)
            && read(addr, &mut root)
            && let ptr = u64::from_le_bytes(root) as usize
            && ptr > 0xffff
            && let Some(table) = ptr.checked_add(world::TABLE_OFFSET)
        {
            self.world.look(read, table);
            if self.world.waiting() {
                changed |= self.world.read(read, limit * 2) > 0;
            }
        }
        changed
    }

    fn flush(&mut self) {
        self.shapes.flush();
        self.world.flush();
    }
}

#[derive(Default)]
struct MapCache {
    initialized: bool,
    dir: Option<PathBuf>,
    collecting: bool,
    local: Option<Geometry>,
    published: Arc<Geometry>,
    icons: icons::Icons,
    last_scan: Option<Instant>,
    last_sprites: Vec<u32>,
}

impl MapCache {
    fn ensure_init(&mut self) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        if !self.collecting {
            let local = Geometry::open(self.dir.as_deref());
            self.published = local.snapshot();
            self.local = Some(local);
        }
        if let Some(dir) = &self.dir {
            self.icons = icons::Icons::open(&dir.join("icons.bin"));
        }
    }

    fn scan_step(
        &mut self,
        now: Instant,
        read: shapes::Read<'_>,
        base: usize,
        center: Option<(f32, f32)>,
        readback: Option<&dyn Fn(usize) -> Option<Vec<u8>>>,
    ) {
        self.ensure_init();
        if self
            .last_scan
            .is_some_and(|t| now.saturating_duration_since(t) < SCAN_INTERVAL)
        {
            return;
        }
        self.last_scan = Some(now);
        // Windows and thread creation failure keep the bounded tick reader.
        if let Some(local) = &mut self.local
            && local.scan(read, base, 12, center)
        {
            self.published = local.snapshot();
            local.flush();
        }
        let added_icons = if !self.last_sprites.is_empty() {
            let sprites = self.last_sprites.clone();
            let added = self.icons.load(read, base, sprites, readback);
            self.last_sprites.retain(|&s| !self.icons.contains(s));
            added
        } else {
            0
        };
        if added_icons > 0 || self.icons.is_dirty() {
            self.icons.flush();
        }
    }
}

#[derive(Default)]
struct State {
    origin: Option<(Point, String)>,
    interested: Option<Instant>,
    roads: roads::Roads,
    sampled: Option<(Instant, Fix, Value)>,
    read_only: bool,
    last_trace: &'static str,
    places: Option<(Instant, Vec<Place>)>,
    revision: u32,
    seen: VecDeque<Seen>,
    pending: Option<Pending>,
    teleport: Option<TeleportJob>,
    tp_status: Option<(&'static str, Instant)>,
    map_rev: u64,
    tile_rev: u64,
    map_setup: Option<bool>,
    has_tiles: bool,
}

impl State {
    fn trace(&mut self, state: &'static str) {
        static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            std::env::var_os("IFRUIT_GPS_TRACE").is_some_and(|v| v == "1")
        });
        if *ENABLED && self.last_trace != state {
            self.last_trace = state;
            super::log_msg(&format!("iFruit GPS: {state}"));
        }
    }

    fn reset(&mut self) {
        self.sampled = None;
        self.pending = None;
        self.seen.clear();
    }
}

#[derive(Default)]
pub(crate) struct Map {
    state: Mutex<State>,
    cache: Arc<Mutex<MapCache>>,
    tiles: tiles::TileCache,
    #[cfg(unix)]
    worker: Mutex<Option<AtlasWorker>>,
    #[cfg(unix)]
    pressure: Arc<map_pressure::Pressure>,
}

// The pause map can stream distant squares even with no viewer or player
// tick. The worker only reads guarded geometry buffers. All player state,
// icon readback, permissions and native calls remain on the title thread.
#[cfg(unix)]
struct AtlasWorker {
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

#[cfg(unix)]
impl Map {
    pub(crate) fn confirm_exit(&self, host: pengvin_mod::Host, key: u8) -> bool {
        self.pressure.confirm(host, key)
    }

    pub(crate) fn pressure_notice(&self, host: pengvin_mod::Host, pause: Option<u64>) {
        self.pressure.advise(host, pause);
    }

    pub(crate) fn start_atlas(&self, host: pengvin_mod::Host) {
        if host.title_timestamp() != 0x6af783d4 || host.title_base() == 0 {
            return;
        }
        let mut slot = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return;
        }
        let cache = Arc::clone(&self.cache);
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let dir = c.dir.clone();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = Arc::clone(&stop);
        let pressure = Arc::clone(&self.pressure);
        let base = host.title_base();
        let worker = std::thread::Builder::new()
            .name("ifruit-atlas".into())
            .spawn(move || {
                let read = |at: usize, buf: &mut [u8]| host.memory().read(at, buf);
                let mut g = Geometry::open(dir.as_deref());
                let trace = std::env::var_os("IFRUIT_GPS_TRACE").is_some_and(|v| v == "1");
                let publish = |g: &Geometry| {
                    let snapshot = g.snapshot();
                    cache.lock().unwrap_or_else(|e| e.into_inner()).published = snapshot;
                    if trace {
                        host.log(
                            pengvin_mod::LogLevel::Info,
                            &format!(
                                "iFruit atlas: layers {:?}, regions {}",
                                g.shapes.counts(),
                                g.world.count()
                            ),
                        );
                    }
                };
                publish(&g);
                // A pause-map sweep can expose hundreds of squares at once.
                // Share each validated batch immediately, but coalesce disk writes.
                let mut pending_since = None;
                let mut gate = map_pressure::Gate::default();
                let mut last_stall = None::<Instant>;
                while !done.load(Ordering::Acquire) {
                    let low_memory = gate.check();
                    if !low_memory && map_pressure::Gate::stalled() {
                        last_stall = Some(Instant::now());
                    }
                    let low = low_memory
                        || last_stall.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
                    if pressure.set(low, gate.pinched) {
                        host.log(
                            pengvin_mod::LogLevel::Info,
                            if low {
                                "iFruit atlas: resource pressure, pausing collection"
                            } else {
                                "iFruit atlas: resuming collection"
                            },
                        );
                    }
                    if low {
                        std::thread::park_timeout(Duration::from_millis(500));
                        continue;
                    }
                    let changed =
                        g.scan(&read, base, if g.shapes.complete() { 8 } else { 32 }, None);
                    if changed {
                        publish(&g);
                        pending_since.get_or_insert_with(Instant::now);
                    }
                    if pending_since
                        .is_some_and(|t| !changed && t.elapsed() >= Duration::from_secs(3))
                        && !map_pressure::Gate::stalled()
                    {
                        g.flush();
                        pending_since = None;
                    }
                    std::thread::park_timeout(if changed {
                        Duration::from_millis(100)
                    } else {
                        SCAN_INTERVAL
                    });
                }
                g.flush();
            });
        match worker {
            Ok(thread) => {
                c.collecting = true;
                c.local = None;
                *slot = Some(AtlasWorker { stop, thread });
            }
            Err(_) => host.log(
                pengvin_mod::LogLevel::Warn,
                "iFruit atlas: using tick fallback",
            ),
        }
    }

    pub(crate) fn stop_atlas(&self) {
        if let Some(worker) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            worker.stop.store(true, Ordering::Release);
            worker.thread.thread().unpark();
            let _ = worker.thread.join();
        }
    }
}

impl Map {
    pub(crate) fn set_cache_dir(&self, dir: PathBuf) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if c.dir.is_none() {
            c.dir = Some(dir);
            c.initialized = false;
        }
    }

    pub(crate) fn render_tile(&self, z: i32, x: i32, y: i32) -> Option<Vec<u8>> {
        if !tiles::valid_key(z, x, y) {
            return None;
        }
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.ensure_init();
        let g = Arc::clone(&c.published);
        drop(c);
        self.tiles
            .render(g.revision(), (z, x, y), &g.shapes, &g.world)
    }

    pub(crate) fn render_icon(&self, sprite_hex: &str) -> Option<Vec<u8>> {
        let sprite = icons::parse_sprite_hex(sprite_hex)?;
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.ensure_init();
        c.icons.png(sprite)
    }

    pub(crate) fn snapshot(
        &self,
        id: u64,
        now: Instant,
        world: bool,
        tile: Option<[i16; 2]>,
    ) -> Value {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.interested = Some(now);
        let Some((at, fix, mut value)) = s
            .sampled
            .clone()
            .filter(|(t, _, _)| now.saturating_duration_since(*t) < DISPLAY)
        else {
            return json!({"t":"gps","revision":0});
        };
        let revision = s.revision;
        // Only a revision delivered while writable can authorize a change.
        if s.read_only {
            value["read_only"] = json!(true);
        } else if !s.seen.iter().any(|r| r.id == id && r.revision == revision) {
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
        value["map_rev"] = json!(s.map_rev);
        value["has_tiles"] = json!(s.has_tiles);
        if s.teleport.is_some() {
            value["teleport_state"] = json!("loading");
        } else if let Some((label, when)) = s.tp_status
            && now.saturating_duration_since(when) < TP_STATUS_TTL
        {
            value["teleport_state"] = json!(label);
        }
        if world {
            value["world"] = json!(fix.position);
            if s.tile_rev != 0 {
                value["tile_rev"] = json!(s.tile_rev);
            }
            if let Some(setup) = s.map_setup {
                value["map_bounds"] = json!(shapes::OVERVIEW);
                value["map_setup"] = json!(setup);
            }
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
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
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
        // Revoke edit permissions immediately, but keep the live fix. Entry
        // can interrupt the command before the title has a chance to apply it.
        s.seen.clear();
        s.read_only = true;
        s.pending = Some(Pending {
            id,
            when: now,
            fix,
            target,
        });
        true
    }

    pub(crate) fn queue_teleport(
        &self,
        id: u64,
        revision: u32,
        offset: Point,
        now: Instant,
    ) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.teleport.is_some()
            || !s
                .sampled
                .as_ref()
                .is_some_and(|(t, _, _)| now.saturating_duration_since(*t) < DISPLAY)
        {
            return false;
        }
        let Some(seen_fix) = s
            .seen
            .iter()
            .find(|r| {
                r.id == id
                    && r.revision == revision
                    && now.saturating_duration_since(r.when) < CONFIRM
            })
            .map(|r| r.fix)
        else {
            return false;
        };
        let target = (
            seen_fix.position.0 + offset.0,
            seen_fix.position.1 + offset.1,
        );
        if !valid(target) || target == (0., 0.) {
            return false;
        }
        s.tp_status = None;
        s.teleport = Some(TeleportJob {
            id,
            queued_at: now,
            last_tick: now,
            target,
            origin_player: seen_fix.player,
            origin_vehicle: seen_fix.vehicle,
            started: false,
            froze: false,
            load_scene_started: false,
            load_scene_ready: false,
            moved: false,
            fallback_z: 120.0,
            elapsed_sec: 0.0,
            settle_sec: 0.0,
            ready_samples: 0,
        });
        true
    }

    pub(crate) fn disconnect(&self, id: u64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.seen.retain(|r| r.id != id);
        if s.pending.as_ref().is_some_and(|p| p.id == id) {
            s.pending = None;
        }
        if let Some(tp) = s.teleport.as_mut()
            && tp.id == id
        {
            // Force immediate cancellation + cleanup on the next title tick.
            tp.elapsed_sec = TP_TIMEOUT_SEC + 10.0;
            tp.id = 0;
        }
    }

    pub(crate) fn tick(
        &self,
        b: &Bridge,
        playing: bool,
        game_focused: bool,
        now: Instant,
        invoke: &Native<'_>,
    ) {
        let Ok(mut s) = self.state.try_lock() else {
            return;
        };
        // Do not call b.call_available(): that requires !has_viewer(), which blocks
        // GPS whenever the live iFruit phone screen is open.
        if s.interested.is_none() && s.teleport.is_none() {
            return;
        }
        let blocked = if !playing {
            Some("gameplay unavailable")
        } else if !game_focused || b.stopping.load(Ordering::Acquire) {
            Some("unfocused or stopping")
        } else if b.stow_active.load(Ordering::Acquire) {
            Some("stowing")
        } else if b.camera_active.load(Ordering::Acquire)
            || b.cell_cam_active.load(Ordering::Acquire)
        {
            Some("camera")
        } else if b.calls.protected(now) || b.notices.ringing(now) {
            Some("call")
        } else if crate::server::reverse::active() {
            Some("Android tile")
        } else {
            None
        };
        // The input gate also closes when the handset cannot be raised. Keep
        // validating it for commands, independently of the actual game window.
        let read_only =
            !b.ready.load(Ordering::Acquire) || !b.window_focused.load(Ordering::Acquire);

        // Always finish or cleanly unwind any active teleport even if guards drop.
        if let Some(tp) = s.teleport.take() {
            if blocked.is_some() || read_only {
                s.tp_status = Some(tp.finish(invoke, "cancelled", now));
            } else if let Some(keep) = advance_teleport(tp, now, invoke, &mut s.tp_status) {
                s.teleport = Some(keep);
            }
        }

        let Some(last) = s.interested else { return };
        let blocked = blocked.or_else(|| {
            if now.saturating_duration_since(last) > DISPLAY {
                Some("polling expired")
            } else if read_only
                && !s
                    .sampled
                    .as_ref()
                    .is_some_and(|(at, _, _)| now.saturating_duration_since(*at) < DISPLAY)
            {
                Some("handset unavailable")
            } else {
                None
            }
        });
        if let Some(reason) = blocked {
            s.trace(reason);
            s.reset();
            s.places = None;
            s.interested = None;
            s.roads = roads::Roads::default();
            return;
        }
        let had_pending = s.pending.is_some();
        if read_only {
            s.pending = None;
            s.seen.clear();
        }
        if let Some(change) = s.pending.take()
            && now.saturating_duration_since(change.when) < QUEUE
            && let Some(current) = fix(invoke)
            && current.player == change.fix.player
            && current.vehicle == change.fix.vehicle
            && current.pin == change.fix.pin
            && (current.position.0 - change.fix.position.0)
                .hypot(current.position.1 - change.fix.position.1)
                < 350.
        {
            if let Some((x, y)) = change.target {
                invoke(
                    N_SET_NEW_WAYPOINT,
                    &[u64::from(x.to_bits()), u64::from(y.to_bits()), 0, 0],
                );
            } else {
                invoke(N_SET_WAYPOINT_OFF, &[]);
            }
        }
        if let Some((_, previous, _)) = &s.sampled {
            let position = previous.position;
            s.roads.tick(position, now, invoke);
        }
        // Incrementally refresh local map geometry, road graph, and icon sprite cache.
        if let Some(h) = host() {
            #[cfg(not(windows))]
            let ok = h.title_timestamp() == 0x6af783d4;
            #[cfg(windows)]
            let ok = true;
            if ok && let Ok(mut cache) = self.cache.try_lock() {
                let reader = |at: usize, buf: &mut [u8]| h.memory().read(at, buf);
                let center = s.sampled.as_ref().map(|(_, f, _)| f.position);
                let base = base_addr();
                #[cfg(windows)]
                let rb = |tex_ptr: usize| {
                    let call = |addr: usize, args: &[u64]| {
                        // SAFETY: vodka_readback_bc7 verifies Vodka's replaced entry,
                        // TLS/gctx state, and texture flags before invoking.
                        unsafe { h.memory().call_win64(addr, args) }
                    };
                    let log_once = |msg: &str| crate::log(msg);
                    icons::vodka_readback_bc7(&reader, base, tex_ptr, &call, &log_once)
                };
                #[cfg(windows)]
                let readback: Option<&dyn Fn(usize) -> Option<Vec<u8>>> = Some(&rb);
                #[cfg(not(windows))]
                let readback: Option<&dyn Fn(usize) -> Option<Vec<u8>>> = None;
                #[cfg(unix)]
                let scan = !self.pressure.active();
                #[cfg(not(unix))]
                let scan = true;
                if scan {
                    cache.scan_step(now, &reader, base, center, readback);
                }
                let g = &cache.published;
                s.tile_rev = g.revision();
                s.map_rev = s.tile_rev.wrapping_add(cache.icons.revision);
                s.has_tiles = !g.shapes.is_empty() || g.world.count() > 0;
                s.map_setup = cache.collecting.then(|| !g.shapes.complete());
            }
        }
        // Sample immediately on both transitions. A read-only revision must
        // never become writable, even when a lockout lasts just one tick.
        if !had_pending
            && s.read_only == read_only
            && s.sampled.as_ref().is_some_and(|(t, _, _)| {
                now.saturating_duration_since(*t) < Duration::from_millis(350)
            })
        {
            return;
        }
        let Some(fix) = fix(invoke) else {
            s.trace("invalid fix");
            gps::reset();
            s.reset();
            return;
        };
        if read_only
            && !s
                .sampled
                .as_ref()
                .is_some_and(|(_, prior, _)| same_trip(*prior, fix, invoke))
        {
            s.trace("trip interrupted");
            gps::reset();
            s.reset();
            return;
        }
        s.read_only = read_only;
        s.trace(if read_only {
            "navigation read-only"
        } else {
            "live"
        });
        if let Some((at, prior, _)) = &s.sampled
            && (prior.player != fix.player
                || prior.vehicle != fix.vehicle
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
            let found = places().unwrap_or_default();
            if let Ok(mut cache) = self.cache.try_lock() {
                cache.last_sprites = found
                    .iter()
                    .map(|p| p.sprite)
                    .filter(|&sp| sp != 0)
                    .collect();
            }
            s.places = Some((now, found));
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
            json!({
                "t": "gps",
                "heading": fix.heading.round() as i32,
                "origin": tag,
                "offset": offset,
                "pin": pin,
                "places": nearby,
                "route": line,
            }),
        ));
    }
}

fn advance_teleport(
    mut tp: TeleportJob,
    now: Instant,
    invoke: &Native<'_>,
    status: &mut Option<(&'static str, Instant)>,
) -> Option<TeleportJob> {
    if tp.id == 0 {
        *status = Some(tp.finish(invoke, "cancelled", now));
        return None;
    }
    let dt = now
        .saturating_duration_since(tp.last_tick)
        .as_secs_f64()
        .clamp(0.0, 0.25);
    tp.last_tick = now;

    // Navigation follows the player across seat changes. A confirmed move
    // must instead stay bound to the entity shown at confirmation, including
    // the time spent waiting for the destination to stream in.
    let ped = tp.origin_player;
    let entity = tp.origin_vehicle.unwrap_or(ped);
    if invoke(N_PLAYER_PED_ID, &[]) != Some(ped)
        || invoke(N_GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0])
            != Some(tp.origin_vehicle.unwrap_or([0; 2]))
        || !invoke(N_DOES_ENTITY_EXIST, &entity).is_some_and(|v| v[0] & 1 != 0)
    {
        *status = Some(tp.finish(invoke, "cancelled", now));
        return None;
    }

    if !tp.started {
        if now.saturating_duration_since(tp.queued_at) > CONFIRM {
            *status = Some(tp.finish(invoke, "cancelled", now));
            return None;
        }
        if invoke(N_IS_PLAYER_SWITCH_IN_PROGRESS, &[]).is_some_and(|r| r[0] & 1 != 0) {
            *status = Some(tp.finish(invoke, "cancelled", now));
            return None;
        }
        tp.started = true;

        if let Some(h) = invoke(
            N_HEIGHT,
            &[
                u64::from(tp.target.0.to_bits()),
                u64::from(tp.target.1.to_bits()),
            ],
        ) {
            let hz = f32::from_bits(h[0] as u32);
            if hz.is_finite() && hz > -100.0 && hz < 2000.0 {
                tp.fallback_z = hz
                    + if tp.origin_vehicle.is_some() {
                        1.5
                    } else {
                        1.0
                    };
            }
        }
        let _ = invoke(N_FREEZE_ENTITY_POSITION, &[entity[0], entity[1], 1]);
        tp.froze = true;

        let focus_z = tp.fallback_z.max(50.0);
        let xy = pack_xy(tp.target.0, tp.target.1);
        let _ = invoke(N_SET_FOCUS_POS_AND_VEL, &[xy, pack_z(focus_z), 0, 0]);
        let _ = invoke(N_REQUEST_COLLISION_AT_COORD, &[xy, pack_z(focus_z)]);
        if invoke(N_IS_LOAD_SCENE_ACTIVE, &[]).is_some_and(|r| r[0] & 1 != 0) {
            let _ = invoke(N_LOAD_SCENE_STOP, &[]);
        }
        let started_scene = invoke(
            N_LOAD_SCENE_START_SPHERE,
            &[xy, pack_z(focus_z), u64::from(60.0f32.to_bits()), 0],
        )
        .is_some_and(|r| r[0] & 1 != 0);
        tp.load_scene_started = started_scene;
        tp.load_scene_ready = !started_scene;
        return Some(tp);
    }

    tp.elapsed_sec += dt;

    if tp.moved {
        tp.settle_sec += dt;
        if tp.settle_sec >= TP_SETTLE_SEC {
            *status = Some(tp.finish(invoke, "done", now));
            return None;
        }
        return Some(tp);
    }

    let xy = pack_xy(tp.target.0, tp.target.1);
    if tp.elapsed_sec >= TP_TIMEOUT_SEC {
        let _ = invoke(
            N_SET_ENTITY_COORDS_NO_OFFSET,
            &[entity[0], entity[1], xy, pack_z(tp.fallback_z), 0, 0, 0, 0],
        );
        let _ = invoke(N_SET_ENTITY_VELOCITY, &[entity[0], entity[1], 0, 0]);
        let _ = invoke(N_PLACE_ENTITY_ON_GROUND_PROPERLY, &entity);
        tp.moved = true;
        tp.settle_sec = 0.0;
        return Some(tp);
    }

    let _ = invoke(N_REQUEST_COLLISION_AT_COORD, &[xy, pack_z(1000.0)]);
    let _ = invoke(N_REQUEST_COLLISION_AT_COORD, &[xy, pack_z(25.0)]);

    if tp.load_scene_started && !tp.load_scene_ready {
        if invoke(N_IS_LOAD_SCENE_LOADED, &[]).is_some_and(|r| r[0] & 1 != 0)
            || tp.elapsed_sec >= 2.5
        {
            tp.load_scene_ready = true;
        } else {
            return Some(tp);
        }
    }

    let mut gz = 0.0f32;
    let mut normal = Aligned4::default();
    let got_ground = invoke(
        N_GET_GROUND_Z_AND_NORMAL,
        &[
            xy,
            pack_z(1000.0),
            (&mut gz as *mut f32) as usize as u64,
            (&mut normal as *mut Aligned4) as usize as u64,
        ],
    )
    .is_some_and(|r| r[0] & 1 != 0)
        && gz.is_finite()
        && gz >= -150.0;

    if !got_ground {
        if tp.elapsed_sec >= 1.2 {
            const SWEEP: [f32; 3] = [40.0, 8.0, 140.0];
            let band = ((tp.elapsed_sec / 1.5) as usize) % SWEEP.len();
            let low_z = SWEEP[band];
            let _ = invoke(N_SET_FOCUS_POS_AND_VEL, &[xy, pack_z(low_z), 0, 0]);
            let _ = invoke(N_REQUEST_COLLISION_AT_COORD, &[xy, pack_z(low_z)]);
        }
        return Some(tp);
    }

    // Lift above water surface so river/canal/ocean points never drop to the seabed.
    let mut surface_z = gz;
    let mut on_water = false;
    for ref_z in [gz + 3.0, gz.max(0.0) + 40.0] {
        let mut water_buf = Aligned4::default();
        if invoke(
            N_GET_WATER_HEIGHT_NO_WAVES,
            &[
                xy,
                pack_z(ref_z),
                (&mut water_buf as *mut Aligned4) as usize as u64,
            ],
        )
        .is_some_and(|r| r[0] & 1 != 0)
        {
            let w = water_buf.0[0];
            if w.is_finite() && w > gz + 0.3 && w < gz + 80.0 && w > -20.0 && w < 300.0 {
                surface_z = w;
                on_water = true;
                break;
            }
        }
    }
    if !on_water && gz < -0.5 {
        surface_z = 0.0;
        on_water = true;
    }
    let lift = if tp.origin_vehicle.is_some() {
        1.2
    } else if on_water {
        0.5
    } else {
        0.6
    };
    let land_z = surface_z + lift;

    if invoke(N_HAS_COLLISION_LOADED_AT_POS, &[xy, pack_z(land_z)]).is_some_and(|r| r[0] & 1 == 0) {
        tp.ready_samples = 0;
        return Some(tp);
    }
    tp.ready_samples = tp.ready_samples.saturating_add(1);
    if tp.ready_samples < 3 || tp.elapsed_sec < 0.2 {
        return Some(tp);
    }

    let _ = invoke(
        N_SET_ENTITY_COORDS_NO_OFFSET,
        &[entity[0], entity[1], xy, pack_z(land_z), 0, 0, 0, 0],
    );
    let _ = invoke(N_SET_ENTITY_VELOCITY, &[entity[0], entity[1], 0, 0]);
    if !on_water {
        let _ = invoke(N_PLACE_ENTITY_ON_GROUND_PROPERLY, &entity);
    }
    tp.moved = true;
    tp.settle_sec = 0.0;
    Some(tp)
}

#[derive(Clone)]
struct Place {
    position: Point,
    name: &'static str,
    sprite: u32,
    plate: [u8; 3],
    glyph: [u8; 3],
    shape: u8,
    layer: u8,
    scale: f32,
    small_below: f32,
    hidden_below: f32,
}

fn nearby(here: Point, places: &[Place]) -> Vec<Value> {
    let mut selected: Vec<_> = places
        .iter()
        .map(|place| {
            let x = (place.position.0 - here.0).round() as i32;
            let y = (place.position.1 - here.1).round() as i32;
            (x * x + y * y, x, y, place)
        })
        .collect();
    selected.sort_by_key(|(d, x, y, p)| (*d, p.name, *x, *y));
    selected.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2 && a.3.sprite == b.3.sprite);
    selected
        .into_iter()
        .take(MAX_PLACES)
        .map(|(_, x, y, p)| {
            json!({
                "name": p.name,
                "x": x,
                "y": y,
                "sprite": format!("{:08x}", p.sprite),
                "plate": p.plate,
                "glyph": p.glyph,
                "shape": p.shape,
                "layer": p.layer,
                "scale": p.scale,
                "small_below": p.small_below,
                "hidden_below": p.hidden_below,
            })
        })
        .collect()
}

fn label(sprite: u32, shape: u32) -> Option<&'static str> {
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
        ("blip_police", "Police"),
        ("blip_stripclub", "Nightlife"),
        ("blip_club", "Nightclub"),
        ("blip_bar", "Bar"),
        ("blip_cinema", "Cinema"),
        ("blip_airport", "Airfield"),
        ("blip_helipad", "Helipad"),
        ("blip_marina", "Marina"),
        ("blip_dock", "Dock"),
        ("blip_pawn", "Pawnshop"),
        ("blip_jewel", "Jeweller"),
        ("blip_liquor", "Liquor store"),
        ("blip_store_liquor", "Liquor store"),
        ("blip_store_mod", "Mod shop"),
        ("blip_gym", "Gym"),
        ("blip_mission_bg", "Mission"),
    ] {
        if sprite == icons::name_hash(key) {
            return Some(name);
        }
    }
    if shape == icons::name_hash("blip_mission_bg") {
        Some("Mission")
    } else if shape == icons::name_hash("blip_location_bg") {
        Some("Shop or activity")
    } else if shape == icons::name_hash("blip_gang_bg") {
        Some("Landmark")
    } else if sprite != 0 {
        Some("Point of interest")
    } else {
        None
    }
}

fn carrier_offset(carrier: u64) -> Option<Point> {
    const BESIDE: u64 = 0x6286b0;
    let c = copy::<16>(carrier)?;
    let vtable = u64::from_le_bytes(c[0..8].try_into().unwrap());
    let func_ptr = u64_at(vtable.checked_add(0x30)?);
    if func_ptr != (base_addr() as u64).checked_add(BESIDE)? {
        return None;
    }
    let dx = f32::from_bits(u32::from_le_bytes(c[8..12].try_into().unwrap()));
    let dy = f32::from_bits(u32::from_le_bytes(c[12..16].try_into().unwrap()));
    (dx.is_finite() && dy.is_finite() && dx.abs() < 2000. && dy.abs() < 2000.).then_some((dx, dy))
}

fn zoom_rule(rule_ptr: u64) -> Option<(f32, f32)> {
    let target = u64_at(rule_ptr);
    let step = copy::<12>(target)?;
    let word = |i: usize| u32::from_le_bytes(step[i..i + 4].try_into().unwrap());
    let small = f32::from_bits(word(4));
    let hidden = f32::from_bits(word(8));
    (word(0) != 0 && (0.0..=1.0).contains(&small) && (0.0..=small).contains(&hidden))
        .then_some((small, hidden))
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
    let square = icons::name_hash("blip_location_bg");
    let octagon = icons::name_hash("blip_gang_bg");
    let circle = icons::name_hash("blip_mission_bg");
    let mut rules = std::collections::HashMap::<u64, (f32, f32)>::new();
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
        let base_pos = (
            f32::from_bits(word(&b, 0xd0)),
            f32::from_bits(word(&b, 0xd4)),
        );
        if base_pos == (0., 0.) {
            continue;
        }
        let delta = carrier_offset(ptr(&b, 0xb0)).unwrap_or((0., 0.));
        let position = (base_pos.0 + delta.0, base_pos.1 + delta.1);
        if !valid(position) {
            continue;
        }
        let Some(pic) = copy::<12>(ptr(&b, 0x128)) else {
            continue;
        };
        let sprite = word(&pic, 8);
        if sprite == 0 {
            continue;
        }
        let plate_hash = copy::<88>(ptr(&b, 0xe0)).map_or(0, |p| word(&p, 84));
        let shape = if plate_hash == square {
            1
        } else if plate_hash == octagon {
            2
        } else if plate_hash == circle {
            3
        } else {
            0
        };
        let rule_ptr = ptr(&b, 0x138);
        let (small_below, hidden_below) = *rules
            .entry(rule_ptr)
            .or_insert_with(|| zoom_rule(rule_ptr).unwrap_or((0.0, 0.0)));
        let raw_scale = f32::from_bits(word(&b, 0xe8));
        let scale = if (0.1..=10.0).contains(&raw_scale) {
            raw_scale
        } else {
            1.0
        };
        if let Some(name) = label(sprite, plate_hash) {
            result.push(Place {
                position,
                name,
                sprite,
                plate: [b[0xf4], b[0xf5], b[0xf6]],
                glyph: [b[0xf0], b[0xf1], b[0xf2]],
                shape,
                layer: b[0x119],
                scale,
                small_below,
                hidden_below,
            });
        }
    }
    (u64_at(pool_addr) == pool && copy::<56>(pool)? == head).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Config;
    use std::cell::{Cell, RefCell};

    fn test_place(x: f32, y: f32, name: &'static str, sprite: u32) -> Place {
        Place {
            position: (x, y),
            name,
            sprite,
            plate: [255, 218, 213],
            glyph: [17, 17, 17],
            shape: 1,
            layer: 2,
            scale: 1.0,
            small_below: 0.2,
            hidden_below: 0.05,
        }
    }

    #[test]
    fn nearby_places_use_local_categories_icon_metadata_and_relative_offsets() {
        assert_eq!(label(0x881d1193, 0), Some("Food"));
        assert_eq!(label(0x3b82b0c7, 0), Some("Clothing"));
        assert_eq!(label(0x8a7166bc, 0), Some("Bank"));
        assert_eq!(label(0x9386a142, 0), Some("House"));
        assert_eq!(label(0x79b23f08, 0), Some("Garage"));
        assert_eq!(label(0xb3c891a9, 0), Some("Boat workshop"));
        assert_eq!(label(0x40523e2e, 0), Some("Vehicle respray"));
        assert_eq!(label(0x12345678, 0), Some("Point of interest"));
        assert_eq!(label(0, 0), None);
        let mut places: Vec<_> = (1..=220)
            .rev()
            .map(|i| test_place(800. + i as f32, 200., "Food", 0x881d1193))
            .collect();
        places.push(test_place(801., 200., "Food", 0x881d1193));
        let found = nearby((800., 204.), &places);
        assert_eq!(found.len(), MAX_PLACES);
        assert_eq!(found[0]["name"], "Food");
        assert_eq!(found[0]["x"], 1);
        assert_eq!(found[0]["y"], -4);
        assert_eq!(found[0]["sprite"], "881d1193");
        assert_eq!(found[0]["plate"], json!([255, 218, 213]));
        assert_eq!(found[0]["shape"], 1);
    }

    #[test]
    fn a_pin_uses_the_seen_origin_and_works_while_phone_is_visible() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        b.visible.store(true, Ordering::Release);
        // Simulate an active live iFruit phone viewer subscriber (has_viewer() == true).
        let _viewer = b.latest.subscribe();
        assert!(b.has_viewer());
        let now = Instant::now();
        let combine = |x: f32, y: f32| u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32;
        let player = Cell::new([1234, 5678]);
        let x = Cell::new(345.);
        let y = Cell::new(500.);
        let pin = Cell::new(None);
        let actions = RefCell::new(Vec::new());
        let native = |n, args: &[u64]| {
            Some(match n {
                N_PLAYER_PED_ID => player.get(),
                N_GET_ENTITY_COORDS => [combine(x.get(), y.get()), 0],
                N_GET_ENTITY_HEADING => [0, 0],
                N_IS_WAYPOINT_ACTIVE => [u64::from(pin.get().is_some()), 0],
                N_GET_WAYPOINT_COORDS => [pin.get()?, 0],
                N_SET_NEW_WAYPOINT | N_SET_WAYPOINT_OFF => {
                    actions.borrow_mut().push((n, args.to_vec()));
                    return None;
                }
                _ => return None,
            })
        };
        let poll = |socket, at| b.gps.snapshot(socket, at, false, None);
        let tick = |ms| {
            b.gps
                .tick(&b, true, true, now + Duration::from_millis(ms), &native)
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
                N_SET_NEW_WAYPOINT,
                vec![465f32.to_bits() as u64, 450f32.to_bits() as u64, 0, 0]
            )]
        );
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
        assert_eq!(actions.borrow().last().unwrap().0, N_SET_WAYPOINT_OFF);
        // Camera Pro must still suspend GPS cleanly.
        b.camera_active.store(true, Ordering::Release);
        tick(2200);
        assert_eq!(rev(2210), 0);
        b.camera_active.store(false, Ordering::Release);
        tick(2700);
        assert_ne!(rev(2710), 0);
    }

    fn driving(n: u64, x: f32) -> [u64; 2] {
        match n {
            N_PLAYER_PED_ID => [1, 2],
            N_GET_ENTITY_COORDS => [pack_xy(x, 200.), 0],
            N_IS_WAYPOINT_ACTIVE | N_IS_PED_IN_ANY_VEHICLE | N_IS_SCREEN_FADED_IN => [1, 0],
            N_GET_WAYPOINT_COORDS => [pack_xy(500., 500.), 0],
            N_GET_VEHICLE_PED_IS_USING => [3, 4],
            N_SET_NEW_WAYPOINT | N_SET_WAYPOINT_OFF | N_SET_ENTITY_COORDS_NO_OFFSET => {
                panic!("unexpected action during lockout")
            }
            _ => [0, 0],
        }
    }

    #[test]
    fn vehicle_navigation_stays_live_but_read_only_during_phone_lockout() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let x = Cell::new(100.);
        let native = |n, _: &[u64]| Some(driving(n, x.get()));
        let snap = |ms| {
            b.gps.tick(&b, true, true, at(ms), &native);
            b.gps.snapshot(1, at(ms), true, None)
        };
        let revision = |v: &Value| v["revision"].as_u64().unwrap() as u32;
        assert_eq!(revision(&snap(0)), 0);
        let initial = snap(1);
        let before = revision(&initial);
        assert_ne!(before, 0);
        assert!(b.gps.queue_teleport(1, before, (25., 15.), at(2)));

        // The driver hits an obstacle and cannot open the phone for 3.5 seconds.
        // The player, vehicle and pin stay valid and the car keeps inching forward.
        b.ready.store(false, Ordering::Release);
        // Real PengVIn focus updates also withdraw input when phone access drops.
        #[cfg(unix)]
        assert!(!b.update_phone_focus(false, true));
        let mut locked = before;
        for i in 0..=7 {
            let ms = 5 + 500 * i;
            x.set(101. + i as f32);
            let live = snap(ms);
            assert!(revision(&live) > locked, "lost fix while driving: {live}");
            locked = revision(&live);
            assert_eq!(live["read_only"], true);
            assert_eq!(live["origin"], initial["origin"]);
            assert_eq!(live["world"], json!([x.get(), 200.]));
            assert_eq!(live["pin"], json!([399 - i, 300]));
            if i == 0 {
                assert_eq!(live["teleport_state"], "cancelled");
            }
            assert!(!b.gps.queue(1, before, None, at(ms)));
            assert!(!b.gps.queue(1, locked, Some((20., 30.)), at(ms)));
            assert!(!b.gps.queue(1, locked, None, at(ms)));
            assert!(!b.gps.queue_teleport(1, locked, (20., 30.), at(ms)));
        }
        b.ready.store(true, Ordering::Release);
        #[cfg(unix)]
        assert!(b.update_phone_focus(true, true));
        let recovered = snap(3506);
        assert!(revision(&recovered) > locked);
        assert_ne!(recovered["read_only"], true);
        assert!(!b.gps.queue(1, before, None, at(3507)));
        assert!(!b.gps.queue_teleport(1, locked, (20., 30.), at(3507)));
        assert!(b.gps.queue(1, revision(&recovered), None, at(3507)));
        b.ready.store(false, Ordering::Release);
        snap(3508);
        b.ready.store(true, Ordering::Release);
        snap(3509); // The pending clear must not execute after the lockout.
    }

    #[test]
    fn entering_and_leaving_keep_fresh_positions_with_or_without_a_destination() {
        for pinned in [false, true] {
            let b = Bridge::new(Config::test_config());
            b.window_focused.store(true, Ordering::Release);
            let start = Instant::now();
            let at = |ms| start + Duration::from_millis(ms);
            let seated = Cell::new(false);
            let x = Cell::new(100.);
            let native = |n, _: &[u64]| {
                Some(match n {
                    N_IS_WAYPOINT_ACTIVE => [u64::from(pinned), 0],
                    N_IS_PED_IN_ANY_VEHICLE => [u64::from(seated.get()), 0],
                    N_GET_VEHICLE_PED_IS_USING if !seated.get() => [0, 0],
                    _ => driving(n, x.get()),
                })
            };
            let poll = |ms, ready| {
                b.ready.store(ready, Ordering::Release);
                b.gps.tick(&b, true, true, at(ms), &native);
                b.gps.snapshot(1, at(ms), true, None)
            };
            let revision = |v: &Value| v["revision"].as_u64().unwrap() as u32;
            poll(0, true);
            let first = poll(1, true);
            let mut ms = 2;
            let mut before = revision(&first);
            for entering in [true, false] {
                // This lasts longer than the handset's last-known-position timeout.
                // Phone access drops before the seat changes and returns after it.
                let mut last = before;
                for step in 0..16 {
                    if step == 9 {
                        seated.set(entering);
                    }
                    x.set(x.get() + 1.);
                    let live = poll(ms, false);
                    assert!(
                        revision(&live) > last,
                        "entering={entering} step={step}: {live}"
                    );
                    last = revision(&live);
                    assert_eq!(live["origin"], first["origin"]);
                    assert_eq!(live["world"], json!([x.get(), 200.]));
                    assert_eq!(live["read_only"], true);
                    if pinned {
                        assert_eq!(live["pin"], json!([(500. - x.get()) as i32, 300]));
                    } else {
                        assert!(live["pin"].is_null());
                    }
                    assert!(!b.gps.queue(1, before, Some((5., 4.)), at(ms)));
                    assert!(!b.gps.queue_teleport(1, last, (5., 4.), at(ms)));
                    ms += 450;
                }
                let after = poll(ms, true);
                before = revision(&after);
                assert!(before > last);
                assert_ne!(after["read_only"], true);
                assert!(!b.gps.queue(1, last, Some((5., 4.)), at(ms)));
                ms += 1;
            }
            // A queued edit must cancel cleanly if entry begins before its title tick.
            assert!(b.gps.queue(1, before, Some((5., 4.)), at(ms)));
            assert_eq!(poll(ms + 1, false)["read_only"], true);
            assert!(revision(&poll(ms + 2, true)) > before);
        }
    }

    #[test]
    fn read_only_navigation_requires_continuous_gameplay_player_and_pin() {
        let b = Bridge::new(Config::test_config());
        b.window_focused.store(true, Ordering::Release);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let change = Cell::new(None);
        let native = |n, _: &[u64]| {
            if let Some((hash, value)) = change.get()
                && n == hash
            {
                Some(value)
            } else {
                Some(driving(n, 100.))
            }
        };
        let focused = Cell::new(true);
        let tick = |ms, playing| {
            b.gps.tick(&b, playing, focused.get(), at(ms), &native);
            b.gps.snapshot(1, at(ms), false, None)["revision"] != 0
        };
        assert!(!tick(0, true));
        assert!(!tick(1, true)); // No new session when the phone is blocked.
        let mut clock = 1;
        let mut begin = || {
            clock += 2000;
            b.ready.store(true, Ordering::Release);
            change.set(None);
            tick(clock, true);
            assert!(tick(clock + 1, true));
            b.ready.store(false, Ordering::Release);
            assert!(tick(clock + 2, true));
            clock + 502
        };
        for broken in [
            (N_PLAYER_PED_ID, [1, 3]),
            (N_GET_ENTITY_COORDS, [pack_xy(f32::NAN, 200.), 0]),
            (N_GET_ENTITY_COORDS, [pack_xy(900., 200.), 0]),
            (N_IS_WAYPOINT_ACTIVE, [0, 0]),
            (N_GET_WAYPOINT_COORDS, [pack_xy(600., 500.), 0]),
            (N_GET_VEHICLE_PED_IS_USING, [3, 5]),
            (N_IS_PLAYER_SWITCH_IN_PROGRESS, [1, 0]),
            (N_IS_SCREEN_FADED_IN, [0, 0]),
            (N_GET_IS_LOADING_SCREEN_ACTIVE, [1, 0]),
            (N_IS_PED_RUNNING_MOBILE_PHONE_TASK, [1, 0]),
        ] {
            let ms = begin();
            change.set(Some(broken));
            assert!(!tick(ms, true), "{broken:?}");
            change.set(None);
            assert!(!tick(ms + 1, true)); // No restart until normal gameplay returns.
        }
        assert!(!tick(begin(), false));
        let ms = begin();
        focused.set(false);
        assert!(!tick(ms, true));
        focused.set(true);
        for gate in [
            &b.camera_active,
            &b.cell_cam_active,
            &b.stow_active,
            &b.stopping,
        ] {
            let ms = begin();
            gate.store(true, Ordering::Release);
            assert!(!tick(ms, true));
            gate.store(false, Ordering::Release);
        }
        assert!(!tick(begin() + 1200, true)); // No fresh fix for over 1600 ms.
    }

    #[test]
    fn a_seat_change_cannot_retarget_a_confirmed_action() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let seated = Cell::new(false);
        let native = |n, _: &[u64]| {
            Some(match n {
                N_IS_WAYPOINT_ACTIVE => [0, 0],
                N_IS_PED_IN_ANY_VEHICLE => [u64::from(seated.get()), 0],
                N_GET_VEHICLE_PED_IS_USING if !seated.get() => [0, 0],
                N_DOES_ENTITY_EXIST => [1, 0],
                _ => driving(n, 100.),
            })
        };
        let poll = |ms| {
            b.gps.tick(&b, true, true, at(ms), &native);
            b.gps.snapshot(1, at(ms), true, None)
        };
        poll(0);
        let foot = poll(1)["revision"].as_u64().unwrap() as u32;
        assert!(b.gps.queue_teleport(1, foot, (25., 15.), at(2)));
        seated.set(true);
        assert_eq!(poll(3)["teleport_state"], "cancelled");
        let car = poll(401)["revision"].as_u64().unwrap() as u32;
        assert!(!b.gps.queue(1, foot, Some((25., 15.)), at(402)));
        assert!(b.gps.queue_teleport(1, car, (25., 15.), at(403)));
        assert_eq!(poll(404)["teleport_state"], "loading");
        seated.set(false);
        assert_eq!(poll(405)["teleport_state"], "cancelled");
    }

    #[test]
    fn teleport_streams_probes_water_moves_vehicle_and_cleans_up() {
        let b = Bridge::new(Config::test_config());
        b.ready.store(true, Ordering::Release);
        b.window_focused.store(true, Ordering::Release);
        let now = Instant::now();
        let combine = |x: f32, y: f32| u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32;
        let switch = Cell::new(false);
        let scene_loaded = Cell::new(false);
        let collision = Cell::new(true);
        let vehicle = [77u64, 88];
        let water_z = Cell::new(None::<f32>);
        let calls = RefCell::new(Vec::<(u64, Vec<u64>)>::new());

        let native = |n: u64, args: &[u64]| -> Option<[u64; 2]> {
            calls.borrow_mut().push((n, args.to_vec()));
            match n {
                N_PLAYER_PED_ID => Some([10, 20]),
                N_GET_ENTITY_COORDS => Some([combine(100., 200.), 0]),
                N_GET_ENTITY_HEADING => Some([0, 0]),
                N_IS_WAYPOINT_ACTIVE => Some([0, 0]),
                N_IS_PLAYER_SWITCH_IN_PROGRESS => Some([u64::from(switch.get()), 0]),
                N_IS_PED_IN_ANY_VEHICLE => Some([1, 0]),
                N_GET_VEHICLE_PED_IS_USING => Some(vehicle),
                N_DOES_ENTITY_EXIST => Some([1, 0]),
                N_HEIGHT => Some([u64::from(12.0f32.to_bits()), 0]),
                N_IS_LOAD_SCENE_ACTIVE => Some([1, 0]),
                N_LOAD_SCENE_START_SPHERE => Some([1, 0]),
                N_IS_LOAD_SCENE_LOADED => Some([u64::from(scene_loaded.get()), 0]),
                N_HAS_COLLISION_LOADED_AT_POS => Some([u64::from(collision.get()), 0]),
                N_GET_GROUND_Z_AND_NORMAL => {
                    let gz_ptr = args[2] as *mut f32;
                    unsafe { *gz_ptr = 10.0 };
                    Some([1, 0])
                }
                N_GET_WATER_HEIGHT_NO_WAVES => {
                    if let Some(wz) = water_z.get() {
                        let out = args[2] as *mut Aligned4;
                        unsafe { (*out).0[0] = wz };
                        Some([1, 0])
                    } else {
                        Some([0, 0])
                    }
                }
                _ => None,
            }
        };
        let tick = |ms| {
            b.gps
                .tick(&b, true, true, now + Duration::from_millis(ms), &native)
        };
        let snap = |ms| {
            b.gps
                .snapshot(1, now + Duration::from_millis(ms), false, None)
        };

        let _ = snap(0);
        tick(1);
        let r = snap(2)["revision"].as_u64().unwrap() as u32;
        assert_ne!(r, 0);

        // Player switch active rejects teleport cleanly.
        switch.set(true);
        assert!(
            b.gps
                .queue_teleport(1, r, (300., 400.), now + Duration::from_millis(10))
        );
        tick(20);
        assert_eq!(snap(25)["teleport_state"], "cancelled");
        switch.set(false);

        // Vehicle + water surface lift teleport.
        water_z.set(Some(14.0));
        calls.borrow_mut().clear();
        assert!(
            !b.gps
                .queue_teleport(2, r, (300., 400.), now + Duration::from_millis(30))
        );
        assert!(
            b.gps
                .queue_teleport(1, r, (300., 400.), now + Duration::from_millis(30))
        );
        tick(40);
        assert_eq!(snap(45)["teleport_state"], "loading");
        scene_loaded.set(true);
        tick(120);
        tick(200);
        tick(260);
        tick(320);
        tick(500);
        assert_eq!(snap(505)["teleport_state"], "done");
        let log = calls.borrow();
        let moved = log
            .iter()
            .find(|(h, _)| *h == N_SET_ENTITY_COORDS_NO_OFFSET)
            .expect("moved");
        assert_eq!((moved.1[0], moved.1[1]), (77, 88));
        assert_eq!(f32::from_bits(moved.1[3] as u32), 15.2);
        assert!(log.iter().any(|(h, _)| *h == N_LOAD_SCENE_STOP));
        assert!(log.iter().any(|(h, _)| *h == N_CLEAR_FOCUS));
        assert!(
            log.iter()
                .any(|(h, a)| *h == N_FREEZE_ENTITY_POSITION && a == &[77, 88, 0])
        );
        // Never use the misnamed NEW_LOAD_SCENE_STOP native.
        assert!(!log.iter().any(|(h, _)| *h == 0x0027eed4d15d9b32));
        drop(log);

        // Disconnect cancels and unfreezes cleanly.
        calls.borrow_mut().clear();
        assert!(
            b.gps
                .queue_teleport(1, r, (50., 50.), now + Duration::from_millis(520))
        );
        tick(530);
        b.gps.disconnect(1);
        tick(540);
        assert_eq!(snap(545)["teleport_state"], "cancelled");
        let log = calls.borrow();
        assert!(log.iter().any(|(h, _)| *h == N_LOAD_SCENE_STOP));
        assert!(log.iter().any(|(h, _)| *h == N_CLEAR_FOCUS));
        assert!(
            log.iter()
                .any(|(h, a)| *h == N_FREEZE_ENTITY_POSITION && a == &[77, 88, 0])
        );
    }
}
