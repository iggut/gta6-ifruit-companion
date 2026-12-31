// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional touch for VISE Apps, Palmshift, Phone Wallpaper, TRAP and
//! phone-kit. A script revision is usable only after
//! its own canvas has been captured. Never replay input across pages.

#[cfg(windows)]
pub(crate) static INPUT: std::sync::LazyLock<std::sync::Mutex<Input>> =
    std::sync::LazyLock::new(Default::default);

#[derive(Default)]
#[cfg_attr(windows, derive(serde::Serialize))]
pub(crate) struct Action {
    key: &'static str,
    x: u16,
    y: u16,
    to_x: u16,
    to_y: u16,
    gesture: u32,
    revision: u32,
}

// Shared with companion_take_canvas and its VISE event dispatch in plugin.cpp.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Channel {
    #[default]
    Wallpaper = 0,
    Trap = 1,
    Folder = 2,
    Palmshift = 3,
    PhoneKit = 4,
}

impl Channel {
    pub(crate) fn from_topic(topic: &[u8]) -> Option<Self> {
        match topic {
            b"ifruit:kit_v1" => Some(Self::PhoneKit),
            b"ifruit:wallpaper_v1" => Some(Self::Wallpaper),
            b"ifruit:trap_v1" => Some(Self::Trap),
            b"ifruit:folder_v1" => Some(Self::Folder),
            b"ifruit:palmshift_v1" => Some(Self::Palmshift),
            _ => None,
        }
    }
}

#[derive(Default)]
#[cfg_attr(windows, derive(serde::Deserialize), serde(default))]
pub(crate) struct Page {
    pub(crate) revision: u32,
    editor: bool,
    full: bool,
    browsing: bool,
}

#[derive(Default)]
pub(crate) struct Input {
    browsing: bool,
    pub(crate) channel: Channel,
    handing_over: bool,
    revision: u32,
    seen: u64,
    route: u32,
    displayed: u32,
    editor: bool,
    full: bool,
    gesture: u32,
    finger: Option<(f32, f32, u64, Option<&'static str>)>,
    pending: Option<(u64, Action)>,
}

impl Input {
    pub(crate) fn start(&mut self, channel: Channel) {
        *self = Self {
            channel,
            ..Self::default()
        };
    }

    pub(crate) fn page(&mut self, channel: Channel, page: Page, now: u64) {
        if self.handing_over
            || channel != self.channel
            || page.revision == 0
            || page.revision < self.revision
        {
            return;
        }
        let browsing = channel == Channel::Palmshift && page.browsing;
        if self.browsing != browsing {
            self.cancel();
        }
        self.browsing = browsing;
        let photo = channel == Channel::Wallpaper;
        self.report(page.revision, photo && page.editor, photo && page.full, now);
    }

    pub(crate) fn report(&mut self, revision: u32, editor: bool, full: bool, now: u64) {
        if revision == 0 || revision < self.revision {
            return;
        }
        if revision != self.revision || now.saturating_sub(self.seen) > 800 {
            self.cancel();
        }
        self.editor = editor;
        self.full = full;
        self.revision = revision;
        self.seen = now;
    }

    // The folder can keep drawing after launching a child. Pending
    // gestures must stop at launch, even before the child's first frame.
    pub(crate) fn handoff(&mut self, route: u32) {
        if self.channel == Channel::Folder && self.route == route {
            self.cancel();
            self.handing_over = true;
        }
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
        (route != 0 && self.route == route && self.revision != 0).then(|| {
            !self.handing_over && !self.changed(route) && now.saturating_sub(self.seen) <= 800
        })
    }

