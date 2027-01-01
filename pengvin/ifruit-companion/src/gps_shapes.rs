// SPDX-License-Identifier: GPL-3.0-or-later
//! 2D vector geometry of the title's own map: water, land, roads, buildings,
//! and places of note in 1024 m squares.
//!
//! Adapted from mavis140/phone-maps `src/shapes.rs` (7a4327e, GPL-3.0-or-later).
//! Layouts are for GTA VI 1.0.2.1; every memory read is guarded and validated.
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read as _, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) type Area = [f32; 4];
pub(super) type Read<'a> = &'a dyn Fn(usize, &mut [u8]) -> bool;

/// Where the map's own object is kept (1.0.2.1).
const MAP: usize = 0x7bc7e60;
/// Marker pointer at the start of a loaded square dictionary (1.0.2.1).
const READY: usize = 0x619bb68;
pub(super) const SQUARES: usize = 504;
pub(super) const SQUARE: f32 = 1024.;
const COLUMNS: usize = 21;
/// Map layers ordered lowest to highest (joaat hashes of 3d01_water_std, etc.).
pub(super) const LAYERS: [u32; 5] = [0x50a8f09d, 0x83e38b3e, 0x0111a2c7, 0xaecff463, 0xb8ba6c10];
pub(super) const WATER: u8 = 0;
pub(super) const LAND: u8 = 1;
pub(super) const ROADS: u8 = 2;
pub(super) const BUILDINGS: u8 = 3;

/// Vertex positions are stored in sixteenths of a metre from the square centre.
pub(super) const UNIT: f32 = 1. / 16.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shape {
    pub corners: Vec<Corner>,
    /// Triangle corner indices and the title's colour code.
    pub faces: Vec<([u16; 3], u16)>,
}

pub(super) struct Square {
    pub layer: u8,
    pub middle: [f32; 2],
    /// Left, bottom, right, top in world metres.
    pub area: Area,
    pub shapes: Vec<Shape>,
}

/// Left, bottom, right, top of a square: west to east, starting at north.
pub(super) fn place(square: usize) -> Area {
    let x = ((square % COLUMNS) as f32 - 14.) * SQUARE;
    let y = (13. - (square / COLUMNS) as f32) * SQUARE;
    [x, y - SQUARE, x + SQUARE, y]
}

// 1.0.2.1 streams a 21 × 24 ocean grid. Frame only the 13 × 18 cells
// enclosing the 156 land dictionaries, even before they finish loading.
pub(super) const OVERVIEW: [i32; 4] = [-10240, -8192, 3072, 10240];
const LAND_CELLS: usize = 156;
// A zoomed-out north/south sweep on 1.0.2.1 exposed 134 road dictionaries.
// Only used to retire the setup hint. The reader keeps accepting detail.
const ROAD_CELLS: usize = 134;

#[cfg(test)]
fn bounds() -> [i32; 4] {
    let nw = place(0);
    let se = place(SQUARES - 1);
    [nw[0], se[1], se[2], nw[3]].map(|x| x as i32)
}

fn middle(square: usize) -> [f32; 2] {
    let a = place(square);
    [a[0] + SQUARE / 2., a[1] + SQUARE / 2.]
}

/// Returns the square index containing world `(x, y)`, if inside the 21×24 grid.
#[cfg(test)]
pub(super) fn index_at(x: f32, y: f32) -> Option<usize> {
    let col = ((x / SQUARE) + 14.).floor() as i32;
    let row = (13. - (y / SQUARE)).floor() as i32;
    if (0..COLUMNS as i32).contains(&col) && (0..(SQUARES / COLUMNS) as i32).contains(&row) {
        Some(row as usize * COLUMNS + col as usize)
    } else {
        None
    }
}

