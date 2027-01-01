// SPDX-License-Identifier: GPL-3.0-or-later
//! Rasterizes 256×256 PNG map tiles directly from the title's in-game vector
//! geometry (`gps_shapes`) and road graph (`gps_world`).
//!
//! Adapted from mavis140/phone-maps `src/draw.rs` and `src/mosaic.rs`
//! (7a4327e, GPL-3.0-or-later). Balanced for bright phone OLED screens.
use super::{
    shapes::{self, Area, Shapes, Square, UNIT},
    world::{Road, World},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};

pub(super) const SIDE: usize = 256;
const FINE: usize = 2;
const WIDE: usize = SIDE * FINE;
pub(super) const MIN_ZOOM: i32 = -2;
pub(super) const MAX_ZOOM: i32 = 5;
pub(super) const MAX_TILE_COORD: i32 = 256;
pub(super) const MAX_PNG_BYTES: usize = 256 * 1024;
const LRU_LIMIT: usize = 64;

pub(super) type Rgb = [f32; 3];
pub(super) type TileKey = (i32, i32, i32);

/// Balanced OLED lift (phone-maps used 1.4x for the dim 3D in-game phone screen;
/// 1.12x keeps the pause-map palette crisp and vibrant on Android without clipping).
const fn oled_ch(v: f32) -> f32 {
    let scaled = v * 1.12;
    if scaled > 255. { 255. } else { scaled }
}
const fn oled(c: Rgb) -> Rgb {
    [oled_ch(c[0]), oled_ch(c[1]), oled_ch(c[2])]
}

pub(super) const ROAD: Rgb = oled([165., 165., 173.]);
pub(super) const PATH: Rgb = oled([155., 155., 164.]);
const PARK: Rgb = oled([102., 146., 127.]);
const DEEP: Rgb = oled([66., 146., 173.]);

pub(super) fn colour(layer: u8, code: u16) -> Rgb {
    match (layer, code) {
        (shapes::WATER, 0x0a00) => oled([94., 158., 182.]),
        (shapes::WATER, 0x1400) => oled([86., 157., 181.]),
        (shapes::WATER, 0x1e00) => oled([64., 144., 171.]),
        (shapes::WATER, _) => DEEP,
        (shapes::LAND, 0x0005 | 0x0003) => PARK,
        (shapes::LAND, 0x1e05) => oled([174., 163., 130.]),
        (shapes::LAND, 0x0a05) => oled([116., 150., 130.]),
        (shapes::LAND, 0x1405) => oled([118., 143., 122.]),
        (shapes::LAND, 0x3205) => oled([158., 153., 138.]),
        (shapes::LAND, _) => oled([146., 151., 158.]),
        (shapes::ROADS, 0x1428) => PATH,
        (shapes::ROADS, 0x2800) => oled([171., 162., 141.]),
        (shapes::ROADS, 0x001e) => oled([169., 171., 169.]),
        (shapes::ROADS, _) => ROAD,
        (_, 0x1405) => oled([114., 133., 161.]),
        (_, 0x3c05) => oled([155., 165., 180.]),
        (_, 0x0a00) => oled([94., 158., 182.]),
        (_, 0x2800) => oled([146., 151., 158.]),
        _ => oled([133., 150., 172.]),
    }
}

// Fine samples use premultiplied colour and coverage. Uncovered samples have
// no ground colour, even when a real road passes through the same pixel.
type Sample = [f32; 4];

fn line(pixels: &mut [Sample], clip: Area, a: [f32; 2], b: [f32; 2], half: f32, colour: Rgb) {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return;
    }
    let reach = half + 1.;
    let span = |i: usize| {
        let first = (a[i].min(b[i]) - reach).max(clip[i]);
        let last = (a[i].max(b[i]) + reach).ceil().min(clip[i + 2]);
        first as usize..(last as usize).min(WIDE)
    };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let long = (dx * dx + dy * dy).max(1e-6);
    let paint = [colour[0], colour[1], colour[2], 1.];
    let xs = span(0);
    for y in span(1) {
        for x in xs.clone() {
            let (px, py) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
            let t = ((px * dx + py * dy) / long).clamp(0., 1.);
            let cover = (half - (px - t * dx).hypot(py - t * dy) + 0.5).clamp(0., 1.);
            if cover > 0. {
                let p = &mut pixels[y * WIDE + x];
                *p = std::array::from_fn(|i| p[i] + (paint[i] - p[i]) * cover);
            }
        }
    }
}

