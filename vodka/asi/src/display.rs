// SPDX-License-Identifier: GPL-3.0-or-later
//! These three VISE pages redraw every tick. A quiet canvas from any other
//! app can be a valid static page, even with the home screen drawing beneath.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Wallpaper,
    Folder,
    Palmshift,
    Handoff,
}

pub(crate) fn signal(topic: &[u8], payload: &[u8]) -> Option<Signal> {
    match (topic, payload) {
        (b"phone_background", br#"{"kind":"press"}"#) => Some(Signal::Wallpaper),
        // Luau can serialize an empty table as an object or an array.
        (b"vise-phone-folder:ask", b"{}" | b"[]") => Some(Signal::Folder),
        // The folder is giving up the screen. Never assume the next app
        // also draws continuously, even if its identifier is unknown.
        (b"vise-phone-folder:open", _) => Some(Signal::Handoff),
        (b"Palmshift.Inventory9.command", br#""tower?""#) => Some(Signal::Palmshift),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct Canvas {
    request: Option<(Signal, u32, u64)>,
    owner: Option<Signal>,
    previous_folder: Option<u32>,
    route: u32,
    native: Option<(u64, u64, u64)>,
}

impl Canvas {
    pub(crate) fn signal(&mut self, event: Signal, route: u32, now: u64) {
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

    pub(crate) fn enter(&mut self, old: u32, route: u32, now: u64) {
        self.previous_folder = None;
        self.owner = self.request.filter(|_| self.opening(old, now)).map(|r| r.0);
        self.request = None;
        self.advance(route);
    }

    // Called only for completed retail frames. A gap restarts confirmation,
    // as does a canvas draw even if its readback was skipped or identical.
    pub(crate) fn restored(&mut self, route: u32, now: u64, draws: u64) -> bool {
        if self.owner.is_none() || self.route != route || route == 0 {
            self.native = None;
            return false;
        }
        let start = match self.native {
            Some((since, last, previous))
                if previous == draws && now.saturating_sub(last) < 200 =>
            {
                since
            }
            _ => now,
        };
        self.native = Some((start, now, draws));
        if now.saturating_sub(start) < 450 {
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
}
