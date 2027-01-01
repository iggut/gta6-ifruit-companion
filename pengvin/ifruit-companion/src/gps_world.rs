// SPDX-License-Identifier: GPL-3.0-or-later
//! Road network reader for fallback vector roads wherever the map's own road
//! shape squares are not yet loaded.
//!
//! Adapted from mavis140/phone-maps `src/world.rs` (7a4327e, GPL-3.0-or-later).
//! Region layout documented by VISE for GTA VI 1.0.2.1 (MIT). Every memory read
//! is guarded and validated before use.
use super::shapes::{Area, Read};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read as _, Write},
    path::{Path, PathBuf},
};

/// Global path-network table address (1.0.2.1).
pub(super) const TABLE_ROOT: usize = 0xa9e88c0;
pub(super) const TABLE_OFFSET: usize = 0xc30;
pub(super) const REGIONS: usize = 4800;
const NODE: usize = 0x34;
const LINK: usize = 0x20;
const MAGIC: &[u8] = b"roads 1.0.2.1 1\n";
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

pub(super) struct Region {
    nodes: Vec<u8>,
    links: Vec<u8>,
    bounds: Area,
}

impl Region {
    fn new(index: usize, nodes: Vec<u8>, links: Vec<u8>) -> Option<Self> {
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        if nodes.is_empty()
            || !nodes.len().is_multiple_of(NODE)
            || !links.len().is_multiple_of(LINK)
        {
            return None;
        }
        for n in nodes.as_chunks::<NODE>().0 {
            let (x, y) = (f32_at(n, 0), f32_at(n, 4));
            let near = x.abs() < 50_000. && y.abs() < 50_000.;
            if !near || u16_at(n, 0x14) as usize != index || links_of(n)?.end * LINK > links.len() {
                return None;
            }
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        Some(Self {
            nodes,
            links,
            bounds,
        })
    }

    fn node(&self, i: usize) -> Option<&[u8]> {
        self.nodes.get(i * NODE..(i + 1) * NODE)
    }
}

fn links_of(node: &[u8]) -> Option<std::ops::Range<usize>> {
    let first = u16_at(node, 0x26) as i16;
    let count = node[0x2c] as usize;
    if count == 0 {
        return Some(0..0);
    }
    let first = usize::try_from(first).ok()?;
    Some(first..first.checked_add(count)?)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Road {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub half: f32,
    pub small: bool,
}

#[derive(Default)]
pub(super) struct World {
    regions: HashMap<u16, Region>,
    at: HashMap<u16, usize>,
    queue: Vec<(u16, usize)>,
    path: Option<PathBuf>,
    dirty: bool,
    pub revision: u64,
}

impl World {
    pub(super) fn open(path: &Path) -> Self {
        let mut w = Self {
            path: Some(path.to_path_buf()),
            ..Self::default()
        };
        if let Ok(mut file) = File::open(path) {
            let mut all = Vec::new();
            if file.read_to_end(&mut all).is_ok() && all.len() <= MAX_CACHE_BYTES {
                w.load(&all);
            }
        }
        w
    }

    pub(super) fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    pub(super) fn look(&mut self, read: Read<'_>, table: usize) -> usize {
        if table <= 0xffff
            || table
                .checked_add(REGIONS * 8)
                .is_none_or(|e| e >= (1usize << 47))
        {
            return 0;
        }
        let mut bytes = vec![0; REGIONS * 8];
        if !read(table, &mut bytes) {
            return 0;
        }
        let mut there = 0;
        for (i, b) in bytes.as_chunks::<8>().0.iter().enumerate() {
            let at = u64::from_le_bytes(*b) as usize;
            let i = i as u16;
            if at <= 0xffff {
                self.at.remove(&i);
                continue;
            }
            there += 1;
            if self.at.insert(i, at) != Some(at) {
                self.queue.push((i, at));
            }
        }
        there
    }

    pub(super) fn read(&mut self, read: Read<'_>, most: usize) -> usize {
        let mut added = 0;
        for _ in 0..most {
            let Some((i, at)) = self.queue.pop() else {
                break;
            };
            if let Some(r) = region(read, i as usize, at)
                && self
                    .regions
                    .get(&i)
                    .is_none_or(|o| o.nodes != r.nodes || o.links != r.links)
            {
                self.regions.insert(i, r);
                self.revision = self.revision.wrapping_add(1).max(1);
                self.dirty = true;
                added += 1;
            }
        }
        added
    }

    pub(super) fn waiting(&self) -> bool {
        !self.queue.is_empty()
    }

    pub(super) fn roads(&self, area: Area) -> Vec<Road> {
        const REACH: f32 = 300.;
        let mut out = Vec::new();
        for r in self.regions.values() {
            let b = r.bounds;
            if b[2] < area[0] - REACH
                || b[0] > area[2] + REACH
                || b[3] < area[1] - REACH
                || b[1] > area[3] + REACH
            {
                continue;
            }
            for (i, n) in r.nodes.as_chunks::<NODE>().0.iter().enumerate() {
                let Some(links) = links_of(n) else { continue };
                for l in links.filter_map(|l| r.links.get(l * LINK..(l + 1) * LINK)) {
                    let target = u32_at(l, 4);
                    let own = u32::from(u16_at(n, 0x14)) | (i as u32) << 16;
                    let Some(to_region) = self.regions.get(&(target as u16)) else {
                        continue;
                    };
                    let Some(to) = to_region.node((target >> 16) as usize) else {
                        continue;
                    };
                    let back = links_of(to).is_some_and(|mut ls| {
                        ls.any(|k| {
                            to_region
                                .links
                                .get(k * LINK..(k + 1) * LINK)
                                .is_some_and(|l2| u32_at(l2, 4) == own)
                        })
                    });
                    if back && target < own {
                        continue;
                    }
                    let (a, b) = ([f32_at(n, 0), f32_at(n, 4)], [f32_at(to, 0), f32_at(to, 4)]);
                    let long = (a[0] - b[0]).hypot(a[1] - b[1]);
                    let afloat = |node: &[u8]| u32_at(node, 0xc) & 8 != 0;
                    if !(0.1..=REACH).contains(&long) || afloat(n) || afloat(to) {
                        continue;
                    }
                    let lanes = f32::from(l[0x1a].min(8)) + f32::from(l[0x1b].min(8));
                    let lane = f32_at(l, 8);
                    let lane = if (1.0..=8.).contains(&lane) { lane } else { 4. };
                    let speed = half_float(u16_at(n, 0x24)).min(half_float(u16_at(to, 0x24)));
                    out.push(Road {
                        a,
                        b,
                        half: (lanes.max(1.) * lane * 0.5).clamp(2.5, 16.),
                        small: speed < 8.,
                    });
                }
            }
        }
        out
    }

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
            let mut keys: Vec<_> = self.regions.keys().copied().collect();
            keys.sort_unstable();
            for i in keys {
                let r = &self.regions[&i];
                for v in [u32::from(i), r.nodes.len() as u32, r.links.len() as u32] {
                    file.write_all(&v.to_le_bytes())?;
                }
                file.write_all(&r.nodes)?;
                file.write_all(&r.links)?;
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

    fn load(&mut self, file: &[u8]) {
        let Some(mut b) = file.strip_prefix(MAGIC) else {
            return;
        };
        while b.len() >= 12 {
            let i = u32_at(b, 0) as usize;
            let n = u32_at(b, 4) as usize;
            let l = u32_at(b, 8) as usize;
            let Some(n_end) = 12usize.checked_add(n) else {
                return;
            };
            let Some(l_end) = n_end.checked_add(l) else {
                return;
            };
            let (Some(nodes), Some(links)) = (b.get(12..n_end), b.get(n_end..l_end)) else {
                return;
            };
            let Some(r) = Region::new(i, nodes.to_vec(), links.to_vec()).filter(|_| i < REGIONS)
            else {
                return;
            };
            self.regions.insert(i as u16, r);
            b = &b[l_end..];
        }
        if !self.regions.is_empty() {
            self.revision = self.revision.wrapping_add(1).max(1);
        }
    }
}

fn region(read: Read<'_>, index: usize, at: usize) -> Option<Region> {
    if at <= 0xffff || at.checked_add(0x18).is_none_or(|e| e >= (1usize << 47)) {
        return None;
    }
    let mut head = [0; 0x18];
    read(at, &mut head).then_some(())?;
    let ptr = |o: usize| u64::from_le_bytes(head[o..o + 8].try_into().unwrap_or_default()) as usize;
    let node_count = u16_at(&head, 8) as usize;
    if node_count == 0 || node_count > 8192 {
        return None;
    }
    let node_ptr = ptr(0);
    let node_len = node_count * NODE;
    if node_ptr <= 0xffff
        || node_ptr
            .checked_add(node_len)
            .is_none_or(|e| e >= (1usize << 47))
    {
        return None;
    }
    let mut nodes = vec![0; node_len];
    read(node_ptr, &mut nodes).then_some(())?;
    let mut count = 0;
    for n in nodes.as_chunks::<NODE>().0 {
        count = count.max(links_of(n)?.end);
    }
    if count > 32768 {
        return None;
    }
    let mut links = vec![0; count * LINK];
    if count > 0 {
        let link_ptr = ptr(0x10);
        if link_ptr <= 0xffff
            || link_ptr
                .checked_add(links.len())
                .is_none_or(|e| e >= (1usize << 47))
            || !read(link_ptr, &mut links)
        {
            return None;
        }
    }
    Region::new(index, nodes, links)
}

fn half_float(v: u16) -> f32 {
    let e = i32::from(v >> 10 & 31);
    let m = f32::from(v & 1023);
    let value = if e == 0 {
        m / 1024. * 2f32.powi(-14)
    } else {
        (1. + m / 1024.) * 2f32.powi(e - 15)
    };
    if v >> 15 == 1 { -value } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    type NodeSpec = ([f32; 3], Vec<(u32, u8)>);

    fn make(index: usize, list: &[NodeSpec]) -> Region {
        let (mut nodes, mut links) = (Vec::new(), Vec::new());
        for (at, to) in list {
            let mut n = [0; NODE];
            for (i, v) in at.iter().enumerate() {
                n[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            n[0x14..0x16].copy_from_slice(&(index as u16).to_le_bytes());
            n[0x26..0x28].copy_from_slice(&((links.len() / LINK) as u16).to_le_bytes());
            n[0x2c] = to.len() as u8;
            nodes.extend(n);
            for (target, lanes) in to {
                let mut l = [0; LINK];
                l[4..8].copy_from_slice(&target.to_le_bytes());
                l[8..12].copy_from_slice(&4f32.to_le_bytes());
                (l[0x1a], l[0x1b]) = (*lanes, *lanes);
                links.extend(l);
            }
        }
        Region::new(index, nodes, links).unwrap()
    }

    #[test]
    fn a_road_crossing_into_an_unloaded_square_keeps_its_visible_end() {
        use super::super::{shapes, tiles::TileCache};
        let mut world = World::default();
        // The segment midpoint lies in the west square, but the last 32 m are
        // in the east square, where only the road graph has streamed in.
        world.regions.insert(
            3,
            make(
                3,
                &[
                    ([968., 448., 5.], vec![(3 | 1 << 16, 1)]),
                    ([1056., 448., 5.], vec![]),
                ],
            ),
        );
        let mut shapes = shapes::Shapes::default();
        let west = shapes::tests::flat([-512., -512., 512., 512.], 0., 0x2800);
        assert!(shapes.take(shapes::ROADS, 266, 0x10000, Some(vec![west])));
        let mut cache = TileCache::default();
        assert!(cache.render(1, (2, 1, 0), &shapes, &world).is_some());
    }

    #[test]
    fn roads_round_trip_and_deduplicate_across_regions() {
        let dir = std::env::temp_dir().join(format!("ifruit-roads-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("roads.bin");
        let mut w = World::open(&file);
        w.regions.insert(
            3,
            make(
                3,
                &[
                    ([0., 0., 5.], vec![(3 | 1 << 16, 1)]),
                    ([50., 0., 5.], vec![(3, 1), (4, 2)]),
                ],
            ),
        );
        w.regions.insert(4, make(4, &[([50., 80., 5.], vec![])]));
        w.dirty = true;
        w.flush();
        let reopened = World::open(&file);
        assert_eq!(reopened.roads([-100., -100., 100., 100.]).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
