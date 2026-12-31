// SPDX-License-Identifier: GPL-3.0-or-later
//! Reads and caches real 64×64 BC7 blip icon sprites from the running title's
//! map icon texture pack, decoding blocks via `bcdec_rs::bc7`.
//!
//! Adapted from mavis140/phone-maps `src/icons.rs` (7a4327e, GPL-3.0-or-later).
//! Block order SW_4KB_S follows AMD addrlib (Copyright (C) 2007-2026 Advanced
//! Micro Devices, Inc., MIT). Zero copyrighted artwork is bundled in this repo.
use super::{shapes::Read, tiles::encode_png};
use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File, OpenOptions},
    io::{Read as _, Write},
    path::{Path, PathBuf},
};

/// Texture-pack store and map-icon pack hash (GTA VI 1.0.2.1).
const STORE: usize = 0xab42e88;
const PACK: u64 = 0x6d1cc0f2d54799bb;
const BC7: u8 = 98;
const TILE: usize = 4096;
const MAGIC: &[u8; 8] = b"ICONS001";
const LRU_LIMIT: usize = 128;
pub(super) const MAX_ICON_PNG_BYTES: usize = 32 * 1024;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn u64_at(b: &[u8], at: usize) -> usize {
    u32_at(b, at) as usize | (u32_at(b, at + 4) as usize) << 32
}
fn bytes<const N: usize>(read: Read<'_>, at: usize) -> Option<[u8; N]> {
    let mut b = [0; N];
    (at > 0xffff && at.checked_add(N)? < (1usize << 47) && read(at, &mut b)).then_some(b)
}
fn many(read: Read<'_>, at: usize, len: usize) -> Option<Vec<u8>> {
    if at <= 0xffff || len == 0 || at.checked_add(len)? >= (1usize << 47) {
        return None;
    }
    let mut b = vec![0; len];
    read(at, &mut b).then_some(b)
}

/// JOAAT32 hash used by the title for blip & sprite names.
pub(super) const fn name_hash(name: &str) -> u32 {
    let (name, mut h, mut i) = (name.as_bytes(), 0u32, 0);
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Parses an exact 8-character lowercase hex sprite hash.
pub(super) fn parse_sprite_hex(s: &str) -> Option<u32> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    u32::from_str_radix(s, 16).ok().filter(|&v| v != 0)
}

/// Decodes a 4 KB SW_4KB_S-swizzled 64×64 BC7 tile into RGBA pixels via `bcdec_rs`.
pub(super) fn decode_swizzled_bc7(tile: &[u8]) -> Option<Vec<u8>> {
    if tile.len() != TILE {
        return None;
    }
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let mut block_rgba = [0u8; 4 * 4 * 4];
    for by in 0..16 {
        for bx in 0..16 {
            let bit = |v: usize, from: usize, to: usize| ((v >> from) & 1) << to;
            // SW_4KB_S micro-tile order: y0 y1 x0 x1 y2 x2 y3 x3
            let idx = bit(by, 0, 0)
                | bit(by, 1, 1)
                | bit(bx, 0, 2)
                | bit(bx, 1, 3)
                | bit(by, 2, 4)
                | bit(bx, 2, 5)
                | bit(by, 3, 6)
                | bit(bx, 3, 7);
            let src = tile.get(idx * 16..idx * 16 + 16)?;
            bcdec_rs::bc7(src, &mut block_rgba, 4 * 4);
            for row in 0..4 {
                let dst = ((by * 4 + row) * 64 + bx * 4) * 4;
                let s = row * 16;
                rgba[dst..dst + 16].copy_from_slice(&block_rgba[s..s + 16]);
            }
        }
    }
    Some(rgba)
}

#[derive(Default)]
pub(super) struct Icons {
    /// Raw 4 KB BC7 tiles keyed by sprite hash (persisted locally to icons.bin).
    tiles: HashMap<u32, Vec<u8>>,
    pngs: HashMap<u32, Vec<u8>>,
    order: VecDeque<u32>,
    path: Option<PathBuf>,
    dirty: bool,
}