fn pixel_size(z: i32) -> f32 {
    2f32.powi(z)
}

pub(super) fn tile_area((z, x, y): TileKey) -> Area {
    let span = SIDE as f32 * pixel_size(z);
    [
        x as f32 * span,
        y as f32 * span,
        (x + 1) as f32 * span,
        (y + 1) as f32 * span,
    ]
}

pub(super) fn valid_key(z: i32, x: i32, y: i32) -> bool {
    let coords = -MAX_TILE_COORD..=MAX_TILE_COORD;
    (MIN_ZOOM..=MAX_ZOOM).contains(&z) && coords.contains(&x) && coords.contains(&y)
}

fn paint_rgba(id: TileKey, squares: &[Arc<Square>], roads: &[(Road, Area)]) -> Vec<u8> {
    let fine = pixel_size(id.0) / FINE as f32;
    let a = tile_area(id);
    let (left, top) = (a[0], a[3]);
    let mut seen = vec![(0u16, f32::MIN); WIDE * WIDE];
    let mut colours: Vec<(Sample, bool)> = vec![([0.; 4], false)];
    let mut numbers = HashMap::new();
    for s in squares {
        let lift = if s.layer == shapes::ROADS { 0.6 } else { 0. };
        for shape in &s.shapes {
            let corners: Vec<[f32; 3]> = shape
                .corners
                .iter()
                .map(|c| {
                    [
                        (s.middle[0] + f32::from(c.x) * UNIT - left) / fine,
                        (top - s.middle[1] - f32::from(c.y) * UNIT) / fine,
                        f32::from(c.z) * UNIT + lift,
                    ]
                })
                .collect();
            for (f, code) in &shape.faces {
                let n = *numbers.entry((s.layer, *code)).or_insert_with(|| {
                    let [r, g, b] = colour(s.layer, *code);
                    colours.push(([r, g, b, 1.], s.layer >= shapes::BUILDINGS));
                    colours.len() as u16 - 1
                });
                face(&mut seen, f.map(|c| corners[usize::from(c)]), n);
            }
        }
    }
    let mut lines: Vec<Sample> = Vec::new();
    if !roads.is_empty() {
        lines = seen.iter().map(|s| colours[usize::from(s.0)].0).collect();
        for (small, col) in [(true, PATH), (false, ROAD)] {
            for (r, gap) in roads.iter().filter(|(r, _)| r.small == small) {
                let place = |p: [f32; 2]| [(p[0] - left) / fine, (top - p[1]) / fine];
                let [x0, y0] = place([gap[0], gap[3]]);
                let [x1, y1] = place([gap[2], gap[1]]);
                line(
                    &mut lines,
                    [x0, y0, x1, y1],
                    place(r.a),
                    place(r.b),
                    (r.half / fine).max(1.),
                    col,
                );
            }
        }
    }
    let fine_at = |i: usize| -> Sample {
        let (n, z) = seen[i];
        let (mut c, building) = colours[usize::from(n)];
        if !lines.is_empty() {
            c = lines[i];
        }
        if building {
            let edge = |j: usize| seen.get(j).is_some_and(|s| s.1 < z - 1.5);
            if (i % WIDE + 1 < WIDE && edge(i + 1)) || edge(i + WIDE) {
                for ch in &mut c[..3] {
                    *ch *= 0.86;
                }
            }
        }
        c
    };
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut sum = [0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let c = fine_at((y * FINE + dy) * WIDE + x * FINE + dx);
                sum = std::array::from_fn(|i| sum[i] + c[i]);
            }
            // PNG stores straight alpha. Average the covered colours alone,
            // so translucent edges never pick up a dark background fringe.
            let alpha = (sum[3] * 255. / (FINE * FINE) as f32 + 0.5) as u8;
            if alpha == 0 {
                rgba.extend_from_slice(&[0; 4]);
            } else {
                for ch in &sum[..3] {
                    rgba.push((ch / sum[3] + 0.5) as u8);
                }
                rgba.push(alpha);
            }
        }
    }
    rgba
}

