// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional Phone Wallpaper adapter. A script revision is usable only after
//! its own canvas has been captured. Never replay input across pages.

#[cfg(windows)]
pub(crate) static INPUT: std::sync::LazyLock<std::sync::Mutex<Input>> =
    std::sync::LazyLock::new(Default::default);

#[cfg_attr(windows, derive(serde::Serialize))]
pub(crate) struct Action {
    key: &'static str,
    x: u16,
    y: u16,
    revision: u32,
}

#[derive(Default)]
pub(crate) struct Input {
    revision: u32,
    seen: u64,
    route: u32,
    displayed: u32,
    finger: Option<(f32, f32, u64, Option<&'static str>)>,
    pending: Option<(u64, Action)>,
}

impl Input {
    pub(crate) fn report(&mut self, revision: u32, now: u64) {
        if revision == 0 || revision < self.revision {
            return;
        }
        if revision != self.revision || now.saturating_sub(self.seen) > 800 {
            self.cancel();
        }
        self.revision = revision;
        self.seen = now;
    }

    pub(crate) fn bind(&mut self, route: u32, now: u64) {
        self.cancel();
        self.route = route;
        self.displayed = if now.saturating_sub(self.seen) <= 800 {
            self.revision
        } else {
            0
        };
    }

    pub(crate) fn changed(&self, route: u32) -> bool {
        self.route == route && self.displayed != self.revision
    }

    pub(crate) fn available(&self, route: u32, now: u64) -> Option<bool> {
        (route != 0 && self.route == route && self.revision != 0)
            .then(|| !self.changed(route) && now.saturating_sub(self.seen) <= 800)
    }

    pub(crate) fn cancel(&mut self) {
        self.finger = None;
        self.pending = None;
    }

    pub(crate) fn queue(&mut self, route: u32, key: &'static str, now: u64) {
        if self.available(route, now) == Some(true) && self.pending.is_none() {
            self.pending = Some((
                now,
                Action {
                    key,
                    x: 0,
                    y: 0,
                    revision: self.revision,
                },
            ));
        }
    }

    pub(crate) fn contact(&mut self, route: u32, (x, y, down): (f32, f32, bool), now: u64) {
        if self.available(route, now) != Some(true)
            || self.pending.is_some()
            || !(0.0..=1.0).contains(&x)
            || !(0.0..=1.0).contains(&y)
        {
            self.finger = None;
            return;
        }
        let Some((sx, sy, start, direction)) = self.finger.take() else {
            if down {
                self.finger = Some((x, y, now, None));
            }
            return;
        };
        let (dx, dy) = ((x - sx) * 512.0, (y - sy) * 1024.0);
        let dir = direction.or_else(|| {
            if dx.abs().max(dy.abs()) < 22.0 {
                None
            } else if dx.abs() > dy.abs() {
                Some(if dx < 0.0 { "left" } else { "right" })
            } else {
                Some(if dy < 0.0 { "up" } else { "down" })
            }
        });
        if down {
            self.finger = Some((sx, sy, start, dir));
        } else if now.saturating_sub(start) < 1200 {
            if let Some(key) = dir {
                self.queue(route, key, now);
            } else if now.saturating_sub(start) < 500 {
                self.pending = Some((
                    now,
                    Action {
                        key: "tap",
                        x: (sx * 690.0) as u16,
                        y: (sy * 1206.0) as u16,
                        revision: self.revision,
                    },
                ));
            }
        }
    }

    pub(crate) fn take(&mut self, route: u32, now: u64) -> Option<Action> {
        let (at, action) = self.pending.take()?;
        (self.available(route, now) == Some(true) && now.saturating_sub(at) < 200).then_some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Input {
        let mut i = Input::default();
        i.report(9, 10);
        assert_eq!(i.available(4, 20), None);
        i.bind(4, 20);
        assert_eq!(i.available(4, 50), Some(true));
        i
    }

    #[test]
    fn only_a_complete_tap_in_one_revision_can_select() {
        let mut i = page();
        i.contact(4, (0.8, 0.25, true), 50);
        i.contact(4, (0.8, 0.25, false), 80);
        let a = i.take(4, 100).unwrap();
        assert_eq!((a.key, a.x, a.y, a.revision), ("tap", 552, 301, 9));
        assert!(i.take(4, 100).is_none());
        i.contact(4, (0.3, 0.2, true), 110);
        i.report(10, 120);
        assert!(i.changed(4));
        assert_eq!(i.available(4, 130), Some(false));
        i.bind(5, 130);
        i.contact(5, (0.3, 0.2, false), 140);
        assert!(i.take(5, 145).is_none());
    }

    #[test]
    fn a_swipe_can_move_the_highlight_but_cannot_confirm() {
        let mut i = page();
        i.contact(4, (0.5, 0.4, true), 80);
        i.contact(4, (0.5, 0.6, true), 110);
        i.contact(4, (0.5, 0.42, false), 160);
        assert_eq!(i.take(4, 180).unwrap().key, "down");
        i.contact(4, (0.6, 0.5, true), 200);
        i.cancel();
        i.contact(4, (0.6, 0.5, false), 210);
        assert!(i.take(4, 220).is_none());
    }

    #[test]
    fn expire_commands_on_focus_page_or_lease_change() {
        let mut i = page();
        i.queue(4, "A", 80);
        assert!(i.take(4, 500).is_none());
        i.queue(4, "B", 510);
        assert!(i.take(5, 520).is_none());
        assert_eq!(i.available(4, 1300), Some(false));
        i.report(9, 1400);
        i.queue(4, "B", 1410);
        i.report(10, 1420);
        assert!(i.take(4, 1430).is_none());
        i.bind(5, 1450);
        i.queue(5, "A", 1460);
        i.cancel();
        assert!(i.take(5, 1470).is_none());
    }
}
