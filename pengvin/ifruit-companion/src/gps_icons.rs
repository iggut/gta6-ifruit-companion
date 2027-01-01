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
    if s.len() != 8
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    u32::from_str_radix(s, 16).ok().filter(|&v| v != 0)
}

/// Computes the SW_4KB_S micro-tile block index for a 4×4 block at `(bx, by)`.
fn sw4kb_block_index(bx: usize, by: usize) -> usize {
    let bit = |v: usize, from: usize, to: usize| ((v >> from) & 1) << to;
    // SW_4KB_S micro-tile order: y0 y1 x0 x1 y2 x2 y3 x3
    bit(by, 0, 0)
        | bit(by, 1, 1)
        | bit(bx, 0, 2)
        | bit(bx, 1, 3)
        | bit(by, 2, 4)
        | bit(bx, 2, 5)
        | bit(by, 3, 6)
        | bit(bx, 3, 7)
}

/// Returns true iff a 4 KB BC7 tile contains at least one non-zero mode byte.
pub(super) fn tile_has_visible_bc7(tile: &[u8]) -> bool {
    tile.len() == TILE && tile.as_chunks::<16>().0.iter().any(|b| b[0] != 0)
}

/// Packs linear 16×16 BC7 blocks into a 4 KB SW_4KB_S-swizzled cache tile.
#[cfg(any(windows, test))]
pub(super) fn swizzle_linear_bc7(linear: &[u8], row_pitch: usize) -> Option<Vec<u8>> {
    let need = 15usize.checked_mul(row_pitch)?.checked_add(256)?;
    if row_pitch < 256 || linear.len() < need {
        return None;
    }
    let mut tile = vec![0u8; TILE];
    for by in 0..16 {
        for bx in 0..16 {
            let src = by * row_pitch + bx * 16;
            let dst = sw4kb_block_index(bx, by) * 16;
            tile[dst..dst + 16].copy_from_slice(&linear[src..src + 16]);
        }
    }
    Some(tile)
}

/// Decodes a 4 KB SW_4KB_S-swizzled 64×64 BC7 tile into RGBA pixels via `bcdec_rs`.
/// Returns `None` for invalid/all-zero tiles or fully transparent results so
/// Android never replaces its fallback dot with a blank image.
pub(super) fn decode_swizzled_bc7(tile: &[u8]) -> Option<Vec<u8>> {
    if !tile_has_visible_bc7(tile) {
        return None;
    }
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let mut block_rgba = [0u8; 4 * 4 * 4];
    for by in 0..16 {
        for bx in 0..16 {
            let idx = sw4kb_block_index(bx, by);
            let src = tile.get(idx * 16..idx * 16 + 16)?;
            if src[0] == 0 {
                continue;
            }
            bcdec_rs::bc7(src, &mut block_rgba, 4 * 4);
            for row in 0..4 {
                let dst = ((by * 4 + row) * 64 + bx * 4) * 4;
                let s = row * 16;
                rgba[dst..dst + 16].copy_from_slice(&block_rgba[s..s + 16]);
            }
        }
    }
    rgba.as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[3] > 0)
        .then_some(rgba)
}