fn make_square(layer: u8, index: usize, shapes: Vec<Shape>) -> Square {
    let m = middle(index);
    let mut b = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
    for c in shapes.iter().flat_map(|s| &s.corners) {
        b = [b[0].min(c.x), b[1].min(c.y), b[2].max(c.x), b[3].max(c.y)];
    }
    let b = b.map(|v| f32::from(v) * UNIT);
    Square {
        layer,
        middle: m,
        area: [m[0] + b[0], m[1] + b[1], m[0] + b[2], m[1] + b[3]],
        shapes,
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    u32_at(b, at).map(f32::from_bits).filter(|v| v.is_finite())
}
fn bytes(read: Read<'_>, at: usize, n: usize) -> Option<Vec<u8>> {
    if at <= 0xffff || n == 0 || at.checked_add(n)? >= (1usize << 47) {
        return None;
    }
    let mut b = vec![0; n];
    read(at, &mut b).then_some(b)
}
fn ptr(b: &[u8], at: usize) -> Option<usize> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?) as usize).filter(|p| *p != 0)
}
fn list(read: Read<'_>, at: usize, n: usize) -> Option<Vec<usize>> {
    let b = bytes(read, at, n.checked_mul(8)?)?;
    Some(
        b.as_chunks::<8>()
            .0
            .iter()
            .map(|p| u64::from_le_bytes(*p) as usize)
            .collect(),
    )
}

fn decode(points: &[u8], faces: &[u8], parts: &[u8], from: [f32; 2]) -> Option<Shape> {
    const HEAD: usize = 0x80;
    if u32_at(points, 0)? != 0x4042 {
        return None;
    }
    let first = u32_at(parts, 4 * 4)? as usize;
    let codes = u32_at(parts, 25 * 4)? as usize;
    let count = first.checked_sub(HEAD)? / 8;
    let axis = u32_at(points, 0x6c)? as usize;
    let origin = [
        f32_at(points, 0x60)?,
        f32_at(points, 0x64)?,
        f32_at(points, 0x68)?,
    ];
    let scale = [
        f32_at(points, 0x70)?,
        f32_at(points, 0x74)?,
        f32_at(points, 0x78)?,
    ];
    if count == 0 || count > 0x10000 || axis > 2 || codes < first {
        return None;
    }
    let packed = points.get(HEAD..HEAD + count * 8)?;
    let codes = points.get(codes..codes + count * 4)?;
    let fixed = |v: f32| (v / UNIT).round().clamp(-32768., 32767.) as i16;
    let corners: Vec<Corner> = packed
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            let a = u32::from(b[1]) | u32::from(b[2]) << 8 | u32::from(b[3]) << 16;
            let c = u32::from(b[0]) | u32::from(b[4]) << 8 | u32::from(b[5]) << 16;
            let d = u32::from(b[6]) | u32::from(b[7]) << 8;
            let v = [
                a as f32 * scale[0] + origin[0],
                c as f32 * scale[1] + origin[1],
                d as f32 * scale[2] + origin[2],
            ];
            let v = match axis {
                2 => v,
                1 => [v[1], v[2], v[0]],
                _ => [v[2], v[1], v[0]],
            };
            Corner {
                x: fixed(v[0] - from[0]),
                y: fixed(v[1] - from[1]),
                z: fixed(v[2]),
            }
        })
        .collect();
    let clusters = (u32_at(faces, 0)? & 0x7fff_ffff) as usize;
    let n = u32_at(faces, 4)? as usize;
    let indices = u32_at(faces, 8)? as usize;
    if clusters > 0x4000 || n > 0x40000 || indices > 0x40000 {
        return None;
    }
    let start = 12usize.checked_add(clusters.checked_mul(16)?)?;
    let faces_at = faces.get(start..start.checked_add(n.checked_mul(4)?)?)?;
    let idx_start = start.checked_add(n.checked_mul(4)?)?;
    let indices_at = faces.get(idx_start..idx_start.checked_add(indices.checked_mul(2)?)?)?;
    let begin = |i: usize| {
        if i < clusters {
            u32_at(faces, 12 + i * 16 + 4).map(|v| ((v & 0xffff) as usize, (v >> 16) as usize))
        } else {
            Some((indices, n))
        }
    };
    let mut out = Vec::new();
    for i in 0..clusters {
        let ((base, a), (_, b)) = (begin(i)?, begin(i + 1)?);
        if b < a {
            return None;
        }
        for f in faces_at.get(a * 4..b * 4)?.as_chunks::<4>().0 {
            let f = u32_at(f, 0)?;
            let mut c = [0u16; 3];
            for (k, slot) in c.iter_mut().enumerate() {
                *slot = u16_at(
                    indices_at,
                    base.checked_add((f >> (7 * k) & 127) as usize)? * 2,
                )?;
                corners.get(usize::from(*slot))?;
            }
            // Drop vertical wall faces that cannot be seen from above.
            let [p, q, r] = c.map(|idx| corners[usize::from(idx)]);
            let turn = (i64::from(q.x) - i64::from(p.x)) * (i64::from(r.y) - i64::from(p.y))
                - (i64::from(q.y) - i64::from(p.y)) * (i64::from(r.x) - i64::from(p.x));
            if turn.abs() > 12 {
                let code = usize::from(c[0]) * 4;
                out.push((c, u16::from(codes[code]) << 8 | u16::from(codes[code + 1])));
            }
        }
    }
    Some(compact(&corners, out))
}

