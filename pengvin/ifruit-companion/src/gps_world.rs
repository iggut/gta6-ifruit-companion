// SPDX-License-Identifier: GPL-3.0-or-later
//! Road network reader for fallback vector roads wherever the map's own road
//! shape squares are not yet loaded.
//!
//! Adapted from mavis140/phone-maps `src/world.rs` (7a4327e, GPL-3.0-or-later).
//! Region layout documented by VISE for GTA VI 1.0.2.1 (MIT). Every memory read
//! is guarded and validated before use.
use super::shapes::{Area, Read};
use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File, OpenOptions},
    io::{Read as _, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Global path-network table address (1.0.2.1).
pub(super) const TABLE_ROOT: usize = 0xa9e88c0;
pub(super) const TABLE_OFFSET: usize = 0xc30;
pub(super) const REGIONS: usize = 4800;
const NODE: usize = 0x34;
const LINK: usize = 0x20;
const MAGIC: &[u8] = b"roads 1.0.2.1 1\n";
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_NODES: usize = 8192;
const MAX_LINKS: usize = 32768;
const HEADER_BYTES: usize = 0x18;

fn valid_range(at: usize, len: usize) -> bool {
    at > 0xffff && at.checked_add(len).is_some_and(|end| end < 1usize << 47)
}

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
    fn valid_sizes(index: usize, nodes: usize, links: usize) -> bool {
        index < REGIONS
            && (NODE..=MAX_NODES * NODE).contains(&nodes)
            && nodes.is_multiple_of(NODE)
            && links <= MAX_LINKS * LINK
            && links.is_multiple_of(LINK)
    }

    fn new(index: usize, nodes: Vec<u8>, links: Vec<u8>) -> Option<Self> {
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        if !Self::valid_sizes(index, nodes.len(), links.len()) {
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
    regions: HashMap<u16, Arc<Region>>,
    table: usize,
    at: HashMap<u16, usize>,
    queue: VecDeque<(u16, usize)>,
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
        if let Ok(file) = File::open(path)
            && file
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= MAX_CACHE_BYTES as u64)
        {
            // Limit the read itself in case the file grows after metadata().
            w.load(file.take(MAX_CACHE_BYTES as u64));
        }
        w
    }

    /// Readers share immutable region buffers. Only the worker retains live
    /// addresses, work in progress and the path to the persistent cache.
    pub(super) fn snapshot(&self) -> Self {
        Self {
            regions: self.regions.clone(),
            revision: self.revision,
            ..Self::default()
        }
    }

    pub(super) fn count(&self) -> usize {
        self.regions.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    pub(super) fn look(&mut self, read: Read<'_>, table: usize) -> usize {
        if table != self.table {
            self.table = table;
            self.at.clear();
            self.queue.clear();
        }
        let mut bytes = vec![0; REGIONS * 8];
        if !valid_range(table, bytes.len()) || !read(table, &mut bytes) {
            self.queue.clear();
            return 0;
        }
        // Preserve FIFO order across scans, even if a worker can only read a
        // single region per pass. Discard queued slots that have been replaced.
        let slots = bytes.as_chunks::<8>().0;
        let mut queued = [false; REGIONS];
        self.queue.retain(|&(i, at)| {
            let i = usize::from(i);
            queued[i] = u64::from_le_bytes(slots[i]) as usize == at;
            queued[i]
        });
        let mut there = 0;
        for (i, b) in slots.iter().enumerate() {
            let at = u64::from_le_bytes(*b) as usize;
            let i = i as u16;
            if !valid_range(at, HEADER_BYTES) {
                self.at.remove(&i);
                continue;
            }
            there += 1;
            if self.at.get(&i) != Some(&at) && !queued[usize::from(i)] {
                self.at.remove(&i);
                self.queue.push_back((i, at));
            }
        }
        there
    }

    pub(super) fn read(&mut self, read: Read<'_>, most: usize) -> usize {
        let mut added = 0;
        for _ in 0..most {
            let Some((i, at)) = self.queue.pop_front() else {
                break;
            };
            let Some(r) = region(read, self.table, usize::from(i), at) else {
                // No address recorded. A later scan can retry a region that
                // was still streaming, without waiting for a new pointer.
                continue;
            };
            self.at.insert(i, at);
            if self
                .regions
                .get(&i)
                .is_none_or(|o| o.nodes != r.nodes || o.links != r.links)
            {
                self.regions.insert(i, Arc::new(r));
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

    fn load(&mut self, mut file: impl std::io::Read) {
        let mut magic = [0; MAGIC.len()];
        if file.read_exact(&mut magic).is_err() || magic != MAGIC {
            return;
        }
        let mut b = [0; 12];
        while file.read_exact(&mut b).is_ok() {
            let i = u32_at(&b, 0) as usize;
            let n = u32_at(&b, 4) as usize;
            let l = u32_at(&b, 8) as usize;
            if !Region::valid_sizes(i, n, l) || self.regions.contains_key(&(i as u16)) {
                break;
            }
            let mut nodes = vec![0; n];
            let mut links = vec![0; l];
            if file.read_exact(&mut nodes).is_err() || file.read_exact(&mut links).is_err() {
                break;
            }
            if let Some(r) = Region::new(i, nodes, links) {
                self.regions.insert(i as u16, Arc::new(r));
            }
        }
        if !self.regions.is_empty() {
            self.revision = self.revision.wrapping_add(1).max(1);
        }
    }
}

fn region(read: Read<'_>, table: usize, index: usize, at: usize) -> Option<Region> {
    if index >= REGIONS || !valid_range(table, REGIONS * 8) || !valid_range(at, HEADER_BYTES) {
        return None;
    }
    let still_loaded = || {
        let mut slot = [0; 8];
        read(table + index * 8, &mut slot) && u64::from_le_bytes(slot) as usize == at
    };
    still_loaded().then_some(())?;
    let mut head = [0; HEADER_BYTES];
    read(at, &mut head).then_some(())?;
    let ptr = |o: usize| u64::from_le_bytes(head[o..o + 8].try_into().unwrap_or_default()) as usize;
    let node_count = u16_at(&head, 8) as usize;
    if node_count == 0 || node_count > MAX_NODES {
        return None;
    }
    let node_ptr = ptr(0);
    let node_len = node_count * NODE;
    if !valid_range(node_ptr, node_len) {
        return None;
    }
    let mut nodes = vec![0; node_len];
    read(node_ptr, &mut nodes).then_some(())?;
    let mut count = 0;
    for n in nodes.as_chunks::<NODE>().0 {
        count = count.max(links_of(n)?.end);
    }
    if count > MAX_LINKS {
        return None;
    }
    let mut links = vec![0; count * LINK];
    if count > 0 {
        let link_ptr = ptr(0x10);
        if !valid_range(link_ptr, links.len()) || !read(link_ptr, &mut links) {
            return None;
        }
    }
    // Reload only the identity fields. Other bookkeeping can change while
    // the immutable node/link arrays are being copied on a worker thread.
    let mut after = [0; HEADER_BYTES];
    if !read(at, &mut after)
        || after[..10] != head[..10]
        || after[16..] != head[16..]
        || !still_loaded()
    {
        return None;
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
    use std::cell::Cell;

    const TABLE: usize = 0x10000;
    const HEADER: usize = 0x20000;
    const NODES: usize = 0x30000;
    const LINKS: usize = 0x40000;

    // The table and each header are deliberately read separately from the
    // arrays: the game can unload a region between any two copies.
    fn memory(regions: usize) -> Vec<u8> {
        let mut data = vec![0; LINKS + regions * LINK];
        for i in 0..regions {
            let header = HEADER + i * 0x18;
            let node = NODES + i * NODE;
            let link = LINKS + i * LINK;
            for (slot, pointer) in [(TABLE + i * 8, header), (header, node), (header + 16, link)] {
                data[slot..slot + 8].copy_from_slice(&(pointer as u64).to_le_bytes());
            }
            data[header + 8] = 1;
            data[node + 0x14..node + 0x16].copy_from_slice(&(i as u16).to_le_bytes());
            data[node + 0x2c] = 1;
        }
        data
    }

    fn copy(data: &[u8], at: usize, out: &mut [u8]) -> bool {
        let Some(bytes) = data.get(at..at.saturating_add(out.len())) else {
            return false;
        };
        out.copy_from_slice(bytes);
        true
    }

    #[test]
    fn transient_regions_retry_without_starving_others_or_duplicating_work() {
        let mut w = World::default();
        let data = memory(4);
        let blocked = Cell::new(true);
        let read = |at, out: &mut [u8]| {
            if at >= NODES && (blocked.get() || at == NODES) {
                return false;
            }
            copy(&data, at, out)
        };
        assert_eq!(w.look(&read, TABLE), 4);
        assert_eq!(w.read(&read, 8), 0);
        blocked.set(false);
        for _ in 0..4 {
            assert_eq!(w.look(&read, TABLE), 4);
            assert!(w.queue.len() <= 4);
            w.read(&read, 1);
        }
        assert_eq!(w.regions.len(), 3);
        let all = |at, out: &mut [u8]| copy(&data, at, out);
        w.look(&all, TABLE);
        assert_eq!(w.read(&all, 1), 1);
        assert!(!w.waiting());
        assert_eq!(w.look(&all, TABLE), 4);
        assert!(!w.waiting());
    }

    #[test]
    fn a_replaced_table_slot_or_region_buffer_is_not_published() {
        let data = memory(1);
        for changed in [TABLE, HEADER, HEADER + 8, HEADER + 16] {
            let mut w = World::default();
            let finished = Cell::new(false);
            let read = |at, out: &mut [u8]| {
                if !copy(&data, at, out) {
                    return false;
                }
                if finished.get() && (at..at + out.len()).contains(&changed) {
                    out[changed - at] ^= 8;
                }
                if at == LINKS {
                    finished.set(true);
                }
                true
            };
            w.look(&read, TABLE);
            assert_eq!(w.read(&read, 1), 0, "changed at {changed:#x}");
            assert!(w.is_empty());
            let stable = |at, out: &mut [u8]| copy(&data, at, out);
            w.look(&stable, TABLE);
            assert_eq!(w.read(&stable, 1), 1);
        }
    }

    #[test]
    fn snapshots_share_complete_regions_without_tracking_future_updates() {
        let mut w = World::default();
        let mut data = memory(2);
        let read = |at, out: &mut [u8]| copy(&data, at, out);
        assert_eq!(w.look(&read, TABLE), 2);
        assert_eq!(w.read(&read, 1), 1);
        let published = w.snapshot();
        assert_eq!(published.count(), 1);
        assert_eq!(published.revision, w.revision);
        assert!(Arc::ptr_eq(&published.regions[&0], &w.regions[&0]));
        assert!(!published.waiting() && !published.dirty && published.path.is_none());
        assert!(published.at.is_empty() && published.table == 0);
        assert_eq!(w.read(&read, 1), 1);
        data[TABLE..TABLE + 8].fill(0);
        w.look(&|at, out| copy(&data, at, out), TABLE);
        data[TABLE..TABLE + 8].copy_from_slice(&(HEADER as u64).to_le_bytes());
        data[NODES..NODES + 4].copy_from_slice(&23f32.to_le_bytes());
        let reloaded = |at, out: &mut [u8]| copy(&data, at, out);
        w.look(&reloaded, TABLE);
        assert_eq!(w.read(&reloaded, 1), 1);
        assert_eq!(w.regions[&0].bounds[0], 23.);
        assert_eq!(published.regions[&0].bounds[0], 0.);
        assert_eq!(published.count(), 1);
        assert!(w.revision > published.revision);
    }

    #[test]
    fn unloaded_or_out_of_range_slots_are_not_followed() {
        let mut w = World::default();
        let mut data = memory(1);
        assert_eq!(w.look(&|at, out| copy(&data, at, out), TABLE), 1);
        data[TABLE..TABLE + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        let read = |at, out: &mut [u8]| {
            assert_eq!(at, TABLE);
            copy(&data, at, out)
        };
        assert_eq!(w.read(&read, 1), 0);
        assert_eq!(w.look(&read, TABLE), 0);
        assert_eq!(w.look(&read, usize::MAX), 0);
        assert!(!w.waiting());
    }

    #[test]
    fn disk_regions_obey_the_same_size_limits_as_live_regions() {
        assert!(Region::new(0, vec![0; 8193 * NODE], vec![]).is_none());
        assert!(Region::new(0, vec![0; NODE], vec![0; 32769 * LINK]).is_none());
        let mut data = vec![0; NODE];
        data[0x14..0x16].copy_from_slice(&(REGIONS as u16).to_le_bytes());
        assert!(Region::new(REGIONS, data, vec![]).is_none());
        let mut bytes = MAGIC.to_vec();
        for v in [0u32, NODE as u32, 0] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend([0; NODE]);
        for v in [1u32, u32::MAX, u32::MAX] {
            bytes.extend(v.to_le_bytes());
        }
        let mut w = World::default();
        w.load(bytes.as_slice());
        assert_eq!(w.count(), 1);
        assert_ne!(w.revision, 0);
    }

    type NodeSpec = ([f32; 3], Vec<(u32, u8)>);

    fn make(index: usize, list: &[NodeSpec]) -> Arc<Region> {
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
        Arc::new(Region::new(index, nodes, links).unwrap())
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
        let cache = TileCache::default();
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