#[derive(Default)]
pub(super) struct Icons {
    /// Raw 4 KB BC7 tiles keyed by sprite hash (persisted locally to icons.bin).
    tiles: HashMap<u32, Vec<u8>>,
    pngs: HashMap<u32, Vec<u8>>,
    order: VecDeque<u32>,
    path: Option<PathBuf>,
    dirty: bool,
    pub revision: u64,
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
                    let tile = &chunk[4..];
                    if sprite != 0 {
                        if tile_has_visible_bc7(tile) {
                            icons.tiles.insert(sprite, tile.to_vec());
                        } else {
                            icons.dirty = true;
                        }
                    }
                }
            }
        }
        icons
    }

    /// Loads any missing sprite tiles from memory (or optional GPU readback
    /// fallback on Vodka) into the local cache.
    pub(super) fn load(
        &mut self,
        read: Read<'_>,
        base: usize,
        wanted: impl IntoIterator<Item = u32>,
        readback: Option<&dyn Fn(usize) -> Option<Vec<u8>>>,
    ) -> usize {
        const MAX_READBACKS_PER_STEP: usize = 6;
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
        let mut readbacks = 0usize;
        for sprite in missing {
            let Some(place) = locations.get(&sprite) else {
                continue;
            };
            if let Some(at) = place.page_addr
                && let Some(tile) = many(read, at, TILE)
                && tile_has_visible_bc7(&tile)
            {
                self.tiles.insert(sprite, tile);
                self.revision = self.revision.wrapping_add(1).max(1);
                self.dirty = true;
                added += 1;
                continue;
            }
            if let Some(rb) = readback
                && readbacks < MAX_READBACKS_PER_STEP
            {
                readbacks += 1;
                if let Some(tile) = rb(place.tex_ptr)
                    && tile_has_visible_bc7(&tile)
                {
                    self.tiles.insert(sprite, tile);
                    self.revision = self.revision.wrapping_add(1).max(1);
                    self.dirty = true;
                    added += 1;
                }
            }
        }
        added
    }

    pub(super) fn contains(&self, sprite: u32) -> bool {
        self.tiles.contains_key(&sprite)
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.dirty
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

struct IconPlace {
    page_addr: Option<usize>,
    tex_ptr: usize,
}

fn pack_places(read: Read<'_>, base: usize) -> Option<HashMap<u32, IconPlace>> {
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
        let tex_ptr = u64_at(&textures, i * 8);
        let t = bytes::<0x40>(read, tex_ptr)?;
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
        all.push((size, name, hash, icon, tex_ptr));
    }
    all.sort_unstable_by(|a, b| (b.0, &b.1).cmp(&(a.0, &a.1)));
    let page_list = pages(read, u64_at(&head, 8), all.iter().map(|t| t.0).sum());
    let mut out = HashMap::new();
    let mut from = 0;
    for (size, _, hash, icon, tex_ptr) in all {
        if icon {
            let mut page_addr = None;
            if let Some(ref list) = page_list {
                let mut offset = from;
                for &(at, len) in list {
                    if offset < len {
                        page_addr = Some(at + offset);
                        break;
                    }
                    offset -= len;
                }
            }
            out.insert(hash, IconPlace { page_addr, tex_ptr });
        }
        from += size;
    }
    Some(out)
}

/// Resolves the title's static TLS slot byte offset inside `gs:[0x58]` by
/// inspecting `readback_sync_inner`'s load at `base + 0x97_95e8`. Vodka zeroes
/// `_tls_index` and rewrites `mov rax, gs:[0x58]` to `call thunk; nop4`, where
/// the thunk computes `lea rax, [rax + index * 8]`.
#[cfg(windows)]
fn title_tls_byte_offset(read: Read<'_>, base: usize) -> Option<usize> {
    const RVA_TLS_SITE: usize = 0x97_95E8;
    const ORIG_LOAD: [u8; 9] = [0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00];
    const THUNK_PREFIX: [u8; 12] = [
        0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00, 0x48, 0x8D, 0x80,
    ];
    let site = base.checked_add(RVA_TLS_SITE)?;
    let code = bytes::<9>(read, site)?;
    if code == ORIG_LOAD {
        return Some(0);
    }
    if code[0] != 0xE8 {
        return None;
    }
    let rel = i32::from_le_bytes([code[1], code[2], code[3], code[4]]) as isize;
    let thunk_addr = site.checked_add(5)?.wrapping_add(rel as usize);
    let thunk = bytes::<17>(read, thunk_addr)?;
    if thunk[..12] != THUNK_PREFIX || thunk[16] != 0xC3 {
        return None;
    }
    let disp = u32_at(&thunk, 12) as usize;
    (disp.is_multiple_of(8) && disp < 8192).then_some(disp)
}