fn compact(corners: &[Corner], mut faces: Vec<([u16; 3], u16)>) -> Shape {
    let mut to = vec![u16::MAX; corners.len()];
    let mut kept = Vec::new();
    for c in faces.iter_mut().flat_map(|f| &mut f.0) {
        let t = &mut to[usize::from(*c)];
        if *t == u16::MAX {
            *t = kept.len() as u16;
            kept.push(corners[usize::from(*c)]);
        }
        *c = *t;
    }
    Shape {
        corners: kept,
        faces,
    }
}

fn drawable(read: Read<'_>, at: usize, from: [f32; 2], out: &mut Vec<Shape>) -> Option<()> {
    let head = bytes(read, at, 0x58)?;
    let lod = bytes(read, ptr(&head, 0x50)?, 0x10)?;
    for model in list(read, ptr(&lod, 0)?, usize::from(u16_at(&lod, 8)?).min(64))? {
        let model = bytes(read, model, 0x18)?;
        for part in list(
            read,
            ptr(&model, 8)?,
            usize::from(u16_at(&model, 0x10)?).min(256),
        )? {
            let part = bytes(read, part, 0xa0)?;
            let dwords = |b: &[u8], off: usize| {
                Some(u32_at(b, off)? as usize)
                    .filter(|n| (1..0x100_0000).contains(n))
                    .map(|n| n * 4)
            };
            let points = bytes(read, ptr(&part, 0x68)?, dwords(&part, 0x58)?)?;
            let clusters = bytes(read, ptr(&part, 0x40)?, 8)?;
            let holder = bytes(read, ptr(&clusters, 0)?, 0x20)?;
            let faces = bytes(read, ptr(&holder, 0x18)?, dwords(&holder, 8)?)?;
            let parts = bytes(read, ptr(&part, 0x90)?, 0x80)?;
            out.push(decode(&points, &faces, &parts, from)?);
        }
    }
    Some(())
}

fn gather(read: Read<'_>, dictionary: usize, index: usize) -> Option<Vec<Shape>> {
    let head = bytes(read, dictionary, 0x40)?;
    let mut out = Vec::new();
    for item in list(
        read,
        ptr(&head, 0x30)?,
        usize::from(u16_at(&head, 0x28)?).min(4096),
    )? {
        drawable(read, item, middle(index), &mut out)?;
    }
    out.retain(|s| !s.faces.is_empty());
    Some(out)
}

type Key = (u8, u16);
const MAGIC: &[u8; 16] = b"shapes 1.0.2.1 1";
const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Shapes {
    squares: HashMap<Key, Arc<Square>>,
    coverage: [usize; LAYERS.len()],
    tables: [Vec<usize>; 5],
    refused: HashMap<Key, (usize, u8)>,
    path: Option<PathBuf>,
    dirty: bool,
    pub revision: u64,
}

impl Shapes {
    pub(super) fn open(path: &Path) -> Self {
        let mut s = Self {
            path: Some(path.to_path_buf()),
            ..Self::default()
        };
        if let Ok(file) = File::open(path) {
            let mut all = Vec::new();
            if file
                .take(MAX_CACHE_BYTES as u64 + 1)
                .read_to_end(&mut all)
                .is_ok()
                && all.len() <= MAX_CACHE_BYTES
                && let Some(rest) = all.strip_prefix(MAGIC)
            {
                let good = s.load(rest);
                if good < rest.len() {
                    s.dirty = true;
                }
            }
        }
        s
    }