    pub(crate) fn photo_rows(&self, route: u32, now: u64) -> usize {
        if !self.editor || self.available(route, now) != Some(true) {
            0
        } else if self.full {
            1024
        } else {
            // gpu.cpp samples floor(y * 1206 / 1024). The toolbar begins at 900.
            (900usize * 1024).div_ceil(1206)
        }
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
                    ..Action::default()
                },
            ));
        }
    }

    pub(crate) fn contact(&mut self, route: u32, (x, y, down): (f32, f32, bool), now: u64) {
        if self.available(route, now) != Some(true)
            || self
                .pending
                .as_ref()
                .is_some_and(|(_, a)| a.key != "drag" || self.finger.is_none())
            || !(0.0..=1.0).contains(&x)
            || !(0.0..=1.0).contains(&y)
        {
            self.finger = None;
            return;
        }
        let Some((sx, sy, start, direction)) = self.finger.take() else {
            if down {
                self.gesture = self.gesture.wrapping_add(1).max(1);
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
        }
        // Only editor pages accept continuous drags. Send the original
        // anchor and latest endpoint together, including the final lift.
        // Coalescing a move must not accumulate rounding error or lose travel.
        if self.editor && dir.is_some() {
            self.pending = Some((
                now,
                Action {
                    key: "drag",
                    x: (sx * 690.0) as u16,
                    y: (sy * 1206.0) as u16,
                    to_x: (x * 690.0) as u16,
                    to_y: (y * 1206.0) as u16,
                    gesture: self.gesture,
                    revision: self.revision,
                },
            ));
        } else if !down && now.saturating_sub(start) < 1200 {
            if let Some(key) = dir {
                // TRAP and phone-kit lists follow the finger.
                let action = match (
                    matches!(self.channel, Channel::Trap | Channel::PhoneKit),
                    key,
                ) {
                    (true, "up") => "down",
                    (true, "down") => "up",
                    (true, "left") => "right",
                    (true, "right") => "left",
                    _ => key,
                };
                self.queue(route, action, now);
            } else if now.saturating_sub(start) < 500 {
                self.pending = Some((
                    now,
                    Action {
                        key: "tap",
                        x: (sx * 690.0) as u16,
                        y: (sy * 1206.0) as u16,
                        revision: self.revision,
                        ..Action::default()
                    },
                ));
            }
        }
    }

    pub(crate) fn take(&mut self, route: u32, now: u64) -> Option<Action> {
        let (at, action) = self.pending.take()?;
        // A single game tick at 4 fps takes 250 ms. Allow navigation up to
        // the portrait timeout. Never extend a payment or other confirmation.
        let navigation = self.channel == Channel::Folder
            || (self.channel == Channel::Palmshift && (self.browsing || action.key == "B"));
        let expiry = if navigation { 350 } else { 200 };
        (self.available(route, now) == Some(true) && now.saturating_sub(at) < expiry)
            .then_some(action)
    }
}

