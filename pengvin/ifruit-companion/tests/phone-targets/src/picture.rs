//! One layout for drawing and hit testing. Opaque RGBA in the app's orientation.
use super::{CARDS, LOCKED, View};
use pengvin_mod::phone::{SCREEN_HEIGHT, SCREEN_WIDTH};

type Colour = [u8; 4];
const PAPER: Colour = [13, 23, 44, 255];
const INK: Colour = [244, 249, 255, 255];
const MINT: Colour = [102, 243, 207, 255];
const MUTED: Colour = [133, 149, 173, 255];
const TILE: Colour = [37, 53, 82, 255];

#[derive(Clone, Copy)]
pub(super) struct Rect(usize, usize, usize, usize);

impl Rect {
    // Rounded corners are gaps, just as they are in the image.
    pub(super) fn contains(self, px: usize, py: usize) -> bool {
        let Self(x, y, w, h) = self;
        if !(x..x + w).contains(&px) || !(y..y + h).contains(&py) {
            return false;
        }
        let r = 22;
        let dx = px.abs_diff(px.clamp(x + r, x + w - r - 1));
        let dy = py.abs_diff(py.clamp(y + r, y + h - r - 1));
        dx * dx + dy * dy <= r * r
    }
}

impl View {
    pub(super) fn card(self, i: usize) -> Rect {
        if self.side {
            Rect(32 + 492 * (i % 2), 120 + 190 * (i / 2), 468, 160)
        } else {
            Rect(32, 200 + 196 * i, 448, 160)
        }
    }

    pub(super) fn back(self) -> Rect {
        self.card(LOCKED)
    }

    pub(super) fn render(self) -> Vec<u8> {
        let w = if self.side {
            SCREEN_HEIGHT
        } else {
            SCREEN_WIDTH
        } as usize;
        let mut image = Image {
            w,
            pixels: vec![PAPER; (SCREEN_WIDTH * SCREEN_HEIGHT) as usize],
        };
        let heading = if self.detail {
            CARDS[self.selected]
        } else {
            "TARGETS"
        };
        if self.side && !self.detail {
            image.text(34, 40, heading, 7, INK);
            image.text(748, 51, "POSTCARDS", 4, MINT);
        } else {
            let (x, y) = if self.side { (548, 124) } else { (36, 46) };
            image.text(x, y, "POSTCARDS", 4, MINT);
            image.text(x, y + 50, heading, 8, INK);
        }
        if self.detail {
            let scene = if self.side {
                Rect(32, 34, 468, 436)
            } else {
                Rect(32, 200, 448, 552)
            };
            image.scene(scene, self.selected);
            let back @ Rect(x, y, _, _) = self.back();
            image.fill(back, MINT);
            image.text(x + 102, y + 55, "< BACK", 7, PAPER);
        } else {
            for (i, name) in CARDS.iter().enumerate() {
                let card @ Rect(x, y, w, _) = self.card(i);
                let (tile, text) = match i {
                    LOCKED => ([25, 37, 59, 255], MUTED),
                    _ if i == self.selected => (MINT, PAPER),
                    _ => (TILE, INK),
                };
                image.fill(card, tile);
                image.scene(Rect(x + 20, y + 20, 120, 120), i);
                image.text(x + 168, y + 59, name, 6, text);
                image.text(
                    x + w - 60,
                    y + 59,
                    if i == LOCKED { "#" } else { ">" },
                    6,
                    text,
                );
            }
        }
        image.pixels.into_flattened()
    }
}

pub(super) fn icon() -> Vec<u8> {
    let mut icon = Image {
        w: 128,
        pixels: vec![MINT; 128 * 128],
    };
    icon.scene(Rect(6, 6, 116, 116), 0);
    icon.pixels.into_flattened()
}

struct Image {
    w: usize,
    pixels: Vec<Colour>,
}

impl Image {
    fn fill(&mut self, rect: Rect, colour: Colour) {
        let Rect(x, y, w, h) = rect;
        for py in y..y + h {
            for px in x..x + w {
                if rect.contains(px, py) {
                    self.pixels[py * self.w + px] = colour;
                }
            }
        }
    }

    // A sun over water, a skyline, a mountain ridge, or a dim night sky.
    fn scene(&mut self, rect: Rect, i: usize) {
        let Rect(x, y, w, h) = rect;
        for py in y..y + h {
            let v = (py - y) * 120 / h;
            for px in x..x + w {
                if !rect.contains(px, py) {
                    continue;
                }
                let u = (px - x) * 120 / w;
                let sun = px.abs_diff(x + w * 2 / 3).pow(2) + py.abs_diff(y + h / 3).pow(2)
                    <= (w.min(h) / 6).pow(2);
                let colour = match i {
                    0 if v >= 72 && (v - 72) % 14 < 4 && u.abs_diff(80) < 27 => {
                        [255, 240, 180, 255]
                    }
                    0 if v >= 68 => [22, 133, 170, 255],
                    0 if sun => [255, 242, 144, 255],
                    0 => [254, 126, 96, 255],
                    1 if v >= [76, 48, 66, 23, 56, 80][u / 20] => {
                        if u % 10 < 4 && v % 14 < 6 {
                            MINT
                        } else {
                            PAPER
                        }
                    }
                    1 => [168, 153, 255, 255],
                    2 if v >= 48 + u.abs_diff(83) => [26, 97, 90, 255],
                    2 if v >= 27 + u.abs_diff(39) => [44, 168, 126, 255],
                    2 if sun => INK,
                    2 => [132, 229, 248, 255],
                    _ if sun => MUTED,
                    _ => TILE,
                };
                self.pixels[py * self.w + px] = colour;
            }
        }
    }

    fn text(&mut self, x: usize, y: usize, label: &str, scale: usize, colour: Colour) {
        for (i, ch) in label.chars().enumerate() {
            let lines: [u8; 7] = match ch {
                'A' => [14, 17, 17, 31, 17, 17, 17],
                'B' => [30, 17, 17, 30, 17, 17, 30],
                'C' => [15, 16, 16, 16, 16, 16, 15],
                'D' => [30, 17, 17, 17, 17, 17, 30],
                'E' => [31, 16, 16, 30, 16, 16, 31],
                'G' => [15, 16, 16, 23, 17, 17, 15],
                'H' => [17, 17, 17, 31, 17, 17, 17],
                'I' => [31, 4, 4, 4, 4, 4, 31],
                'K' => [17, 18, 20, 24, 20, 18, 17],
                'L' => [16, 16, 16, 16, 16, 16, 31],
                'N' => [17, 25, 25, 21, 19, 19, 17],
                'O' => [14, 17, 17, 17, 17, 17, 14],
                'P' => [30, 17, 17, 30, 16, 16, 16],
                'R' => [30, 17, 17, 30, 20, 18, 17],
                'S' => [15, 16, 16, 14, 1, 1, 30],
                'T' => [31, 4, 4, 4, 4, 4, 4],
                'Y' => [17, 17, 10, 4, 4, 4, 4],
                '>' => [16, 8, 4, 2, 4, 8, 16],
                '<' => [1, 2, 4, 8, 4, 2, 1],
                '#' => [14, 17, 17, 31, 27, 27, 31], // padlock
                _ => continue,
            };
            for (row, bits) in lines.into_iter().enumerate() {
                for col in 0..5 {
                    if bits & (16 >> col) == 0 {
                        continue;
                    }
                    for py in y + row * scale..y + (row + 1) * scale {
                        let start = py * self.w + x + (6 * i + col) * scale;
                        self.pixels[start..start + scale].fill(colour);
                    }
                }
            }
        }
    }
}