    pub(super) fn snapshot(&self) -> Self {
        Self {
            squares: self.squares.clone(),
            coverage: self.coverage,
            revision: self.revision,
            ..Self::default()
        }
    }

    pub(super) fn counts(&self) -> [usize; LAYERS.len()] {
        self.coverage
    }

    pub(super) fn complete(&self) -> bool {
        let counts = self.counts();
        counts[WATER as usize] == SQUARES
            && counts[LAND as usize] >= LAND_CELLS
            && counts[ROADS as usize] >= ROAD_CELLS
    }

    pub(super) fn is_empty(&self) -> bool {
        self.squares.is_empty()
    }

    pub(super) fn has(&self, layer: u8, index: usize) -> bool {
        self.squares.contains_key(&(layer, index as u16))
    }

    pub(super) fn within(&self, area: Area) -> Vec<Arc<Square>> {
        let mut found: Vec<_> = self
            .squares
            .iter()
            .filter(|(_, s)| {
                s.area[0] < area[2]
                    && s.area[2] > area[0]
                    && s.area[1] < area[3]
                    && s.area[3] > area[1]
            })
            .collect();
        found.sort_by_key(|(k, _)| **k);
        found.into_iter().map(|(_, s)| s.clone()).collect()
    }

    pub(super) fn look(&mut self, read: Read<'_>, base: usize) -> Vec<(u8, usize, usize)> {
        // Only follow layer tables that are still present in this scan.
        self.tables = Default::default();
        self.find(read, base);
        let mut new = Vec::new();
        for (l, table) in self.tables.iter().enumerate() {
            for (i, at) in table.iter().enumerate() {
                let key = (l as u8, i as u16);
                if self.squares.contains_key(&key) {
                    continue;
                }
                let Some(there) = at
                    .checked_add(0x30)
                    .and_then(|a| bytes(read, a, 8))
                    .and_then(|b| ptr(&b, 0))
                else {
                    self.refused.remove(&key);
                    continue;
                };
                let tired = self
                    .refused
                    .get(&key)
                    .is_some_and(|(old, n)| *old == there && *n >= 5);
                if !tired
                    && bytes(read, there, 8).and_then(|b| ptr(&b, 0))
                        == Some(base.wrapping_add(READY))
                {
                    new.push((key.0, i, there));
                }
            }
        }
        new
    }

    fn find(&mut self, read: Read<'_>, base: usize) -> Option<()> {
        let map = bytes(
            read,
            ptr(&bytes(read, base.checked_add(MAP)?, 8)?, 0)?,
            0x140,
        )?;
        for bucket in 0..(u32_at(&map, 0x128)? as usize).min(64) {
            let group = bytes(read, ptr(&map, 0x130)?.checked_add(bucket * 0x310)?, 0x310)?;
            for e in (0..15).filter(|e| group[*e] < 0x80) {
                let at = 0x10 + e * 0x30;
                let Some(layer) = LAYERS.iter().position(|l| Some(*l) == u32_at(&group, at)) else {
                    continue;
                };
                if usize::from(u16_at(&group, at + 0x10)?) == SQUARES {
                    self.tables[layer] = list(read, ptr(&group, at + 8)?, SQUARES)?;
                }
            }
        }
        Some(())
    }

    pub(super) fn table(&self, layer: u8, index: usize) -> Option<usize> {
        self.tables[usize::from(layer)]
            .get(index)?
            .checked_add(0x30)
    }

    pub(super) fn take(
        &mut self,
        layer: u8,
        index: usize,
        there: usize,
        shapes: Option<Vec<Shape>>,
    ) -> bool {
        if shapes.is_some_and(|s| self.insert(layer, index, s)) {
            self.dirty = true;
            return true;
        }
        let r = self.refused.entry((layer, index as u16)).or_default();
        *r = (
            there,
            if r.0 == there {
                r.1.saturating_add(1)
            } else {
                1
            },
        );
        false
    }

