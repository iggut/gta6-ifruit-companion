// SPDX-License-Identifier: GPL-3.0-or-later
//! Direct controls for the optional Phone Maps build. A tap on terrain
//! only aims. A separate button uses the same icon snapping as Enter.
use crate::{
    Act, Camera, Canvas, Known, Maps, View,
    ifruit_app::{Registration, TouchApp},
    lock, nav,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Page {
    view: View,
    pub(crate) waypoint: Option<[f32; 2]>,
    pub(crate) action: Act,
    strip: bool,
}
impl Page {
    pub(crate) fn new(view: View, k: &Known) -> Self {
        Self {
            view,
            waypoint: k.waypoint,
            action: view.accept(&k.shown, k.waypoint),
            strip: !k.routes.is_empty(),
        }
    }
    // Animation changes the terrain every frame. Keep the route live while
    // its controls and their exact effects (including snapped IDs) agree.
    fn same_controls(self, other: Self) -> bool {
        self.view.wide == other.view.wide
            && self.view.follow == other.view.follow
            && self.strip == other.strip
            && self.action == other.action
            && self.waypoint == other.waypoint
    }
    pub(crate) fn valid(self, known: &Known, camera: &Camera) -> bool {
        !camera.held() && self.same_controls(Self::new(camera.view(), known))
    }
    fn controls(self) -> [(i32, i32, &'static str, Command); 4] {
        let left = self.view.size()[0] as i32 / 2 - 232;
        let verb = match self.action {
            Act::None => "AIM",
            Act::Set(..) => "SET PIN",
            Act::Clear => "CLEAR",
        };
        [
            (left, 76, "-", Command::Zoom(-1)),
            (left + 86, 76, "+", Command::Zoom(1)),
            (left + 172, 136, "FOLLOW", Command::Follow),
            (left + 318, 146, verb, Command::Pin),
        ]
    }
    fn hit(self, x: u32, y: u32) -> Option<Command> {
        let [w, h] = self.view.size();
        if x >= w as u32 || y >= h as u32 || (self.strip && y < 95 && (!self.view.wide || x < 440))
        {
            return None;
        }
        if y < h as u32 - 124 {
            return Some(Command::Aim([x as f32, y as f32]));
        }
        if !(h as u32 - 110..h as u32 - 34).contains(&y) {
            return None;
        }
        self.controls()
            .into_iter()
            .find(|&(left, width, _, _)| (left..left + width).contains(&(x as i32)))
            .map(|c| c.3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Aim([f32; 2]),
    Zoom(i32),
    Follow,
    Pin,
}

#[derive(Default)]
pub(crate) struct Touch {
    pub(crate) generation: u64,
    revision: u64,
    drawn: Option<Page>,
    pending: Option<(Page, Instant)>,
}
impl Touch {
    pub(crate) fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.drawn = None;
        self.pending = None;
    }
    pub(crate) fn take(&mut self) -> Option<Page> {
        let (page, at) = self.pending.take()?;
        self.reset();
        (at.elapsed() <= Duration::from_millis(300)).then_some(page)
    }
    fn publish(&mut self, page: Page, paint: impl FnOnce(u64) -> bool) -> bool {
        if self.drawn.is_none_or(|old| !old.same_controls(page)) {
            self.revision = self.revision.wrapping_add(1).max(1);
        }
        self.drawn = None;
        if !paint(self.revision) {
            return false;
        }
        self.drawn = Some(page);
        true
    }
    pub(crate) fn paint(
        &mut self,
        generation: u64,
        app: &Registration,
        page: Page,
        picture: &mut Canvas,
    ) -> bool {
        if generation != self.generation || self.pending.is_some() {
            return false;
        }
        if app.supports_tap() {
            draw(picture, page);
        }
        self.publish(page, |rev| app.paint(rev, &picture.px))
    }
    fn apply(
        &mut self,
        revision: u64,
        x: u32,
        y: u32,
        k: &Known,
        c: &mut Camera,
        player: [f32; 2],
    ) {
        let Some(page) = self.drawn else { return };
        if revision != self.revision || !page.valid(k, c) {
            return;
        }
        let Some(cmd) = page.hit(x, y) else { return };
        self.reset();
        match cmd {
            Command::Aim(point) => c.aim(point),
            Command::Zoom(by) => c.wheel(by),
            Command::Follow => c.recentre(player),
            Command::Pin if page.action == Act::None => {
                let [w, h] = page.view.size();
                c.aim([w / 2., h / 2.]);
            }
            Command::Pin => self.pending = Some((page, Instant::now())),
        }
    }
}

impl TouchApp for Maps {
    fn tap(&self, revision: u64, x: u32, y: u32) {
        let Some(player) = *lock(&self.0.player) else {
            return;
        };
        // Same lock order as Shared::accept. Never invoke a title operation
        // from this callback. The next script tick rechecks the waypoint.
        let k = lock(&self.0.known);
        let mut camera = lock(&self.0.camera);
        let mut touch = lock(&self.0.touch);
        if self.0.is_open() {
            touch.apply(revision, x, y, &k, &mut camera, player.at);
        }
    }
}

fn draw(screen: &mut Canvas, page: Page) {
    let mut ink = Vec::new();
    let cy = screen.h as i32 - 72;
    for (left, width, label, cmd) in page.controls() {
        let cx = left + width / 2;
        let colour = match cmd {
            Command::Pin if page.action == Act::Clear => [168., 53., 54.],
            Command::Pin => [16., 96., 163.],
            Command::Follow if page.view.follow => [19., 106., 89.],
            _ => [24., 32., 47.],
        };
        for y in cy - 38..cy + 38 {
            for x in left..left + width {
                let dx = ((x - cx).abs() - width / 2 + 22).max(0) as f32;
                let dy = ((y - cy).abs() - 16).max(0) as f32;
                let a = (22. - dx.hypot(dy)).clamp(0., 1.);
                nav::dot(screen, x as usize, y as usize, colour, a * 0.96);
            }
        }
        // A compact stroke alphabet at native resolution. Render all
        // labels in one pass with Maps' own antialiased path rasterizer.
        let scale = if label.len() == 1 { 8. } else { 4. };
        let pitch = scale * 4.5;
        let start = cx as f32 - pitch * (label.len() - 1) as f32 / 2. - 1.5 * scale;
        for (i, ch) in label.chars().enumerate() {
            let paths = match ch {
                '-' => "0333",
                '+' => "0333 2026",
                'A' => "060210203236 0333",
                'C' => "301001051636",
                'E' => "30000636 0323",
                'F' => "300006 0323",
                'I' => "0030 2026 0636",
                'L' => "000636",
                'M' => "0600233036",
                'N' => "06003630",
                'O' => "100105162635312010",
                'P' => "06002031322303",
                'R' => "06002031322303 1336",
                'S' => "30100102132334352606",
                'T' => "0030 2026",
                'W' => "0006133630",
                _ => continue,
            };
            for line in paths.split_whitespace() {
                let center = if line == "2026" { 0.5 } else { 0. };
                ink.push(
                    line.as_bytes()
                        .chunks_exact(2)
                        .map(|p| {
                            [
                                start
                                    + i as f32 * pitch
                                    + (f32::from(p[0] - b'0') - center) * scale,
                                cy as f32 + (f32::from(p[1] - b'0') - 3.) * scale,
                            ]
                        })
                        .collect(),
                );
            }
        }
    }
    nav::lines(screen, &ink, 2., [255.; 3]);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page(t: &mut Touch, c: &Camera, k: &Known) -> u64 {
        assert!(t.publish(Page::new(c.view(), k), |_| true));
        t.revision
    }

    #[test]
    fn aim_then_explicitly_set_and_clear_once() {
        let (mut t, mut c, mut k) = (Touch::default(), Camera::default(), Known::default());
        let player = [180., 240.];
        let view = c.tick(0.01, player, 0.8, true);
        let target = view.to_world([145., 320.]);
        let first = page(&mut t, &c, &k);
        t.apply(first, 145, 320, &k, &mut c, player);
        assert_eq!(c.view().middle, target);
        assert!(!c.view().follow);
        t.apply(first, 400, 952, &k, &mut c, player);
        assert!(t.take().is_none());
        k.shown.push((82, target));
        let second = page(&mut t, &c, &k);
        t.apply(second, 400, 952, &k, &mut c, player);
        assert_eq!(t.take().unwrap().action, Act::Set(target, Some(82)));
        assert!(t.take().is_none());
        k.waypoint = Some(target);
        let third = page(&mut t, &c, &k);
        t.apply(third, 400, 952, &k, &mut c, player);
        assert_eq!(t.take().unwrap().action, Act::Clear);
        let fourth = page(&mut t, &c, &k);
        t.apply(fourth, 245, 952, &k, &mut c, player);
        assert!(c.view().follow);
    }

    #[test]
    fn movement_and_zoom_keep_controls_live_but_new_targets_invalidate() {
        let (mut t, mut c, mut k) = (Touch::default(), Camera::default(), Known::default());
        c.tick(0.02, [0., 0.], 0., true);
        let first = page(&mut t, &c, &k);
        let drawn = t.drawn.unwrap();
        c.wheel(1);
        c.tick(0.05, [100., 20.], 1., true);
        assert_ne!(drawn.view, c.view());
        assert!(drawn.valid(&k, &c));
        assert_eq!(page(&mut t, &c, &k), first);
        assert_eq!(t.drawn.unwrap().view, c.view());
        c.aim([220., 320.]);
        let aimed = page(&mut t, &c, &k);
        assert_ne!(aimed, first);
        c.wheel(-1);
        c.tick(0.05, [100., 20.], 1., true);
        assert_eq!(page(&mut t, &c, &k), aimed);
        let target = c.view().middle;
        k.shown.push((42, target));
        assert!(!t.drawn.unwrap().valid(&k, &c));
        let snapped = page(&mut t, &c, &k);
        assert_ne!(snapped, aimed);
        k.shown[0].1[0] += 0.1;
        assert_ne!(page(&mut t, &c, &k), snapped);
    }

    #[test]
    fn reject_wrong_view_held_keys_changed_pin_and_failed_publish() {
        let (mut t, mut c, mut k) = (Touch::default(), Camera::default(), Known::default());
        let player = [0., 0.];
        c.tick(0.02, player, 0., false);
        c.aim([256., 300.]);
        let original = page(&mut t, &c, &k);
        assert_eq!(page(&mut t, &c, &k), original);
        k.waypoint = Some(c.view().middle);
        t.apply(original, 402, 952, &k, &mut c, player);
        assert!(t.take().is_none());
        let next = page(&mut t, &c, &k);
        assert_ne!(next, original);
        c.go(0, false, true);
        t.apply(next, 402, 952, &k, &mut c, player);
        assert!(t.take().is_none());
        c.go(0, false, false);
        c.rotated(true);
        t.apply(next, 690, 440, &k, &mut c, player);
        assert!(t.take().is_none());
        assert!(!t.publish(Page::new(c.view(), &k), |_| false));
        assert!(t.drawn.is_none());
        let wide = page(&mut t, &c, &k);
        t.apply(wide, 690, 440, &k, &mut c, player);
        assert!(t.pending.is_some());
        t.reset();
        assert!(t.take().is_none());
    }

    #[test]
    fn both_orientations_share_visible_bounds_and_route_exclusion() {
        let mut c = Camera::default();
        for wide in [false, true] {
            c.rotated(wide);
            let mut p = Page::new(c.view(), &Known::default());
            p.strip = true;
            let [w, h] = p.view.size().map(|x| x as u32);
            assert_eq!(p.hit(25, 70), None);
            assert_eq!(p.hit(w, 200), None);
            assert_eq!(p.hit(25, h - 5), None);
            assert_eq!(p.hit(w / 2 - 150, h - 72), None);
            let mut canvas = Canvas {
                w: w as usize,
                h: h as usize,
                px: vec![0; 4 * (w * h) as usize],
            };
            draw(&mut canvas, p);
            for (left, width, _, cmd) in p.controls() {
                let x = (left + width / 2) as u32;
                assert_eq!(p.hit(x, h - 72), Some(cmd));
                let offset = 4 * ((h - 72) * w + x) as usize;
                assert!(canvas.px[offset..offset + 3].iter().any(|&v| v != 0));
            }
        }
    }
}