/// Reads a single 64×64 BC7 icon back from GPU memory through Vodka's replaced
/// `tex_bc_readback_sync_level0_q` when the title's CPU pages were discarded.
#[cfg(windows)]
pub(super) fn vodka_readback_bc7(
    read: Read<'_>,
    base: usize,
    tex_ptr: usize,
    call: &dyn Fn(usize, &[u64]) -> Option<u64>,
    log_once: &dyn Fn(&str),
) -> Option<Vec<u8>> {
    use std::sync::Once;
    const RVA_BC_LEVEL0: usize = 0x56E_1990;
    const RVA_ITEM_FREE_DEST: usize = 0x1F7_9130;
    const RVA_ITEM_FREE: usize = 0x18E_F680;
    const RVA_XMEM_FREE: usize = 0x4D9_C130;
    const ORIG_BC_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];
    const LOADED_HANDLE_BIT: usize = 1usize << 62;
    static LOG_FAIL: Once = Once::new();
    static LOG_OK: Once = Once::new();

    let fail = |msg: String| -> Option<Vec<u8>> {
        LOG_FAIL.call_once(|| log_once(&msg));
        None
    };

    let Some(entry_at) = base.checked_add(RVA_BC_LEVEL0) else {
        return fail("GPS icon readback skipped: bc_level0 address overflow".into());
    };
    let Some(entry) = bytes::<6>(read, entry_at) else {
        return fail("GPS icon readback skipped: bc_level0 unreadable".into());
    };
    if entry == ORIG_BC_PROLOGUE || !matches!(entry[0], 0xE9 | 0xFF | 0x48) {
        return fail("GPS icon readback skipped: bc_level0 not replaced by Vodka".into());
    }

    let Some(tls_off) = title_tls_byte_offset(read, base) else {
        return fail("GPS icon readback skipped: could not resolve TLS slot from 0x9795e8".into());
    };
    let tls_array: usize;
    // SAFETY: reads the TEB pointer to the calling thread's TLS slot array.
    unsafe {
        std::arch::asm!(
            "mov {}, gs:[0x58]",
            out(reg) tls_array,
            options(nostack, readonly, preserves_flags)
        );
    }
    let Some(tls_slot) = tls_array.checked_add(tls_off) else {
        return fail(format!(
            "GPS icon readback skipped: TLS slot overflow (tls_off=0x{tls_off:x})"
        ));
    };
    let Some(tls_block_b) = bytes::<8>(read, tls_slot) else {
        return fail(format!(
            "GPS icon readback skipped: TLS slot unreadable (tls_off=0x{tls_off:x})"
        ));
    };
    let tls_block = u64_at(&tls_block_b, 0);
    if tls_block <= 0xffff {
        return fail(format!(
            "GPS icon readback skipped: TLS block null (tls_off=0x{tls_off:x} tls_block=0x{tls_block:x})"
        ));
    }
    let Some(gctx_slot) = tls_block.checked_add(0x12A8) else {
        return fail(format!(
            "GPS icon readback skipped: gctx slot overflow (tls_off=0x{tls_off:x} tls_block=0x{tls_block:x})"
        ));
    };
    let Some(gctx_b) = bytes::<8>(read, gctx_slot) else {
        return fail(format!(
            "GPS icon readback skipped: gctx unreadable (tls_off=0x{tls_off:x} tls_block=0x{tls_block:x})"
        ));
    };
    let gctx = u64_at(&gctx_b, 0);
    struct RestoreGctx {
        slot: *mut usize,
        _buf: Vec<u8>,
    }
    impl Drop for RestoreGctx {
        fn drop(&mut self) {
            // SAFETY: slot is this thread's writable TLS +0x12A8 pointer, originally 0;
            // cleared before `_buf` is dropped.
            unsafe { self.slot.write(0) };
        }
    }
    let gctx_guard = if gctx == 0 {
        // Disassembly of 0x1409795d0 / 0x140979650 / 0x1409796d0 shows copy_out=false
        // only writes +0x121A4=1 and tests +0x0c==1 before waiting on the global fence.
        let mut buf = vec![0u8; 0x12200];
        // SAFETY: slot is this thread's writable TLS +0x12A8 pointer, currently null.
        unsafe { (gctx_slot as *mut usize).write(buf.as_mut_ptr() as usize) };
        Some(RestoreGctx {
            slot: gctx_slot as *mut usize,
            _buf: buf,
        })
    } else if gctx <= 0xffff
        || gctx
            .checked_add(0x121A4)
            .and_then(|a| bytes::<1>(read, a))
            .is_none()
    {
        return fail(format!(
            "GPS icon readback skipped: gctx null or unmapped (tls_off=0x{tls_off:x} tls_block=0x{tls_block:x} gctx=0x{gctx:x})"
        ));
    } else {
        None
    };

    let Some(t) = bytes::<0x50>(read, tex_ptr) else {
        return None;
    };
    if u64_at(&t, 0x20) != 0 {
        return fail(format!(
            "GPS icon readback skipped: texture has resource object (tls_off=0x{tls_off:x} gctx=0x{gctx:x})"
        ));
    }
    if (u64_at(&t, 0x18) & LOADED_HANDLE_BIT) == 0 {
        return fail(format!(
            "GPS icon readback skipped: texture is not a loaded handle (tls_off=0x{tls_off:x} gctx=0x{gctx:x})"
        ));
    }
    if u16_at(&t, 0x38) != 64 || u16_at(&t, 0x3a) != 64 || t[0x3f] != BC7 || t[0x42] < 1 {
        return None;
    }

    let cache_res = call(entry_at, &[tex_ptr as u64]);
    drop(gctx_guard);
    let cache = cache_res? as usize;
    if cache <= 0xffff {
        return fail("GPS icon readback: bc_level0 returned null cache".into());
    }
    let item = bytes::<8>(read, cache).map(|b| u64_at(&b, 0)).unwrap_or(0);
    let mut out = None;
    if item > 0xffff {
        if let Some(item_hdr) = bytes::<0x58>(read, item) {
            let src_ptr = u64_at(&item_hdr, 0x18);
            let src_size = u32_at(&item_hdr, 0x24) as usize;
            let layout_ptr = u64_at(&item_hdr, 0x38);
            let (row_pitch, rows) = bytes::<48>(read, layout_ptr)
                .map(|l| (u32_at(&l, 32) as usize, u32_at(&l, 40) as usize))
                .unwrap_or((256, 16));
            if rows >= 16
                && (256..=4096).contains(&row_pitch)
                && src_ptr > 0xffff
                && let Some(need) = 15usize
                    .checked_mul(row_pitch)
                    .and_then(|v| v.checked_add(256))
                && src_size >= need
                && let Some(linear) = many(read, src_ptr, need)
                && let Some(tile) = swizzle_linear_bc7(&linear, row_pitch)
                && tile_has_visible_bc7(&tile)
            {
                out = Some(tile);
            }
        }
        let _ = call(base + RVA_ITEM_FREE_DEST, &[item as u64]);
        let _ = call(base + RVA_ITEM_FREE, &[item as u64]);
    }
    let _ = call(base + RVA_XMEM_FREE, &[cache as u64]);
    if out.is_some() {
        LOG_OK.call_once(|| {
            log_once(&format!(
                "GPS icon readback active via Vodka bc_level0 (tls_off=0x{tls_off:x} tls_block=0x{tls_block:x} gctx=0x{gctx:x})"
            ))
        });
    } else {
        fail(format!(
            "GPS icon readback returned no visible BC7 blocks (tls_off=0x{tls_off:x} gctx=0x{gctx:x})"
        ));
    }
    out
}

