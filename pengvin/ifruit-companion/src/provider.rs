//! Opt-in native phone surface. The owner pushes finished pages and pulls
//! commands. No game callback, foreign buffer, or function pointer is retained.
use crate::{RGBA_BYTES, mirror::Route, server::Bridge};
use std::{
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

static BRIDGE: Mutex<Weak<Bridge>> = Mutex::new(Weak::new());
const LEASE: Duration = Duration::from_millis(400);

pub(super) fn connect(bridge: &Arc<Bridge>) {
    *BRIDGE.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(bridge);
}

pub(super) fn disconnect(bridge: &Arc<Bridge>) {
    let mut receiver = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    if receiver.ptr_eq(&Arc::downgrade(bridge)) {
        *receiver = Weak::new();
    }
}

struct Owner {
    id: usize,
    predecessor: Option<u64>,
    revision: u64,
    until: Instant,
    picture: Option<Arc<Vec<u8>>>,
    verified: u64,
    submitted: bool,
}

#[derive(Default)]
struct Layer {
    revision: u64,
    pixels: Arc<Vec<u8>>,
    sent: u64,
}

#[derive(Default)]
pub(crate) struct Surface {
    owner: Option<Owner>,
    closed: Option<u64>,
    layer: Layer,
    conflict_until: Option<Instant>,
    generation: u64,
}

impl Surface {
    fn expire(&mut self, now: Instant) {
        if self.owner.as_ref().is_some_and(|o| now >= o.until) {
            self.owner = None;
        }
        if self.conflict_until.is_some_and(|at| now >= at) {
            self.conflict_until = None;
        }
    }

    fn show(&mut self, id: usize, revision: u64, data: &[u8], watching: bool, now: Instant) {
        self.expire(now);
        self.closed = None;
        let until = now + LEASE;
        let mut predecessor = None;
        if let Some(owner) = &mut self.owner {
            if owner.id != id {
                // No last-writer-wins. Require a full lease without a competitor.
                owner.picture = None;
                owner.submitted = false;
                owner.predecessor = None;
                self.conflict_until = Some(until);
                return;
            }
            if owner.revision > revision {
                return;
            }
            if owner.revision != revision {
                predecessor = owner.submitted.then_some(self.generation);
                self.owner = None;
            }
        }
        if self.owner.is_none() {
            self.generation = self.generation.wrapping_add(1) | (1 << 63);
            self.owner = Some(Owner {
                id,
                predecessor,
                revision,
                until,
                picture: None,
                verified: 0,
                submitted: false,
            });
        }
        let o = self.owner.as_mut().unwrap();
        o.until = until;
        if watching && self.conflict_until.is_none() && o.picture.is_none() {
            o.picture = Some(Arc::new(data.to_vec()));
        }
    }

    // A new surface after close, conflict or expiry must never confirm
    // a recent tap intended for the former owner, even if its ID is reused.
    pub(super) fn predecessor(&self) -> Option<u64> {
        self.owner
            .as_ref()
            .and_then(|o| o.predecessor)
            .or(self.closed)
    }

    fn close(&mut self, id: usize, now: Instant) {
        self.expire(now);
        if let Some(owner) = &self.owner
            && owner.id == id
        {
            self.closed =
                (owner.submitted && self.conflict_until.is_none()).then_some(self.generation);
            self.owner = None;
        }
    }

    pub(super) fn sample_layer(&mut self, paint: Option<&crate::mirror::Paint>) {
        let layer = &mut self.layer;
        layer.revision = paint.map_or(0, |p| p.layer(layer.revision, &mut layer.pixels));
    }

    pub(super) fn route(
        &mut self,
        base: Route,
        watching: bool,
        busy: bool,
        now: Instant,
    ) -> (Route, Option<Arc<Vec<u8>>>) {
        self.expire(now);
        let layer = &mut self.layer;
        if !watching
            || self.owner.is_some()
            || self.conflict_until.is_some()
            || base != Route::Native
            || layer.revision == 0
            || layer.revision == u64::MAX
        {
            layer.sent = 0;
        }
        if !watching {
            if let Some(o) = &mut self.owner {
                o.submitted = false;
                o.picture = None;
                o.verified = 0;
            }
            return (base, None);
        }
        if self.conflict_until.is_some() {
            return (Route::Protected, None);
        }
        let blocked = layer.revision == u64::MAX || (layer.revision != 0 && base != Route::Native);
        let Some(o) = &mut self.owner else {
            if blocked {
                return (Route::Protected, None);
            }
            if layer.revision != 0 {
                // A VISE overlay can supply pixels without a public action
                // channel. Never redirect touches to the grid underneath.
                let send = layer.sent != layer.revision;
                layer.sent = layer.revision;
                return (Route::Layer, send.then(|| layer.pixels.clone()));
            }
            return (base.guard_overlay(busy), None);
        };
        // A private layer can own the native surface (including a VISE
        // native overlay), never an attached target or a host-managed app.
        if blocked || base != Route::Native || (o.verified != 0 && layer.revision == 0) {
            o.submitted = false;
            return (Route::Protected, None);
        }
        let Some(picture) = &o.picture else {
            return (Route::Protected, None);
        };
        // A provider may also use the host's layer API. Verify the
        // finished picture once per revision before enabling its input.
        if layer.revision != 0 && o.verified != layer.revision && picture != &layer.pixels {
            o.submitted = false;
            return (Route::Protected, None);
        }
        o.verified = layer.revision;
        let pixels = (!o.submitted).then(|| picture.clone());
        o.submitted = true;
        (Route::Provider(self.generation), pixels)
    }

    fn poll(
        &mut self,
        bridge: &Bridge,
        id: usize,
        revision: u64,
        blocked: bool,
        now: Instant,
    ) -> u64 {
        self.expire(now);
        let Some(o) = &self.owner else {
            return 0;
        };
        if o.id != id || !o.submitted || self.conflict_until.is_some() {
            return 0;
        }
        let blocked = blocked || o.revision != revision || !bridge.menu_ready();
        bridge
            .handset
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .poll_provider(self.generation, blocked, now)
    }
}

/// Optional, process-local ABI used by sdk/ifruit_phone.rs.
///
/// # Safety
/// For command 1, pixels must point to len immutable readable bytes for
/// the duration of this call. Other commands never use the pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ifruit_phone_v1(
    id: usize,
    revision: u64,
    pixels: *const u8,
    len: usize,
    command: u32,
) -> u64 {
    std::panic::catch_unwind(|| {
        if id == 0 {
            return 0;
        }
        let Some(bridge) = BRIDGE.lock().ok().and_then(|b| b.upgrade()) else {
            return 0;
        };
        let Ok(mut surface) = bridge.surface.lock() else {
            return 0;
        };
        let now = Instant::now();
        match command {
            0 if revision == 0 => surface.close(id, now),
            1 if revision != 0 && !pixels.is_null() && len == RGBA_BYTES => {
                let data = unsafe { std::slice::from_raw_parts(pixels, len) };
                surface.show(id, revision, data, bridge.has_viewer(), now);
            }
            2 | 3 if revision != 0 => {
                return surface.poll(&bridge, id, revision, command == 3, now);
            }
            _ => (),
        }
        0
    })
    .unwrap_or(0)
}