// Phone Wallpaper 1.0.0 pre-darkens the photo for the game's phone
// display. Its PNG controls already carry display values. Only reverse
// that curve on the captured photo, leaving the mod and its Save untouched.
pub(crate) fn correct_photo(rgba: &mut [u8], rows: usize) {
    static DISPLAY: std::sync::LazyLock<[u8; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| ((i as f32 / 255.0).powf(1.0 / 2.2) * 255.0).round() as u8)
    });
    let table = &*DISPLAY;
    for pixel in rgba[..rows * 512 * 4].as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            *channel = table[*channel as usize];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(revision: u32) -> Page {
        Page {
            revision,
            ..Default::default()
        }
    }

    fn photo(revision: u32) -> Page {
        Page {
            editor: true,
            full: true,
            ..menu(revision)
        }
    }

    #[test]
    fn trap_requires_its_own_fresh_revision_and_cancels_cross_page_touches() {
        let mut input = page();
        input.queue(4, "A", 51);
        input.start(Channel::Trap);
        input.page(Channel::Wallpaper, photo(88), 52);
        input.bind(5, 53);
        assert_eq!(input.available(5, 54), None);
        assert!(input.take(4, 54).is_none());
        input.page(Channel::Trap, photo(1), 56);
        assert_eq!(input.available(5, 57), Some(false));
        input.bind(6, 58);
        assert_eq!(input.photo_rows(6, 59), 0);
        input.contact(6, (0.4, 0.7, true), 60);
        input.contact(6, (0.4, 0.4, false), 75);
        assert_eq!(input.take(6, 76).unwrap().key, "down");
        input.contact(6, (0.4, 0.7, true), 80);
        input.page(Channel::Trap, menu(2), 81);
        input.contact(6, (0.4, 0.7, false), 82);
        assert!(input.take(6, 83).is_none());
        input.bind(7, 84);
        input.page(Channel::Wallpaper, photo(3), 800);
        assert_eq!(input.available(7, 882), Some(false));
        input.start(Channel::Wallpaper);
        input.page(Channel::Trap, menu(4), 890);
        input.bind(8, 891);
        assert_eq!(input.available(8, 892), None);
    }

    #[test]
    fn resumed_palmshift_drops_old_fingers_and_waits_for_a_current_page() {
        let mut i = Input::default();
        let channel = Channel::from_topic(b"ifruit:palmshift_v1").unwrap();
        i.start(channel);
        i.page(channel, photo(4), 12);
        i.bind(2, 13);
        assert_eq!(i.photo_rows(2, 14), 0);
        i.contact(2, (0.5, 0.7, true), 15);
        i.start(channel);
        i.page(channel, menu(4), 100);
        assert_eq!(i.available(3, 101), None);
        i.bind(4, 102);
        i.contact(4, (0.5, 0.7, false), 103);
        assert!(i.take(4, 104).is_none());
        i.contact(4, (0.5, 0.7, true), 105);
        i.contact(4, (0.5, 0.7, false), 106);
        assert_eq!(i.take(4, 107).unwrap().key, "tap");
    }

    #[test]
    fn folder_contacts_cannot_cross_selection_changes_or_launch() {
        let mut input = Input::default();
        let channel = Channel::from_topic(b"ifruit:folder_v1").unwrap();
        assert!(Channel::from_topic(b"ifruit:folder_v2").is_none());
        input.start(channel);
        input.bind(1, 2);
        assert_eq!(input.available(1, 3), None); // unmodified folder
        input.page(channel, photo(4), 4);
        assert!(input.changed(1));
        input.bind(2, 5);
        assert_eq!(input.photo_rows(2, 6), 0);
        input.contact(2, (0.2, 0.5, true), 7);
        input.page(channel, menu(5), 8);
        input.bind(3, 9);
        input.contact(3, (0.2, 0.5, false), 10);
        assert!(input.take(3, 11).is_none());
        input.contact(3, (0.2, 0.5, true), 12);
        input.contact(3, (0.6, 0.5, false), 13);
        assert_eq!(input.take(3, 14).unwrap().key, "right");
        input.queue(3, "A", 15);
        input.handoff(3);
        input.page(channel, menu(6), 16);
        assert!(input.take(3, 17).is_none());
        assert_eq!(input.available(3, 17), Some(false));
        input.start(Channel::Trap);
        input.page(channel, menu(7), 18);
        input.bind(4, 19);
        assert_eq!(input.available(4, 20), None);
    }

    fn page() -> Input {
        let mut i = Input::default();
        i.report(9, false, false, 10);
        assert_eq!(i.available(4, 20), None);
        i.bind(4, 20);
        assert_eq!(i.available(4, 50), Some(true));
        i
    }

    #[test]
    fn photo_correction_requires_the_current_editor_and_preserves_the_toolbar() {
        let mut i = page();
        assert_eq!(i.photo_rows(4, 50), 0);
        i.report(10, true, false, 60);
        assert_eq!(i.photo_rows(4, 61), 0);
        i.bind(5, 70);
        assert_eq!(i.photo_rows(4, 80), 0);
        let rows = i.photo_rows(5, 80);
        assert_eq!(rows, 765);
        let mut frame = [0, 56, 255, 37].repeat(512 * 1024);
        correct_photo(&mut frame, rows);
        let at = 512 * rows * 4;
        assert_eq!(&frame[at - 4..at], &[0, 128, 255, 37]);
        assert_eq!(&frame[at..at + 4], &[0, 56, 255, 37]);
        i.report(10, true, true, 90);
        assert_eq!(i.photo_rows(5, 100), 1024);
        assert_eq!(i.photo_rows(5, 900), 0);
        i.report(11, false, true, 920);
        i.bind(6, 930);
        assert_eq!(i.photo_rows(6, 940), 0);
    }

    #[test]
    fn editor_drag_streams_absolute_endpoints_and_preserves_lift() {
        let mut i = Input::default();
        i.report(9, true, false, 10);
        i.bind(4, 20);
        i.contact(4, (0.5, 0.25, true), 50);
        i.contact(4, (0.52, 0.25, true), 65);
        assert!(i.take(4, 66).is_none());
        i.contact(4, (0.6, 0.3, true), 70);
        i.contact(4, (0.7, 0.4, true), 75);
        let a = i.take(4, 80).unwrap();
        assert_eq!(
            (a.key, a.x, a.y, a.to_x, a.to_y),
            ("drag", 345, 301, 483, 482)
        );
        i.report(9, true, false, 300);
        i.contact(4, (0.75, 0.45, true), 310);
        i.contact(4, (0.5, 0.25, false), 320);
        let b = i.take(4, 335).unwrap();
        assert_eq!(
            (b.key, b.gesture, b.to_x, b.to_y),
            ("drag", a.gesture, 345, 301)
        );
        i.contact(4, (0.5, 0.25, true), 340);
        i.contact(4, (0.75, 0.4, false), 430);
        assert_ne!(i.take(4, 432).unwrap().gesture, b.gesture);
    }

    #[test]
    fn editor_motion_cannot_become_save_after_cancellation() {
        let mut i = Input::default();
        i.report(1, true, false, 0);
        i.bind(1, 10);
        i.contact(1, (0.5, 0.3, true), 30);
        i.contact(1, (0.55, 0.92, true), 50);
        i.cancel();
        i.contact(1, (0.55, 0.92, false), 60);
        assert!(i.take(1, 65).is_none());
        i.contact(1, (0.3, 0.3, true), 70);
        i.contact(1, (0.55, 0.92, true), 90);
        i.report(2, false, false, 100);
        assert!(i.take(1, 120).is_none());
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
        i.report(10, false, false, 120);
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
    fn navigation_survives_a_slow_tick_without_extending_confirmations() {
        for channel in [
            Channel::Folder,
            Channel::Palmshift,
            Channel::Trap,
            Channel::Wallpaper,
        ] {
            let mut i = Input::default();
            i.start(channel);
            i.page(channel, menu(1), 5);
            i.bind(2, 6);
            i.queue(2, "B", 10);
            let menu = matches!(channel, Channel::Folder | Channel::Palmshift);
            assert_eq!(i.take(2, 260).is_some(), menu);
            i.queue(2, "A", 270);
            assert_eq!(i.take(2, 520).is_some(), channel == Channel::Folder);
            i.report(1, false, false, 530);
            i.queue(2, "B", 540);
            assert!(i.take(2, 890).is_none());
        }
    }

    #[test]
    fn a_slow_catalog_tap_cannot_cross_to_a_payment_page() {
        let mut i = Input::default();
        let c = Channel::Palmshift;
        i.start(c);
        let catalog = || Page {
            revision: 7,
            browsing: true,
            ..Page::default()
        };
        i.page(c, catalog(), 10);
        i.bind(4, 20);
        i.contact(4, (0.2, 0.3, true), 30);
        i.contact(4, (0.2, 0.3, false), 60);
        assert_eq!(i.take(4, 310).unwrap().key, "tap");
        i.queue(4, "A", 320);
        i.page(
            c,
            Page {
                revision: 8,
                ..Page::default()
            },
            340,
        );
        i.bind(5, 350);
        assert!(i.take(5, 360).is_none());
        i.page(c, catalog(), 370);
        i.queue(5, "A", 380);
        assert!(i.take(5, 580).is_none());
    }

    #[test]
    fn expire_commands_on_focus_page_or_lease_change() {
        let mut i = page();
        i.queue(4, "A", 80);
        assert!(i.take(4, 500).is_none());
        i.queue(4, "B", 510);
        assert!(i.take(5, 520).is_none());
        assert_eq!(i.available(4, 1300), Some(false));
        i.report(9, false, false, 1400);
        i.queue(4, "B", 1410);
        i.report(10, false, false, 1420);
        assert!(i.take(4, 1430).is_none());
        i.bind(5, 1450);
        i.queue(5, "A", 1460);
        i.cancel();
        assert!(i.take(5, 1470).is_none());
    }

    #[test]
    fn phone_kit_taps_stay_on_the_rendered_web_page() {
        let kit = Channel::from_topic(b"ifruit:kit_v1").expect("phone-kit adapter");
        let mut input = Input::default();
        input.start(kit);
        input.page(kit, menu(1), 11);
        input.bind(7, 12);
        input.contact(7, (0.7, 0.5, true), 14);
        input.page(kit, menu(2), 15);
        input.contact(7, (0.7, 0.5, false), 16);
        assert!(input.take(7, 17).is_none());
        input.bind(8, 18);
        input.contact(8, (0.25, 0.5, true), 19);
        input.contact(8, (0.25, 0.5, false), 20);
        let a = input.take(8, 21).unwrap();
        assert_eq!((a.key, a.x, a.y, a.revision), ("tap", 172, 603, 2));
        assert!(input.take(8, 22).is_none());
        input.contact(8, (0.25, 0.75, true), 25);
        input.contact(8, (0.25, 0.45, false), 26);
        assert_eq!(input.take(8, 27).unwrap().key, "down");
    }
}