    /// Reads at most `budget` newly available squares, prioritizing those nearest `center`.
    pub(super) fn scan(
        &mut self,
        read: Read<'_>,
        base: usize,
        budget: usize,
        center: Option<(f32, f32)>,
    ) -> usize {
        if budget == 0 {
            return 0;
        }
        let mut pending = self.look(read, base);
        if let Some((cx, cy)) = center {
            pending.sort_by(|a, b| {
                let da = {
                    let p = place(a.1);
                    ((p[0] + p[2]) * 0.5 - cx).hypot((p[1] + p[3]) * 0.5 - cy)
                };
                let db = {
                    let p = place(b.1);
                    ((p[0] + p[2]) * 0.5 - cx).hypot((p[1] + p[3]) * 0.5 - cy)
                };
                da.total_cmp(&db).then_with(|| a.0.cmp(&b.0))
            });
        }
        let mut added = 0;
        for (layer, index, there) in pending.into_iter().take(budget) {
            let Some(holder) = self.table(layer, index) else {
                continue;
            };
            let shapes = fetch(read, holder, there, index);
            if self.take(layer, index, there, shapes) {
                added += 1;
            }
        }
        added
    }

    /// Atomically persists the square cache if dirty (`shapes.bin.tmp` -> `shapes.bin`).
    pub(super) fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(path) = self.path.clone() else {
            self.dirty = false;
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("bin.tmp");
        let write_ok = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)?;
            file.write_all(MAGIC)?;
            let mut keys: Vec<_> = self.squares.keys().copied().collect();
            keys.sort_unstable();
            let mut remaining = MAX_CACHE_BYTES - MAGIC.len();
            for key in keys {
                let sq = &self.squares[&key];
                let packed = pack(&sq.shapes);
                // Keep the last readable file if a future layout exceeds the
                // same size limit enforced on reload.
                remaining = remaining
                    .checked_sub(8 + packed.len())
                    .ok_or_else(|| std::io::Error::other("map geometry exceeds cache limit"))?;
                file.write_all(&(u32::from(key.0) << 16 | u32::from(key.1)).to_le_bytes())?;
                file.write_all(&(packed.len() as u32).to_le_bytes())?;
                file.write_all(&packed)?;
            }
            file.sync_all()?;
            fs::rename(&tmp, &path)?;
            Ok(())
        })();
        if write_ok.is_ok() {
            self.dirty = false;
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }

    fn load(&mut self, all: &[u8]) -> usize {
        let mut at = 0;
        while let Some((key, n)) = u32_at(all, at).zip(u32_at(all, at + 4)) {
            let (layer, index) = ((key >> 16) as u8, (key & 0xffff) as usize);
            let Some(end) = at.checked_add(8).and_then(|s| s.checked_add(n as usize)) else {
                break;
            };
            let Some(shapes) = all.get(at + 8..end).and_then(unpack) else {
                break;
            };
            if usize::from(layer) >= LAYERS.len() || index >= SQUARES {
                break;
            }
            if !self.insert(layer, index, shapes) {
                // Skip only this record. Other squares remain usable and the
                // live reader can fetch this layer again when it streams in.
                self.dirty = true;
            }
            at = end;
        }
        at
    }

    fn insert(&mut self, layer: u8, index: usize, shapes: Vec<Shape>) -> bool {
        if shapes.is_empty() {
            return false;
        }
        // A recycled dictionary can contain the adjacent square. Boundary
        // contact alone must not permanently mark this layer as loaded.
        let square = make_square(layer, index, shapes);
        let [left, bottom, right, top] = place(index);
        let [x0, y0, x1, y1] = square.area;
        if x1 <= left || y1 <= bottom || x0 >= right || y0 >= top {
            return false;
        }
        if self
            .squares
            .insert((layer, index as u16), Arc::new(square))
            .is_none()
        {
            self.coverage[usize::from(layer)] += 1;
        }
        self.revision = self.revision.wrapping_add(1).max(1);
        true
    }
}

pub(super) fn fetch(
    read: Read<'_>,
    holder: usize,
    there: usize,
    index: usize,
) -> Option<Vec<Shape>> {
    let shapes = gather(read, there, index)?;
    (ptr(&bytes(read, holder, 8)?, 0) == Some(there)).then_some(shapes)
}