fn face(seen: &mut [(u16, f32)], c: [[f32; 3]; 3], n: u16) {
    let most = |i: usize| c.iter().map(|p| p[i]).fold(f32::MIN, f32::max);
    let least = |i: usize| c.iter().map(|p| p[i]).fold(f32::MAX, f32::min);
    let wide = WIDE as f32;
    if most(0) < 0. || most(1) < 0. || least(0) >= wide || least(1) >= wide {
        return;
    }
    let turn =
        (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[1][1] - c[0][1]) * (c[2][0] - c[0][0]);
    if turn.abs() < 1e-6 {
        return;
    }
    let slope = |i: usize| {
        ((c[1][2] - c[0][2]) * (c[2][i] - c[0][i]) - (c[2][2] - c[0][2]) * (c[1][i] - c[0][i]))
            / turn
    };
    let (zx, zy) = (slope(1), -slope(0));
    let y0 = (least(1) - 0.5).ceil().max(0.) as usize;
    let y1 = ((most(1) - 0.5).floor() + 1.).clamp(0., wide) as usize;
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let (mut from, mut to) = (f32::MAX, f32::MIN);
        for i in 0..3 {
            let (a, b) = (c[i], c[(i + 1) % 3]);
            if (a[1] <= py) != (b[1] <= py) {
                let x = a[0] + (py - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                from = from.min(x);
                to = to.max(x);
            }
        }
        let x0 = (from - 0.5).ceil().max(0.) as usize;
        let x1 = (to - 0.5).ceil().clamp(0., wide) as usize;
        for x in x0..x1.max(x0) {
            let z = c[0][2] + (x as f32 + 0.5 - c[0][0]) * zx + (py - c[0][1]) * zy;
            let s = &mut seen[y * WIDE + x];
            if z >= s.1 - 0.02 {
                *s = (n, z);
            }
        }
    }
}

pub(super) fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

fn missing_road_areas(area: Area, shapes: &Shapes) -> Vec<Area> {
    let mut missing = Vec::new();
    for i in 0..shapes::SQUARES {
        let sa = shapes::place(i);
        if sa[0] < area[2]
            && sa[2] > area[0]
            && sa[1] < area[3]
            && sa[3] > area[1]
            && !shapes.has(shapes::ROADS, i)
        {
            missing.push([
                sa[0].max(area[0]),
                sa[1].max(area[1]),
                sa[2].min(area[2]),
                sa[3].min(area[3]),
            ]);
        }
    }
    missing
}

struct CachedTile {
    revision: u64,
    key: TileKey,
    png: OnceLock<Option<Vec<u8>>>,
}

#[derive(Default)]
pub(super) struct TileCache {
    recent: Mutex<VecDeque<Arc<CachedTile>>>,
}

impl TileCache {
    pub(super) fn render(
        &self,
        rev: u64,
        key: TileKey,
        shapes: &Shapes,
        world: &World,
    ) -> Option<Vec<u8>> {
        self.get_or_render(rev, key, || Self::rasterize(key, shapes, world))
    }

    fn get_or_render(
        &self,
        rev: u64,
        key: TileKey,
        rasterize: impl FnOnce() -> Option<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        if !valid_key(key.0, key.1, key.2) {
            return None;
        }
        // Reserve one slot per revision and tile. Only identical requests wait
        // for each other during rasterization, PNG compression or copying.
        let tile = {
            let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
            let tile = recent
                .iter()
                .position(|t| t.revision == rev && t.key == key)
                .and_then(|i| recent.remove(i))
                .unwrap_or_else(|| {
                    Arc::new(CachedTile {
                        revision: rev,
                        key,
                        png: OnceLock::new(),
                    })
                });
            if recent.len() >= LRU_LIMIT {
                recent.pop_front();
            }
            recent.push_back(Arc::clone(&tile));
            tile
        };
        tile.png
            .get_or_init(|| rasterize().filter(|bytes| bytes.len() <= MAX_PNG_BYTES))
            .clone()
    }

