// SPDX-License-Identifier: GPL-3.0-or-later
//! Phone Wallpaper 1.0 draws every game frame, including a stationary menu.
//! Other VISE canvases can be static indefinitely. Only match this mod's own
//! opening event, then require ongoing native draws with no intervening canvas.

#[derive(Default)]
pub(crate) struct Wallpaper {
    route: u32,
    native: Option<(u64, u64, u64)>,
}

impl Wallpaper {
    pub(crate) fn owns(&self, route: u32) -> bool {
        route != 0 && self.route == route
    }

    pub(crate) fn advance(&mut self, route: u32) {
        self.route = route;
        self.native = None;
    }

    pub(crate) fn enter(&mut self, request: Option<(u32, u64)>, old: u32, route: u32, now: u64) {
        *self = Self::default();
        if let Some((expected, start)) = request
            && expected == old
            && old != 0
            && now.saturating_sub(start) < 2000
        {
            self.advance(route);
        }
    }

    // Called only for completed retail frames. A gap restarts confirmation,
    // as does a canvas draw even if its readback was skipped or identical.
    pub(crate) fn restored(&mut self, route: u32, now: u64, draws: u64) -> bool {
        if !self.owns(route) {
            *self = Self::default();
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
        *self = Self::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_open_or_unrelated_app_never_expires() {
        for request in [None, Some((0, 100)), Some((4, 100)), Some((5, 100))] {
            let mut watch = Wallpaper::default();
            watch.enter(request, 5, 6, 2200);
            for now in (2200..7000).step_by(25) {
                assert!(!watch.restored(6, now, 15));
            }
        }
    }

    #[test]
    fn live_canvas_and_render_stall_do_not_release_controls() {
        let mut watch = Wallpaper::default();
        watch.enter(Some((5, 10)), 5, 6, 150);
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
        let mut watch = Wallpaper::default();
        watch.enter(Some((5, 100)), 5, 6, 200);
        assert!(!watch.restored(6, 300, 7));
        for now in (400..2000).step_by(100) {
            assert!(!watch.restored(7, now, 7));
        }
    }
}