fn pack(shapes: &[Shape]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in shapes {
        out.extend((s.corners.len() as u32).to_le_bytes());
        out.extend((s.faces.len() as u32).to_le_bytes());
        for c in &s.corners {
            out.extend([c.x, c.y, c.z].iter().flat_map(|v| v.to_le_bytes()));
        }
        for (f, code) in &s.faces {
            out.extend(f.iter().chain([code]).flat_map(|v| v.to_le_bytes()));
        }
    }
    out
}

fn unpack(mut b: &[u8]) -> Option<Vec<Shape>> {
    let mut shapes = Vec::new();
    while !b.is_empty() {
        let n = u32_at(b, 0)? as usize;
        let m = u32_at(b, 4)? as usize;
        let c_end = 8usize.checked_add(n.checked_mul(6)?)?;
        let f_end = c_end.checked_add(m.checked_mul(8)?)?;
        let corners = b.get(8..c_end)?;
        let faces = b.get(c_end..f_end)?;
        let v = |s: &[u8], i: usize| u16::from_le_bytes([s[i * 2], s[i * 2 + 1]]);
        let corners: Vec<Corner> = corners
            .as_chunks::<6>()
            .0
            .iter()
            .map(|c| Corner {
                x: v(c, 0) as i16,
                y: v(c, 1) as i16,
                z: v(c, 2) as i16,
            })
            .collect();
        let faces: Vec<_> = faces
            .as_chunks::<8>()
            .0
            .iter()
            .map(|f| ([v(f, 0), v(f, 1), v(f, 2)], v(f, 3)))
            .collect();
        if faces
            .iter()
            .any(|(f, _)| f.iter().any(|i| usize::from(*i) >= n))
        {
            return None;
        }
        shapes.push(Shape { corners, faces });
        b = &b[f_end..];
    }
    Some(shapes)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn flat(a: [f32; 4], z: f32, code: u16) -> Shape {
        let c = |x: f32, y: f32| Corner {
            x: (x / UNIT) as i16,
            y: (y / UNIT) as i16,
            z: (z / UNIT) as i16,
        };
        Shape {
            corners: vec![c(a[0], a[1]), c(a[2], a[1]), c(a[2], a[3]), c(a[0], a[3])],
            faces: vec![([0, 1, 2], code), ([0, 2, 3], code)],
        }
    }

    fn packed(axis: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut points = vec![0u8; 0x80];
        points[..4].copy_from_slice(&0x4042u32.to_le_bytes());
        for (at, v) in [
            (0x60, 100f32),
            (0x64, 200.),
            (0x68, 5.),
            (0x70, 0.001),
            (0x74, 0.001),
            (0x78, 0.01),
        ] {
            points[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        points[0x6c] = axis as u8;
        for (a, c, d) in [
            (0u32, 0u32, 0u32),
            (70_000, 0, 0),
            (0, 80_000, 0),
            (0, 0, 900),
        ] {
            let (a, c, d) = (a.to_le_bytes(), c.to_le_bytes(), d.to_le_bytes());
            points.extend([c[0], a[0], a[1], a[2], c[1], c[2], d[0], d[1]]);
        }
        let first = points.len() as u32;
        points.extend([0; 32]);
        points.extend([0x28, 5, 0, 0x28].repeat(4));
        let mut parts = vec![0x80u8; 0x80];
        for (i, v) in [(4, first), (24, first + 16), (25, first + 32)] {
            parts[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut faces = Vec::new();
        for v in [
            0x8000_0002u32,
            2,
            6,
            0,
            0,
            0,
            0,
            0,
            3 | 1 << 16,
            0,
            0,
            1 << 7 | 2 << 14,
            1 << 7 | 2 << 14,
        ] {
            faces.extend(v.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0, 1, 3] {
            faces.extend(i.to_le_bytes());
        }
        (points, faces, parts)
    }

    #[test]
    fn packed_shape_decodes_and_drops_vertical_walls() {
        let (p, f, o) = packed(2);
        let s = decode(&p, &f, &o, [100., 200.]).unwrap();
        assert_eq!(s.faces, [([0, 1, 2], 0x2805)]);
        assert_eq!(
            s.corners[1],
            Corner {
                x: 70 * 16,
                y: 0,
                z: 80
            }
        );
        assert_eq!(
            s.corners[2],
            Corner {
                x: 0,
                y: 80 * 16,
                z: 80
            }
        );
        let (p, f, o) = packed(1);
        let s = decode(&p, &f, &o, [200., 5.]).unwrap();
        assert!(s.corners.is_empty());
        for cut in 0..p.len() {
            assert!(decode(&p[..cut], &f, &o, [0.; 2]).is_none());
        }
    }

    #[test]
    fn overview_uses_the_coastline_frame_and_waits_for_distant_roads() {
        let mut shapes = Shapes::default();
        assert_eq!(OVERVIEW, [-10240, -8192, 3072, 10240]);
        for (layer, n) in [(WATER, 504), (LAND, 156), (ROADS, 134)] {
            assert!(!shapes.complete());
            for i in 0..n {
                assert!(shapes.take(
                    layer,
                    i,
                    0x10000,
                    Some(vec![flat([-20., -20., 20., 20.], 1., 0)])
                ));
            }
        }
        assert!(shapes.snapshot().complete());
    }

    #[test]
    fn whole_map_snapshot_survives_a_change_of_view() {
        let mut shapes = Shapes::default();
        let patch = || Some(vec![flat([-20., -20., 20., 20.], 2., 0x2805)]);
        assert!(shapes.take(LAND, 0, 0x10000, patch()));
        let old = shapes.snapshot();
        assert!(shapes.take(LAND, SQUARES - 1, 0x20000, patch()));
        let current = shapes.snapshot();
        assert_eq!(bounds(), [-14336, -11264, 7168, 13312]);
        assert_eq!(old.counts()[LAND as usize], 1);
        assert_eq!(current.counts()[LAND as usize], 2);
        assert_eq!(current.within(bounds().map(|v| v as f32)).len(), 2);
        assert!(current.revision > old.revision);
        assert!(current.path.is_none() && !current.dirty);
    }

    #[test]
    fn square_cache_round_trips_atomically_and_tolerates_truncation() {
        let dir = std::env::temp_dir().join(format!("ifruit-shapes-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("shapes.bin");
        let mut shapes = Shapes::open(&file);
        assert!(shapes.take(
            LAND,
            267,
            0x10000,
            Some(vec![flat([-10., -10., 10., 10.], 2., 0x2805)])
        ));
        shapes.flush();
        let reopened = Shapes::open(&file);
        assert!(reopened.has(LAND, 267));
        assert_eq!(reopened.within(place(267)).len(), 1);
        let mut bytes = fs::read(&file).unwrap();
        bytes.truncate(bytes.len() - 5);
        fs::write(&file, bytes).unwrap();
        assert!(Shapes::open(&file).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disjoint_streamed_dictionary_never_claims_its_neighbours_square() {
        let mut shapes = Shapes::default();
        // A recycled dictionary can still point at the previous square's roads.
        let outside = flat([-1536., -512., -512., -156.], 10., 0);
        let shared = flat([-752., -500., 380., 100.], 10., 5);
        assert!(!shapes.take(WATER, 155, 0x10000, Some(vec![outside.clone()])));
        assert!(!shapes.has(WATER, 155));
        assert!(shapes.take(WATER, 155, 0x20000, Some(vec![shared.clone()])));
        let mut data = Vec::new();
        for (index, s) in [(155u32, outside), (156, shared)] {
            let blob = pack(&[s]);
            data.extend(index.to_le_bytes());
            data.extend((blob.len() as u32).to_le_bytes());
            data.extend(blob);
        }
        let mut loaded = Shapes::default();
        assert_eq!(loaded.load(&data), data.len());
        assert!(!loaded.has(WATER, 155));
        assert!(loaded.has(WATER, 156));
        assert!(loaded.take(
            WATER,
            155,
            0x30000,
            Some(vec![flat([-500., -500., 500., 500.], 0., 0)])
        ));
    }

    #[test]
    fn place_and_index_at_are_inverse() {
        assert_eq!(place(0), [-14336., 12288., -13312., 13312.]);
        for i in [0usize, 20, 267, 503] {
            let a = place(i);
            assert_eq!(index_at((a[0] + a[2]) / 2., (a[1] + a[3]) / 2.), Some(i));
        }
        assert_eq!(index_at(-20000., 0.), None);
    }
}