#[cfg(test)]
#[path = "../sdk/ifruit_phone.rs"]
mod sdk;

#[cfg(test)]
mod tests {
    use super::{sdk::*, *};
    use crate::server::Control;

    #[test]
    fn feedback_requires_an_uninterrupted_change_by_the_same_owner() {
        let mut s = Surface::default();
        let now = Instant::now();
        s.show(1, 1, &[1], true, now);
        let first = s.route(Route::Native, true, false, now).0;
        s.show(1, 2, &[2], true, now);
        assert_eq!(Some(first), s.predecessor().map(Route::Provider));
        s.show(2, 1, &[3], true, now);
        assert_eq!(s.predecessor(), None);
        s.show(1, 3, &[4], true, now + LEASE);
        assert_eq!(s.predecessor(), None);
        let new = s.route(Route::Native, true, false, now + LEASE).0;
        s.close(2, now + LEASE);
        assert_eq!(s.predecessor(), None);
        s.close(1, now + LEASE);
        assert_eq!(Some(new), s.predecessor().map(Route::Provider));
        s.show(2, 2, &[5], true, now + LEASE);
        assert_eq!(s.predecessor(), None);
    }

    #[test]
    fn passive_texture_never_claims_inputs_and_replays_after_a_gap() {
        let mut s = Surface::default();
        let now = Instant::now();
        let read = |s: &mut Surface| s.route(Route::Native, true, true, now);
        assert_eq!(read(&mut s), (Route::Protected, None));
        s.layer.revision = u64::MAX;
        assert_eq!(read(&mut s), (Route::Protected, None));
        s.layer.revision = 1;
        s.layer.pixels = Arc::new(vec![7]);
        let (route, frame) = read(&mut s);
        assert_eq!(route, Route::Layer);
        assert_eq!(route.managed(), 0);
        assert_eq!(frame.unwrap().as_slice(), [7]);
        assert_eq!(read(&mut s), (Route::Layer, None));
        s.layer.revision = 2;
        s.layer.pixels = Arc::new(vec![8]);
        assert_eq!(read(&mut s).1.unwrap().as_slice(), [8]);
        assert_eq!(
            s.route(Route::Overlay, true, false, now),
            (Route::Protected, None)
        );
        assert!(read(&mut s).1.is_some());
        assert_eq!(
            s.route(Route::Native, false, true, now),
            (Route::Native, None)
        );
        assert!(read(&mut s).1.is_some());
        s.sample_layer(None);
        assert_eq!(read(&mut s), (Route::Protected, None));
        assert_eq!(
            s.route(Route::Native, true, false, now),
            (Route::Native, None)
        );
    }

