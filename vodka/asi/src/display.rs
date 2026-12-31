// SPDX-License-Identifier: GPL-3.0-or-later
//! Wallpaper, Apps and Palmshift redraw continuously. TRAP can keep its
//! last image for an entire page, even with home drawing beneath it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Wallpaper,
    Folder,
    Palmshift,
    PhoneKit,
    Trap,
    TrapActive,
    TrapClosed,
    Handoff,
}

pub(crate) fn signal(topic: &[u8], payload: &[u8]) -> Option<Signal> {
    match (topic, payload) {
        (b"ifruit:kit_open_v1", br#""open""#) => Some(Signal::PhoneKit),
        (b"phone_background", br#"{"kind":"press"}"#) => Some(Signal::Wallpaper),
        // Luau can serialize an empty table as an object or an array.
        (b"vise-phone-folder:ask", b"{}" | b"[]") => Some(Signal::Folder),
        // The folder is giving up the screen. Never assume the next app
        // also draws continuously, even if its identifier is unknown.
        (b"vise-phone-folder:open", _) => Some(Signal::Handoff),
        (b"Palmshift.Inventory9.command", br#""tower?""#) => Some(Signal::Palmshift),
        (b"drug_menu_open", br#""app""#) => Some(Signal::Trap),
        // VICEHUSTLING 1.7.1 reports "height|kind". The fractional
        // portion encodes pad type. Ignore the other two non-phone menus.
        (b"drug_menu", [b'"', height @ .., b'|', kind, b'"']) => {
            let rows = height
                .strip_suffix(b".5")
                .or_else(|| height.strip_suffix(b".75"))
                .unwrap_or(height);
            if !(1..=4).contains(&rows.len()) || !rows.iter().all(u8::is_ascii_digit) {
                return None;
            }
            match kind {
                b'0' => Some(Signal::TrapClosed),
                b'1' => Some(Signal::TrapActive),
                _ => None,
            }
        }
        _ => None,
    }
}

struct NativeFrames {
    since: u64,
    fast_since: u64,
    last: u64,
    draws: u64,
}

#[derive(Default)]
pub(crate) struct Canvas {
    request: Option<(Signal, u32, u64)>,
    owner: Option<Signal>,
    previous_folder: Option<u32>,
    trap_closed: bool,
    route: u32,
    native: Option<NativeFrames>,
}

impl Canvas {
    pub(crate) fn signal(&mut self, event: Signal, route: u32, now: u64) {
        if matches!(event, Signal::TrapActive | Signal::TrapClosed) {
            if self.route == route && self.owner == Some(Signal::Trap) {
                self.trap_closed = event == Signal::TrapClosed;
                if !self.trap_closed {
                    self.native = None;
                }
            }
            return;
        }
        self.previous_folder = None;
        if event == Signal::Handoff {
            if self.owner == Some(Signal::Folder) && self.route == route {
                self.owner = None;
                self.native = None;
            }
            if matches!(self.request, Some((Signal::Folder, r, _)) if r == route) {
                self.request = None;
            }
        } else {
            self.request = Some((event, route, now));
        }
    }

    pub(crate) fn folder(&self, route: u32) -> bool {
        route != 0 && self.route == route && self.owner == Some(Signal::Folder)
    }

    // Only the native route immediately following a confirmed folder exit
    // can finish consuming the original key. It never owns the folder.
    pub(crate) fn returned_folder(&self, route: u32) -> Option<u32> {
        self.previous_folder
            .filter(|_| route != 0 && self.route == route)
    }

    // TRAP and phone-kit read physical controllers. A virtual pad
    // press can reach the phone underneath, even during folder handoff.
    pub(crate) fn requires_adapter(&self, route: u32, now: u64) -> bool {
        route != 0
            && ((self.route == route
                && matches!(self.owner, Some(Signal::Trap | Signal::PhoneKit)))
                || (self.opening(route, now)
                    && matches!(self.request, Some((Signal::Trap | Signal::PhoneKit, _, _)))))
    }

    pub(crate) fn trap_active(&self, route: u32) -> bool {
        route != 0 && self.route == route && self.owner == Some(Signal::Trap) && !self.trap_closed
    }

    pub(crate) fn interactive(&self, route: u32) -> bool {
        self.folder(route)
            || self.wallpaper(route)
            || (route != 0
                && self.route == route
                && matches!(self.owner, Some(Signal::Palmshift | Signal::PhoneKit)))
            || self.trap_active(route)
    }

    pub(crate) fn wallpaper(&self, route: u32) -> bool {
        route != 0 && self.route == route && self.owner == Some(Signal::Wallpaper)
    }

    pub(crate) fn advance(&mut self, route: u32) {
        self.route = route;
        self.native = None;
    }

    pub(crate) fn opening(&self, route: u32, now: u64) -> bool {
        self.request.is_some_and(|(_, expected, at)| {
            expected == route && route != 0 && now.saturating_sub(at) < 2000
        })
    }

    // A viewer can reconnect while the menu keeps drawing. Its original open
    // event won't repeat. Only a new page report on an unclaimed app surface
    // can request a rebind. enter() still waits for a fresh canvas readback.
    pub(crate) fn resume_menu(&mut self, owner: Signal, route: u32, now: u64) -> bool {
        if !matches!(owner, Signal::Palmshift | Signal::Folder | Signal::PhoneKit)
            || route == 0
            || self.route != route
            || self.owner.is_some()
            || self.opening(route, now)
        {
            return false;
        }
        self.signal(owner, route, now);
        true
    }

    pub(crate) fn enter(&mut self, old: u32, route: u32, now: u64) {
        self.previous_folder = None;
        self.trap_closed = false;
        self.owner = self.request.filter(|_| self.opening(old, now)).map(|r| r.0);
        self.request = None;
        self.advance(route);
    }

    // Only completed native frames count. Even an app draw that missed
    // readback cancels the return. Never release during a new app launch.
    pub(crate) fn restored(&mut self, route: u32, now: u64, draws: u64) -> bool {
        if self.owner.is_none()
            || self.opening(route, now)
            || self.route != route
            || route == 0
            || (self.owner == Some(Signal::Trap) && !self.trap_closed)
        {
            self.native = None;
            return false;
        }
        // A 200 ms gap restarts the normal 450 ms test. At 4–5 fps that
        // would prevent a return forever. Apps and Palmshift redraw every
        // tick, so also accept 900 ms of native-only frames with no gap
        // reaching the 350 ms portrait visibility timeout (at least four
        // completed frames). Never apply this to a persistent static page.
        let frames = self.native.get_or_insert(NativeFrames {
            since: now,
            fast_since: now,
            last: now,
            draws,
        });
        let gap = now.saturating_sub(frames.last);
        if draws != frames.draws || gap >= 350 {
            frames.since = now;
        }
        if draws != frames.draws || gap >= 200 {
            frames.fast_since = now;
        }
        frames.last = now;
        frames.draws = draws;
        let slow_return = matches!(
            self.owner,
            Some(Signal::Folder | Signal::Palmshift | Signal::PhoneKit)
        ) && now.saturating_sub(frames.since) >= 900;
        if !slow_return && now.saturating_sub(frames.fast_since) < 450 {
            return false;
        }
        *self = Self {
            previous_folder: self.folder(route).then_some(route),
            ..Self::default()
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumed_menu_waits_for_a_new_capture_and_cannot_take_another_app() {
        let mut c = Canvas::default();
        c.signal(Signal::Palmshift, 2, 10);
        c.enter(2, 3, 15);
        assert!(!c.resume_menu(Signal::Palmshift, 3, 20));
        // The previous display was retired while the script kept drawing.
        c.enter(6, 7, 500);
        assert!(!c.interactive(7));
        assert!(!c.resume_menu(Signal::Palmshift, 3, 510));
        assert!(!c.resume_menu(Signal::Trap, 7, 520));
        assert!(c.resume_menu(Signal::Palmshift, 7, 530));
        assert!(!c.interactive(7));
        assert!(!c.resume_menu(Signal::Folder, 7, 535));
        c.enter(7, 8, 540);
        assert!(c.interactive(8));
        assert!(!c.folder(8));
        c.signal(Signal::Trap, 8, 550);
        c.enter(8, 9, 560);
        assert!(!c.resume_menu(Signal::Palmshift, 9, 580));
        c.enter(11, 12, 700);
        assert!(c.resume_menu(Signal::Folder, 12, 710));
        c.enter(12, 13, 720);
        assert!(c.folder(13));
    }

    #[test]
    fn only_a_confirmed_folder_return_can_finish_a_held_back() {
        for owner in [Signal::Folder, Signal::Palmshift, Signal::Wallpaper] {
            let mut canvas = Canvas::default();
            canvas.signal(owner, 2, 10);
            canvas.enter(2, 3, 40);
            assert_eq!(canvas.returned_folder(3), None);
            for t in (100..600).step_by(100) {
                assert!(!canvas.restored(3, t, 4));
            }
            assert!(canvas.restored(3, 600, 4));
            canvas.advance(4);
            assert!(!canvas.folder(4));
            assert_eq!(
                canvas.returned_folder(4),
                (owner == Signal::Folder).then_some(3)
            );
            assert_eq!(canvas.returned_folder(0), None);
            assert_eq!(canvas.returned_folder(5), None);
            canvas.signal(Signal::Palmshift, 4, 650);
            assert_eq!(canvas.returned_folder(4), None);
            canvas.enter(4, 5, 670);
            assert_eq!(canvas.returned_folder(5), None);
        }
    }

    #[test]
    fn trap_uses_explicit_close_even_when_the_image_is_static() {
        assert_eq!(signal(b"drug_menu_open", br#""app""#), Some(Signal::Trap));
        for payload in [
            br#""tile""#.as_slice(),
            br#""notile""#,
            br#""kitchen""#,
            br#""plug""#,
        ] {
            assert_eq!(signal(b"drug_menu_open", payload), None);
        }
        for payload in [
            br#""0|3""#.as_slice(),
            br#""0|2""#,
            br#""abc|0""#,
            b"0|0",
            br#""0|10""#,
            br#""0|0|0""#,
        ] {
            assert_eq!(signal(b"drug_menu", payload), None);
        }
        let closed = signal(b"drug_menu", br#""0.5|0""#).unwrap();
        let active = signal(b"drug_menu", br#""120.75|1""#).unwrap();
        let mut watch = Canvas::default();
        watch.signal(closed, 3, 10);
        assert!(!watch.opening(3, 15));
        watch.signal(Signal::Trap, 3, 20);
        assert!(watch.requires_adapter(3, 21));
        assert!(!watch.requires_adapter(3, 2020));
        assert!(!watch.requires_adapter(0, 21));
        watch.enter(3, 4, 30);
        assert!(!watch.requires_adapter(3, 30));
        assert!(watch.requires_adapter(4, 30));
        assert!(watch.trap_active(4));
        assert!(watch.interactive(4));
        watch.signal(active, 4, 40);
        watch.signal(closed, 3, 50);
        for t in (100..7000).step_by(50) {
            assert!(!watch.restored(4, t, 12));
        }
        watch.signal(closed, 4, 7000);
        for t in (7000..7400).step_by(100) {
            assert!(!watch.restored(4, t, 12));
        }
        watch.signal(active, 4, 7400);
        assert!(!watch.restored(4, 7450, 12));
        watch.signal(closed, 4, 7500);
        for t in (7500..8000).step_by(100) {
            watch.signal(closed, 4, t);
            assert!(!watch.restored(4, t, 12));
        }
        assert!(watch.requires_adapter(4, 7999));
        assert!(!watch.interactive(4));
        assert!(watch.restored(4, 8000, 12));
        assert!(!watch.requires_adapter(4, 8001));
        watch.signal(Signal::Palmshift, 5, 8010);
        watch.enter(5, 6, 8020);
        assert!(!watch.requires_adapter(6, 8030));
    }

    #[test]
    fn stale_open_or_unrelated_app_never_expires() {
        for request in [None, Some((0, 100)), Some((4, 100)), Some((5, 100))] {
            let mut watch = Canvas::default();
            if let Some((r, t)) = request {
                watch.signal(Signal::Wallpaper, r, t);
            }
            watch.enter(5, 6, 2200);
            for now in (2200..7000).step_by(25) {
                assert!(!watch.restored(6, now, 15));
            }
        }
    }

    #[test]
    fn live_canvas_and_render_stall_do_not_release_controls() {
        let mut watch = Canvas::default();
        watch.signal(Signal::Wallpaper, 5, 10);
        watch.enter(5, 6, 150);
        for n in 1..100 {
            assert!(!watch.restored(6, 150 + n * 40, n));
        }
        for n in 0..5 {
            assert!(!watch.restored(6, 8000 + n * 100, 99));
        }
        assert!(watch.restored(6, 8500, 99));
        assert!(!watch.restored(6, 8600, 99));
    }

    #[test]
    fn slow_menu_exit_needs_a_continuous_run_of_native_frames() {
        for owner in [Signal::Folder, Signal::Palmshift] {
            for interval in [200, 223, 250, 273, 349] {
                let mut c = Canvas::default();
                c.signal(owner, 5, 10);
                c.enter(5, 6, 20);
                let mut now = 50;
                while now - 50 < 900 {
                    assert!(!c.restored(6, now, 8));
                    now += interval;
                }
                assert!(c.restored(6, now, 8), "{owner:?} at {interval} ms");
                c.advance(7);
                assert_eq!(c.returned_folder(7), (owner == Signal::Folder).then_some(6));
            }
        }
    }

    #[test]
    fn variable_frame_times_can_finish_either_confirmation() {
        for (samples, end) in [
            // One 200 ms gap, then 450 ms of normal frames.
            ([50, 250, 400, 550, 699], 700),
            // Repeated gaps keep restarting the fast path until 900 ms.
            ([50, 249, 449, 648, 949], 950),
        ] {
            let mut c = Canvas::default();
            c.signal(Signal::Folder, 1, 10);
            c.enter(1, 2, 20);
            for t in samples {
                assert!(!c.restored(2, t, 7));
            }
            assert!(c.restored(2, end, 7));
        }
    }

    #[test]
    fn slow_return_resets_on_draw_stall_handoff_or_new_screen() {
        let mut c = Canvas::default();
        c.signal(Signal::Palmshift, 1, 10);
        c.enter(1, 2, 20);
        for (now, draws) in [
            (100, 1),
            (350, 1),
            (600, 1),
            (850, 1),
            (1100, 2),
            (1350, 2),
            (1600, 2),
            (1850, 2),
            (2200, 2),
            (2450, 2),
            (2700, 2),
            (2950, 2),
        ] {
            assert!(!c.restored(2, now, draws));
        }
        c.advance(3);
        for t in [3200, 3450, 3700, 3950] {
            assert!(!c.restored(3, t, 2));
        }
        c.signal(Signal::Folder, 3, 3960);
        assert!(!c.restored(3, 4200, 2));
        assert!(c.opening(3, 4201));
        c.enter(3, 4, 4210);
        c.signal(Signal::Handoff, 4, 4220);
        for t in (4250..6250).step_by(250) {
            assert!(!c.restored(4, t, 2));
        }
    }

    #[test]
    fn static_apps_and_wallpaper_keep_the_strict_stall_guard() {
        for owner in [Signal::Wallpaper, Signal::Trap] {
            let mut c = Canvas::default();
            c.signal(owner, 1, 10);
            c.enter(1, 2, 20);
            for t in (100..4000).step_by(250) {
                assert!(!c.restored(2, t, 4));
            }
        }
    }

    #[test]
    fn route_change_cancels_a_pending_return() {
        let mut watch = Canvas::default();
        watch.signal(Signal::Wallpaper, 5, 100);
        watch.enter(5, 6, 200);
        assert!(!watch.restored(6, 300, 7));
        for now in (400..2000).step_by(100) {
            assert!(!watch.restored(7, now, 7));
        }
    }

    #[test]
    fn folder_handoff_never_expires_an_unknown_static_app() {
        let mut watch = Canvas::default();
        watch.signal(Signal::Folder, 5, 30);
        watch.enter(5, 6, 50);
        assert!(!watch.wallpaper(6));
        assert!(watch.folder(6));
        assert!(!watch.folder(5));
        assert!(!watch.restored(6, 100, 7));
        watch.signal(Signal::Handoff, 6, 120);
        assert!(!watch.folder(6));
        for now in (130..5000).step_by(30) {
            assert!(!watch.restored(6, now, 8));
        }
        watch.signal(Signal::Folder, 7, 100);
        watch.signal(Signal::Handoff, 7, 110);
        assert!(!watch.opening(7, 120));
    }

    #[test]
    fn palmshift_needs_a_fresh_capture_and_never_gets_wallpaper_controls() {
        let mut watch = Canvas::default();
        watch.signal(Signal::Folder, 3, 10);
        watch.enter(3, 4, 20);
        watch.signal(Signal::Handoff, 4, 90);
        watch.signal(Signal::Palmshift, 4, 100);
        assert!(watch.opening(4, 110));
        watch.enter(4, 5, 115);
        assert!(!watch.opening(5, 120));
        assert!(!watch.wallpaper(5));
        assert!(!watch.folder(5));
        assert!(watch.interactive(5));
        for now in (150..800).step_by(50) {
            assert!(!watch.restored(5, now, now / 50));
        }
        for now in (800..1250).step_by(50) {
            assert!(!watch.restored(5, now, 17));
        }
        assert!(watch.restored(5, 1250, 17));
    }

    #[test]
    fn folder_back_and_wallpaper_stay_independent() {
        let mut watch = Canvas::default();
        watch.signal(Signal::Folder, 2, 10);
        watch.enter(2, 3, 30);
        for now in (100..550).step_by(50) {
            assert!(!watch.restored(3, now, 13));
        }
        assert!(watch.restored(3, 550, 13));
        watch.signal(Signal::Wallpaper, 4, 560);
        watch.enter(4, 5, 600);
        watch.signal(Signal::Handoff, 5, 620);
        assert!(watch.wallpaper(5));
        watch.advance(6);
        assert!(watch.wallpaper(6));
    }

    #[test]
    fn unrelated_inventory_commands_do_not_claim_a_page() {
        assert_eq!(
            signal(b"Palmshift.Inventory9.command", br#""tower?""#),
            Some(Signal::Palmshift)
        );
        assert_eq!(signal(b"Palmshift.Inventory9.command", b"B12345678"), None);
        assert_eq!(
            signal(b"vise-phone-folder:ask", b"{}"),
            Some(Signal::Folder)
        );
        assert_eq!(signal(b"vise-phone-folder:ask", b"bad"), None);
        assert_eq!(
            signal(b"vise-phone-folder:open", b"{}"),
            Some(Signal::Handoff)
        );
    }

    #[test]
    fn phone_kit_needs_a_new_picture_on_open_and_reconnect() {
        let kit = signal(b"ifruit:kit_open_v1", br#""open""#).expect("kit open");
        let mut canvas = Canvas::default();
        canvas.signal(kit, 2, 9);
        assert!(canvas.requires_adapter(2, 10));
        assert!(!canvas.interactive(2));
        canvas.enter(2, 3, 20);
        assert!(canvas.requires_adapter(3, 21));
        assert!(!canvas.trap_active(3));
        canvas.signal(Signal::TrapClosed, 3, 22);
        assert!(canvas.interactive(3));
        assert!(!canvas.resume_menu(Signal::Folder, 3, 22));
        canvas.enter(8, 9, 520);
        assert!(!canvas.interactive(9));
        assert!(canvas.resume_menu(kit, 9, 530));
        canvas.enter(9, 10, 540);
        assert!(canvas.interactive(10));
    }
}