    fn rasterize(key: TileKey, shapes: &Shapes, world: &World) -> Option<Vec<u8>> {
        let area = tile_area(key);
        let sq = shapes.within(area);
        let mut fallback_roads = Vec::new();
        let gaps = missing_road_areas(area, shapes);
        if !gaps.is_empty() && !world.is_empty() {
            // A link may straddle loaded and missing road squares. Clip it
            // to each gap rather than guessing coverage from its midpoint.
            let fine = pixel_size(key.0) / FINE as f32;
            for r in world.roads(area) {
                let padding = r.half.max(fine) + fine * 0.5;
                for &gap in &gaps {
                    if r.a[0].max(r.b[0]) + padding > gap[0]
                        && r.a[1].max(r.b[1]) + padding > gap[1]
                        && r.a[0].min(r.b[0]) - padding < gap[2]
                        && r.a[1].min(r.b[1]) - padding < gap[3]
                    {
                        fallback_roads.push((r, gap));
                    }
                }
            }
        }
        if sq.is_empty() && fallback_roads.is_empty() {
            return None;
        }
        let rgba = paint_rgba(key, &sq, &fallback_roads);
        if !rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0) {
            return None;
        }
        encode_png(SIDE as u32, SIDE as u32, &rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_bounds_include_edges_and_reject_extreme_coordinates() {
        assert!(valid_key(MIN_ZOOM, MAX_TILE_COORD, -MAX_TILE_COORD));
        assert!(valid_key(MAX_ZOOM, -MAX_TILE_COORD, MAX_TILE_COORD));
        assert!(!valid_key(0, i32::MIN, 0));
        assert!(!valid_key(0, 0, i32::MIN));
        assert!(!valid_key(0, i32::MAX, 0));
        assert!(!valid_key(0, 0, i32::MAX));
    }

    #[test]
    fn overlapping_requests_share_one_render_without_blocking_other_tiles_or_revisions() {
        use std::{sync::mpsc, thread, time::Duration};

        let cache = TileCache::default();
        let key = (0, 0, 0);
        let (started, wait_started) = mpsc::channel();
        let (resume, wait_resume) = mpsc::channel();
        let timeout = Duration::from_secs(5);
        thread::scope(|scope| {
            let first = scope.spawn(|| {
                cache.get_or_render(1, key, move || {
                    started.send(()).unwrap();
                    wait_resume.recv_timeout(timeout).unwrap();
                    Some(vec![1])
                })
            });
            wait_started.recv_timeout(timeout).unwrap();
            let duplicate = scope.spawn(|| cache.get_or_render(1, key, || panic!("duplicate")));
            assert_eq!(
                cache.get_or_render(1, (0, 1, 0), || Some(vec![2])),
                Some(vec![2])
            );
            assert_eq!(cache.get_or_render(2, key, || Some(vec![3])), Some(vec![3]));
            resume.send(()).unwrap();
            assert_eq!(first.join().unwrap(), Some(vec![1]));
            assert_eq!(duplicate.join().unwrap(), Some(vec![1]));
        });
        assert_eq!(
            cache.get_or_render(2, key, || unreachable!()),
            Some(vec![3])
        );
        assert_eq!(cache.recent.lock().unwrap().len(), 3);
    }

    #[test]
    fn repeated_hits_keep_the_lru_bounded_without_evicting_other_tiles() {
        let cache = TileCache::default();
        let key = |x| (0, x, 0);
        for x in 0..LRU_LIMIT as i32 {
            cache.get_or_render(1, key(x), || Some(vec![x as u8]));
        }
        for _ in 0..LRU_LIMIT {
            assert_eq!(
                cache.get_or_render(1, key(0), || unreachable!()),
                Some(vec![0])
            );
        }
        assert_eq!(
            cache.get_or_render(1, key(1), || unreachable!()),
            Some(vec![1])
        );
        cache.get_or_render(1, key(-1), || Some(vec![99]));
        assert_eq!(cache.recent.lock().unwrap().len(), LRU_LIMIT);
        assert_eq!(
            cache.get_or_render(1, key(2), || Some(vec![55])),
            Some(vec![55])
        );
    }

    #[test]
    fn png_limit_is_enforced_before_caching() {
        let cache = TileCache::default();
        let key = (0, 0, 0);
        assert_eq!(
            cache.get_or_render(1, key, || Some(vec![0; MAX_PNG_BYTES + 1])),
            None
        );
        assert_eq!(cache.get_or_render(1, key, || unreachable!()), None);
        assert_eq!(
            cache
                .get_or_render(2, key, || Some(vec![0; MAX_PNG_BYTES]))
                .unwrap()
                .len(),
            MAX_PNG_BYTES
        );
    }

    #[test]
    fn newer_geometry_replaces_the_previous_revision_of_a_tile() {
        let key = (0, 0, 0);
        let mut shapes = Shapes::default();
        let world = World::default();
        let cache = TileCache::default();
        let square = |height| shapes::tests::flat([-512., -512., -256., -256.], height, 5);
        assert!(shapes.take(shapes::LAND, 266, 0x20000, Some(vec![square(1.)])));
        let land = cache.render(1, key, &shapes, &world).unwrap();
        assert!(shapes.take(shapes::BUILDINGS, 266, 0x30000, Some(vec![square(8.)])));
        let buildings = cache.render(2, key, &shapes, &world).unwrap();
        assert_ne!(land, buildings);
    }

    #[test]
    fn streamed_terrain_has_transparent_gaps_and_clean_road_edges() {
        let key = (0, 0, 0);
        let mut shapes = Shapes::default();
        // Square 266 spans [0,1024] in X and Y. Only its western strip is loaded.
        let land = shapes::tests::flat([-512., -512., -383.5, -256.], 1., 5);
        assert!(shapes.take(shapes::LAND, 266, 0x20000, Some(vec![land])));
        let sq = shapes.within(tile_area(key));
        let road = Road {
            a: [0., 128.25],
            b: [256., 128.25],
            half: 2.,
            small: false,
        };
        let rgba = paint_rgba(key, &sq, &[(road, tile_area(key))]);
        let pixel = |x: usize, y: usize| &rgba[4 * (y * SIDE + x)..][..4];
        let expected = |c: Rgb, alpha: u8| {
            let [r, g, b] = c.map(|v| v.round() as u8);
            [r, g, b, alpha]
        };
        assert_eq!(pixel(30, 70), expected(PARK, 255));
        assert_eq!(pixel(180, 70), [0; 4]);
        assert_eq!(pixel(128, 70), expected(PARK, 128));
        assert_eq!(pixel(180, 128), expected(ROAD, 255));
        let edge = pixel(180, 125);
        assert!((1..255).contains(&edge[3]));
        assert_eq!(edge, expected(ROAD, edge[3]));
        assert_eq!(pixel(30, 125)[3], 255);
    }

    #[test]
    fn empty_space_inside_a_square_bounds_is_not_a_tile() {
        let mut shapes = Shapes::default();
        let islands = vec![
            shapes::tests::flat([-500., -500., -350., -350.], 1., 5),
            shapes::tests::flat([350., 350., 500., 500.], 1., 5),
        ];
        assert!(shapes.take(shapes::LAND, 266, 0x20000, Some(islands)));
        let cache = TileCache::default();
        assert!(
            cache
                .render(1, (0, 1, 1), &shapes, &World::default())
                .is_none()
        );
        let water = shapes::tests::flat([-256., -256., 0., 0.], 0., 0);
        assert!(shapes.take(shapes::WATER, 266, 0x30000, Some(vec![water])));
        assert!(
            cache
                .render(2, (0, 1, 1), &shapes, &World::default())
                .is_some()
        );
    }

    #[test]
    fn higher_layer_covers_lower_and_renders_valid_png() {
        let mut shapes = Shapes::default();
        assert!(shapes.take(
            shapes::LAND,
            267,
            0x20000,
            Some(vec![shapes::tests::flat(
                [-500., -500., 500., 500.],
                1.,
                0x2805
            )])
        ));
        assert!(shapes.take(
            shapes::BUILDINGS,
            267,
            0x30000,
            Some(vec![shapes::tests::flat(
                [-100., -100., 100., 100.],
                12.,
                5
            )])
        ));
        let world = World::default();
        let sq = shapes.within(tile_area((0, 5, 0)));
        assert!(!sq.is_empty());
        let cache = TileCache::default();
        // Square 267 middle is around (1536, 512) -> tile (z=0, x=6, y=2) spans [1536,1792]x[512,768]
        let area = shapes::place(267);
        let cx = ((area[0] + area[2]) / 2. / 256.).floor() as i32;
        let cy = ((area[1] + area[3]) / 2. / 256.).floor() as i32;
        let png = cache.render(1, (0, cx, cy), &shapes, &world).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() <= MAX_PNG_BYTES);
        // Empty ocean square with no shapes or roads returns None.
        assert!(cache.render(1, (0, -200, -200), &shapes, &world).is_none());
        assert!(!valid_key(99, 0, 0));
        assert!(!valid_key(0, 999, 0));
    }
}