fn pack(read: Read<'_>, base: usize) -> Option<usize> {
    let store = bytes::<0xa0>(read, base.checked_add(STORE)?)?;
    let buckets = u32_at(&store, 0x98);
    if buckets == 0 || buckets > 65536 {
        return None;
    }
    let bucket = (PACK % u64::from(buckets)) as usize;
    let mut next = u32_at(
        &bytes::<4>(read, u64_at(&store, 0x90).checked_add(bucket * 4)?)?,
        0,
    );
    for _ in 0..64 {
        if next == u32::MAX {
            return None;
        }
        let entry = bytes::<16>(read, u64_at(&store, 0x80).checked_add(next as usize * 16)?)?;
        if (u64_at(&entry, 0) as u64) == PACK {
            let slot = (u32_at(&entry, 8) & 0x3f_ffff) as usize;
            let slot_addr =
                u64_at(&store, 0x38).checked_add(slot * u32_at(&store, 0x40) as usize)?;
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
        icons
            .tiles
            .insert(0x3b82b0c7, block.to_le_bytes().repeat(256));
        icons.dirty = true;
        icons.flush();
        let mut reopened = Icons::open(&file);
        let png = reopened.png(0x3b82b0c7).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() <= MAX_ICON_PNG_BYTES);
        assert!(reopened.png(0x12345678).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    fn mode6_solid_block(r: u128, g: u128, b: u128, a: u128, pbits: u128) -> [u8; 16] {
        let mut block = 1u128 << 6;
        for (ch, v) in [r, g, b, a].into_iter().enumerate() {
            block |= v << (7 + ch * 14);
            block |= v << (7 + ch * 14 + 7);
        }
        block |= (pbits & 0b11) << 63;
        block.to_le_bytes()
    }

    #[test]
    fn zero_tile_is_rejected_and_stripped_on_open() {
        let zero = vec![0u8; TILE];
        assert!(!tile_has_visible_bc7(&zero));
        assert!(decode_swizzled_bc7(&zero).is_none());

        let transparent_block = mode6_solid_block(127, 127, 127, 0, 0);
        let mut transparent_tile = vec![0u8; TILE];
        transparent_tile[..16].copy_from_slice(&transparent_block);
        assert!(decode_swizzled_bc7(&transparent_tile).is_none());

        let dir = std::env::temp_dir().join(format!("ifruit-icons-zero-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("icons.bin");
        let valid = mode6_solid_block(127, 127, 127, 127, 0b11).repeat(256);
        let mut icons = Icons::open(&file);
        icons.tiles.insert(0x11111111, zero);
        icons.tiles.insert(0x22222222, valid);
        icons.dirty = true;
        icons.flush();

        let mut reopened = Icons::open(&file);
        assert!(reopened.is_dirty());
        assert!(!reopened.contains(0x11111111));
        assert!(reopened.contains(0x22222222));
        assert!(reopened.png(0x11111111).is_none());
        assert!(reopened.png(0x22222222).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn swizzle_linear_round_trips_corners_for_multiple_pitches() {
        let corners = [
            (
                0usize,
                0usize,
                mode6_solid_block(127, 0, 0, 127, 0),
                [254, 0, 0, 254],
            ),
            (
                15,
                0,
                mode6_solid_block(0, 127, 0, 127, 0),
                [0, 254, 0, 254],
            ),
            (
                0,
                15,
                mode6_solid_block(0, 0, 127, 127, 0),
                [0, 0, 254, 254],
            ),
            (
                15,
                15,
                mode6_solid_block(127, 127, 0, 127, 0),
                [254, 254, 0, 254],
            ),
        ];
        assert!(swizzle_linear_bc7(&[0u8; 256], 256).is_none());
        for pitch in [256usize, 512usize] {
            let mut linear = vec![0u8; 16 * pitch];
            for (bx, by, block, _) in corners {
                let off = by * pitch + bx * 16;
                linear[off..off + 16].copy_from_slice(&block);
            }
            let swizzled = swizzle_linear_bc7(&linear, pitch).unwrap();
            let rgba = decode_swizzled_bc7(&swizzled).unwrap();
            for (bx, by, _, expected) in corners {
                let px = ((by * 4) * 64 + bx * 4) * 4;
                assert_eq!(
                    &rgba[px..px + 4],
                    &expected,
                    "pitch={pitch} corner=({bx},{by})"
                );
            }
        }
    }
}