impl Icons {
    pub(super) fn open(path: &Path) -> Self {
        let mut icons = Self {
            path: Some(path.to_path_buf()),
            ..Self::default()
        };
        if let Ok(mut file) = File::open(path) {
            let mut saved = Vec::new();
            if file.read_to_end(&mut saved).is_ok()
                && let Some(rest) = saved.strip_prefix(MAGIC)
            {
                for chunk in rest.as_chunks::<{ 4 + TILE }>().0.iter().take(4096) {
                    let sprite = u32_at(chunk, 0);
                    if sprite != 0 {
                        icons.tiles.insert(sprite, chunk[4..].to_vec());
                    }
                }
            }
        }
        icons
    }

    /// Loads any missing sprite tiles from memory into the local cache.
    pub(super) fn load(
        &mut self,
        read: Read<'_>,
        base: usize,
        wanted: impl IntoIterator<Item = u32>,
    ) -> usize {
        let mut missing: Vec<u32> = wanted
            .into_iter()
            .filter(|&s| s != 0 && !self.tiles.contains_key(&s))
            .collect();
        if missing.is_empty() {
            return 0;
        }
        missing.sort_unstable();
        missing.dedup();
        let Some(locations) = pack_places(read, base) else {
            return 0;
        };
        let mut added = 0;
        for sprite in missing {
            if let Some(&at) = locations.get(&sprite)
                && let Some(tile) = many(read, at, TILE)
            {
                self.tiles.insert(sprite, tile);
                self.dirty = true;
                added += 1;
            }
        }
        added
    }

