//! Independent, idle-by-default phone app for testing the final image.
//! All changes are delivered by PengVIn's phone callbacks.
use pengvin_mod::phone::{App, Listing, PRESS_BACK, PhoneApp, SCREEN_HEIGHT, SCREEN_WIDTH};
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const COLOURS: [[u8; 4]; 4] = [
    [230, 25, 75, 255],  // red
    [40, 208, 112, 255], // green
    [30, 112, 240, 255], // blue
    [255, 210, 30, 255], // yellow
];

/// Four bright quadrants, a white mark at the top and a dark one at the bottom.
fn pattern(w: usize, h: usize, step: u32) -> Vec<u8> {
    let mut pixels = vec![0; w * h * 4];
    for (y, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
        let offset = (step as usize + 2 * usize::from(y >= h / 2)) % 4;
        let (left, right) = row.split_at_mut(w * 2);
        left.as_chunks_mut::<4>().0.fill(COLOURS[offset]);
        right.as_chunks_mut::<4>().0.fill(COLOURS[(offset + 1) % 4]);
        if y < h / 12 || y >= h - h / 12 {
            let mark = if y < h / 12 { 255 } else { 12 };
            row[w..3 * w]
                .as_chunks_mut::<4>()
                .0
                .fill([mark, mark, mark, 255]);
        }
    }
    pixels
}

struct Pattern {
    host: Host,
    id: AtomicU32,
    landscape: AtomicBool,
    open: AtomicBool,
    step: AtomicU32,
}

impl Pattern {
    fn paint(&self) {
        let (w, h) = (SCREEN_WIDTH as usize, SCREEN_HEIGHT as usize);
        let (w, h) = if self.landscape.load(Relaxed) {
            (h, w)
        } else {
            (w, h)
        };
        let step = self.step.load(Relaxed);
        let ok = self
            .host
            .phone()
            .paint(self.id.load(Relaxed), &pattern(w, h, step));
        self.host.log(
            if ok { LogLevel::Info } else { LogLevel::Warn },
            &format!("paint {w}x{h} step={step} accepted={ok}"),
        );
    }
}

impl App for Pattern {
    fn opened(&self) {
        self.host.log(LogLevel::Info, "opened");
        self.open.store(true, Relaxed);
        self.step.store(0, Relaxed);
        self.paint();
    }

    fn press(&self, press: u32, again: bool) -> bool {
        self.host
            .log(LogLevel::Info, &format!("press={press} repeat={again}"));
        if press == PRESS_BACK {
            return false;
        }
        self.step.fetch_add(1, Relaxed);
        self.paint();
        true
    }

    fn wheel(&self, notches: i32) {
        self.host.log(LogLevel::Info, &format!("wheel={notches}"));
        // Four colours, one step per notch in either direction.
        self.step.fetch_add(notches.rem_euclid(4) as u32, Relaxed);
        self.paint();
    }

    fn rotated(&self, landscape: bool) {
        self.host
            .log(LogLevel::Info, &format!("landscape={landscape}"));
        self.landscape.store(landscape, Relaxed);
        if self.open.load(Relaxed) {
            self.paint();
        }
    }

    fn closed(&self, why: u32) {
        self.open.store(false, Relaxed);
        self.host
            .log(LogLevel::Info, &format!("closed reason={why}"));
    }
}

struct Fixture;
declare_mod!(Fixture);

impl NativeMod for Fixture {
    fn init(host: Host) -> Result<Self, String> {
        let app = Arc::new(Pattern {
            host,
            id: AtomicU32::new(0),
            landscape: AtomicBool::new(false),
            open: AtomicBool::new(false),
            step: AtomicU32::new(0),
        });
        let icon = pattern(128, 128, 0);
        let tile = Listing {
            key: "pattern",
            name: "Pattern",
            icon: Some((128, 128, &icon)),
            flags: PhoneApp::ROTATES,
            ..Listing::default()
        };
        let id = host
            .phone()
            .add(&tile, app.clone())
            .ok_or("could not add Pattern")?;
        app.id.store(id, Relaxed);
        host.log(LogLevel::Info, &format!("registered Pattern id={id}"));
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadrant_order_and_orientation_marks() {
        for (w, h) in [(512, 1024), (1024, 512), (128, 128)] {
            for step in 0..5 {
                let data = pattern(w, h, step);
                let (px, rest) = data.as_chunks::<4>();
                assert_eq!(px.len(), w * h);
                assert!(rest.is_empty());
                for (i, (x, y)) in [(1, 1), (3, 1), (1, 3), (3, 3)].into_iter().enumerate() {
                    assert_eq!(
                        px[y * h / 4 * w + x * w / 4],
                        COLOURS[(i + step as usize) % 4]
                    );
                }
                assert_eq!(px[w / 2], [255; 4]);
                assert_eq!(px[(h - 1) * w + w / 2], [12, 12, 12, 255]);
            }
        }
    }
}