    #[test]
    fn active_provider_requires_matching_visible_pixels() {
        let mut s = Surface::default();
        let now = Instant::now();
        let read = |s: &mut Surface| s.route(Route::Native, true, true, now);
        s.layer.pixels = Arc::new(vec![7]);
        s.layer.revision = 1;
        s.show(5, 1, &[6], true, now);
        assert_eq!(read(&mut s), (Route::Protected, None));
        assert!(!s.owner.as_ref().unwrap().submitted);
        s.show(5, 2, &[7], true, now);
        let (owner, frame) = read(&mut s);
        assert!(matches!(owner, Route::Provider(_)));
        assert_eq!(frame.unwrap().as_slice(), [7]);
        assert_eq!(read(&mut s), (owner, None));
        s.layer.revision = 2;
        s.layer.pixels = Arc::new(vec![8]);
        assert_eq!(read(&mut s), (Route::Protected, None));
        assert!(!s.owner.as_ref().unwrap().submitted);
        s.layer.revision = 0;
        assert_eq!(read(&mut s), (Route::Protected, None));
        s.layer.revision = 2;
        s.show(5, 3, &[8], true, now);
        assert!(matches!(read(&mut s).0, Route::Provider(_)));
        s.layer.revision = u64::MAX;
        assert_eq!(read(&mut s), (Route::Protected, None));
    }

    #[test]
    fn one_copy_per_picture_and_fresh_generation_after_close_or_expiry() {
        let mut state = Surface::default();
        let now = Instant::now();
        state.show(1, 1, &[1], false, now);
        assert!(state.owner.as_ref().unwrap().picture.is_none());
        state.show(1, 1, &[2], true, now);
        let (id, pixels) = state.route(Route::Native, true, true, now);
        assert!(matches!(id, Route::Provider(_)));
        assert_eq!(pixels.unwrap().as_slice(), [2]);
        state.show(1, 1, &[3], true, now);
        assert_eq!(state.route(Route::Native, true, true, now), (id, None));
        state.show(1, 2, &[4], true, now);
        state.show(1, 1, &[3], true, now);
        let (next, pixels) = state.route(Route::Native, true, true, now);
        assert_ne!(next, id);
        assert_eq!(pixels.unwrap().as_slice(), [4]);
        assert_eq!(
            state.route(Route::Native, true, true, now + LEASE),
            (Route::Protected, None)
        );
        state.show(1, 2, &[5], true, now + LEASE);
        assert_ne!(state.route(Route::Native, true, true, now + LEASE).0, next);
    }