    pub(super) fn png(&mut self, sprite: u32) -> Option<Vec<u8>> {
        if let Some(cached) = self.pngs.get(&sprite) {
            return Some(cached.clone());
        }
        let tile = self.tiles.get(&sprite)?;
        let rgba = decode_swizzled_bc7(tile)?;
        let png = encode_png(64, 64, &rgba)?;
        if png.len() > MAX_ICON_PNG_BYTES {
            return None;
        }
        if self.order.len() >= LRU_LIMIT
            && let Some(old) = self.order.pop_front()
        {
            self.pngs.remove(&old);
        }
        self.order.push_back(sprite);
        self.pngs.insert(sprite, png.clone());
        Some(png)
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
            let mut keys: Vec<_> = self.tiles.keys().copied().collect();
            keys.sort_unstable();
            for sprite in keys {
                file.write_all(&sprite.to_le_bytes())?;
                file.write_all(&self.tiles[&sprite])?;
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
}

fn pack_places(read: Read<'_>, base: usize) -> Option<HashMap<u32, usize>> {
    let p = pack(read, base)?;
    let head = bytes::<0x40>(read, p)?;
    let count = u16_at(&head, 0x28) as usize;
    if count == 0 || count > 8192 || u16_at(&head, 0x38) as usize != count {
        return None;
    }
    let hashes = many(read, u64_at(&head, 0x20), count * 4)?;
    let textures = many(read, u64_at(&head, 0x30), count * 8)?;
    let mut all = Vec::with_capacity(count);
    for i in 0..count {
        let t = bytes::<0x40>(read, u64_at(&textures, i * 8))?;
        let size = (u16_at(&t, 0xc) & 0xfff) as usize * u32_at(&t, 8) as usize;
        if size == 0 || !size.is_multiple_of(TILE) || size > (1 << 24) || t[0x3f] != BC7 {
            return None;
        }
        let raw_name = bytes::<64>(read, u64_at(&t, 0x30))?;
        let name = raw_name[8..].split(|&c| c == 0).next()?.to_vec();
        let hash = u32_at(&hashes, i * 4);
        if name_hash(std::str::from_utf8(&name).ok()?) != hash {
            return None;
        }
        let icon = size == TILE && [u16_at(&t, 0x38), u16_at(&t, 0x3a)] == [64, 64];
        all.push((size, name, hash, icon));
    }
    all.sort_unstable_by(|a, b| (b.0, &b.1).cmp(&(a.0, &a.1)));
    let pages = pages(read, u64_at(&head, 8), all.iter().map(|t| t.0).sum())?;
    let mut out = HashMap::new();
    let mut from = 0;
    for (size, _, hash, icon) in all {
        if icon {
            let mut offset = from;
            for &(at, len) in &pages {
                if offset < len {
                    out.insert(hash, at + offset);
                    break;
                }
                offset -= len;
            }
        }
        from += size;
    }
    Some(out)
}

fn pack(read: Read<'_>, base: usize) -> Option<usize> {
    let store = bytes::<0xa0>(read, base.checked_add(STORE)?)?;
    let buckets = u32_at(&store, 0x98);
    if buckets == 0 || buckets > 65536 {
        return None;
    }
    let bucket = (PACK % u64::from(buckets)) as usize;
    let mut next = u32_at(&bytes::<4>(read, u64_at(&store, 0x90).checked_add(bucket * 4)?)?, 0);
    for _ in 0..64 {
        if next == u32::MAX {
            return None;
        }
        let entry = bytes::<16>(read, u64_at(&store, 0x80).checked_add(next as usize * 16)?)?;
        if (u64_at(&entry, 0) as u64) == PACK {
            let slot = (u32_at(&entry, 8) & 0x3f_ffff) as usize;
            let slot_addr = u64_at(&store, 0x38).checked_add(slot * u32_at(&store, 0x40) as usize)?;
            return Some(u64_at(&bytes::<8>(read, slot_addr)?, 0)).filter(|&p| p != 0);
        }
        next = u32_at(&entry, 12);
    }
    None
}

fn pages(read: Read<'_>, map_addr: usize, total: usize) -> Option<Vec<(usize, usize)>> {
    let map = bytes::<0x90>(read, map_addr)?;
    let entries: Vec<[(usize, usize); 2]> = (1..9)
        .map(|i| (u64_at(&map, i * 16), u64_at(&map, i * 16 + 8)))
        .map(|(large, small)| {
            let mask = 0xffff_ffff_f000;
            [
                (large & mask & !0xffff, (large & 0xffff) << 16),
                (small & mask, (small >> 56) << 12),
            ]
        })
        .collect();
    (1..entries.len()).find_map(|from| {
        let mut sum = 0;
        for (to, pair) in entries.iter().enumerate().skip(from) {
            sum += pair[0].1 + pair[1].1;
            if sum >= total {
                let run = entries[from..=to]
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|p| p.1 > 0);
                return (sum == total).then(|| run.collect());
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_hex_and_bc7_decoding_work() {
        assert_eq!(name_hash("blip_store_clothes"), 0x3b82b0c7);
        assert_eq!(name_hash("blip_store_food"), 0x881d1193);
        assert_eq!(parse_sprite_hex("3b82b0c7"), Some(0x3b82b0c7));
        assert_eq!(parse_sprite_hex("3B82B0C7"), None);
        assert_eq!(parse_sprite_hex("00000000"), None);
        assert_eq!(parse_sprite_hex("abc"), None);
        // Solid white mode-6 BC7 block (7-bit endpoints = 127, both p-bits = 1 at bits 63..=64).
        let mut block = 1u128 << 6;
        for ch in 0..4 {
            block |= 127 << (7 + ch * 14);
            block |= 127 << (7 + ch * 14 + 7);
        }
        block |= 0b11 << 63;
        let tile = block.to_le_bytes().repeat(256);
        let rgba = decode_swizzled_bc7(&tile).unwrap();
        assert_eq!(rgba.len(), 64 * 64 * 4);
        assert_eq!(&rgba[..4], &[255, 255, 255, 255]);
        assert_eq!(&rgba[rgba.len() - 4..], &[255, 255, 255, 255]);
        assert!(decode_swizzled_bc7(&[0; 128]).is_none());
    }

    #[test]
    fn icon_cache_persists_and_encodes_png() {
        let dir = std::env::temp_dir().join(format!("ifruit-icons-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("icons.bin");
        let mut block = 1u128 << 6;
        for ch in 0..4 {
            block |= 127 << (7 + ch * 14);
            block |= 127 << (7 + ch * 14 + 7);
        }
        block |= 0b11 << 63;
        let mut icons = Icons::open(&file);
        icons.tiles.insert(0x3b82b0c7, block.to_le_bytes().repeat(256));
        icons.dirty = true;
        icons.flush();
        let mut reopened = Icons::open(&file);
        let png = reopened.png(0x3b82b0c7).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() <= MAX_ICON_PNG_BYTES);
        assert!(reopened.png(0x12345678).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