    #[test]
    fn ambiguous_or_competing_surfaces_never_steal_focus() {
        let mut state = Surface::default();
        let now = Instant::now();
        for base in [
            Route::Overlay,
            Route::Protected,
            Route::Managed {
                app: 1,
                screen: 1,
                ticket: 0,
                landscape: false,
            },
        ] {
            state.show(1, 3, &[1], true, now);
            assert_eq!(
                state.route(base, true, false, now),
                (Route::Protected, None)
            );
        }
        state.show(1, 3, &[1], true, now);
        state.show(2, 1, &[2], true, now);
        assert_eq!(
            state.route(Route::Native, true, true, now),
            (Route::Protected, None)
        );
        state.show(2, 1, &[3], true, now + LEASE);
        let (id, pixels) = state.route(Route::Native, true, false, now + LEASE);
        assert!(matches!(id, Route::Provider(_)));
        assert_eq!(pixels.unwrap().as_slice(), [3]);
    }

    #[test]
    fn sdk_round_trip_drops_stale_blocked_and_unfocused_commands() {
        use std::sync::atomic::Ordering;
        let config = serde_json::from_str(r#"{"token":"test","pin":"test"}"#).unwrap();
        let b = Arc::new(Bridge::new(config));
        let viewer = b.latest.subscribe();
        for flag in [&b.ready, &b.visible, &b.window_focused] {
            flag.store(true, Ordering::Release);
        }
        b.switch_route(Route::Provider(1));
        connect(&b);
        let p = Provider::receiver_for_test(ifruit_phone_v1);
        let pixels = vec![1; RGBA_BYTES];
        let show = |page| {
            p.show(page, &pixels);
            let (route, frame) =
                b.surface
                    .lock()
                    .unwrap()
                    .route(Route::Native, true, true, Instant::now());
            let Route::Provider(id) = route else { panic!() };
            assert_eq!(frame.unwrap().len(), RGBA_BYTES);
            b.handset
                .lock()
                .unwrap()
                .refresh_provider(Some((id, false)), Instant::now());
        };
        let enqueue = || {
            assert!(
                b.handset
                    .lock()
                    .unwrap()
                    .buttons(&[Control::Button(0x0d, Duration::from_millis(42))], false)
            );
        };
        show(1);
        enqueue();
        assert_eq!(p.poll(1, true), None);
        assert_eq!(p.poll(1, false), None);
        enqueue();
        assert_eq!(p.poll(2, false), None);
        assert_eq!(p.poll(1, false), None);
        enqueue();
        b.window_focused.store(false, Ordering::Release);
        assert_eq!(p.poll(1, false), None);
        b.window_focused.store(true, Ordering::Release);
        assert_eq!(p.poll(1, false), None);
        enqueue();
        show(2);
        assert_eq!(p.poll(2, false), None);
        for down in [true, false] {
            b.handset
                .lock()
                .unwrap()
                .touch(Some((0.2, 0.6, down)), None);
        }
        assert_eq!(p.poll(2, false), Some(Action::Tap(0.2, 0.6)));
        show(3);
        enqueue();
        assert_eq!(p.poll(3, false), Some(Action::Accept));
        show(4);
        for y in [0.8, 0.7, 0.6, 0.5] {
            b.handset.lock().unwrap().touch(Some((0.5, y, true)), None);
            assert_eq!(p.poll(4, false), None);
        }
        b.handset
            .lock()
            .unwrap()
            .touch(Some((0.5, 0.46, false)), None);
        assert_eq!(p.poll(4, false), Some(Action::Scroll(4)));
        show(5);
        b.handset
            .lock()
            .unwrap()
            .touch(Some((0.5, 0.3, true)), None);
        b.handset
            .lock()
            .unwrap()
            .touch(Some((0.5, 0.9, true)), None);
        assert_eq!(p.poll(5, true), None);
        b.handset
            .lock()
            .unwrap()
            .touch(Some((0.5, 0.9, false)), None);
        assert_eq!(p.poll(5, false), None);
        show(6);
        enqueue();
        drop(viewer);
        assert_eq!(p.poll(6, false), None);
        p.close();
        assert!(b.surface.lock().unwrap().owner.is_none());
        disconnect(&b);
        p.show(5, &pixels);
        assert!(b.surface.lock().unwrap().owner.is_none());
    }
}
