// SPDX-License-Identifier: GPL-3.0-or-later
//! Retail 1.0.2.1 read-only control and HUD layout. See the standalone
//! native_actions adapter and Vodka v0.9.0-rc.2 mouselook screen checks.
use crate::ifruit::wake::{DPAD_UP, UpBindings};
use std::sync::OnceLock;
static BASE: OnceLock<usize> = OnceLock::new();
pub fn init(base: usize) -> bool {
    let mut bytes = [0; 6];
    for (offset, expected) in [
        (0x4b40, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57]),
        (0x4d9dab0, [0x48, 0x8b, 1, 0xff, 0x49, 0x10]),
    ] {
        if !crate::ifruit_host::Memory.read(base + offset, &mut bytes) || bytes != expected {
            return false;
        }
    }
    BASE.set(base).is_ok()
}
fn read<T: Copy + Default>(p: usize) -> T {
    let mut value = T::default();
    if (0x10000..0x800000000000).contains(&p) {
        // Only integer fields are used. A transient invalid pointer reads as zero.
        let b = unsafe {
            std::slice::from_raw_parts_mut((&mut value as *mut T).cast(), std::mem::size_of::<T>())
        };
        if !crate::ifruit_host::Memory.read(p, b) {
            return T::default();
        }
    }
    value
}
fn ptr(p: usize) -> usize {
    read(p)
}
fn hud(hash: u32) -> Option<bool> {
    let base = *BASE.get()?;
    let mgr = ptr(base + 0x999abd8);
    let entries = ptr(mgr + 32);
    let mut end = read::<u16>(mgr + 40) as usize;
    if end > 4096 || entries == 0 {
        return None;
    }
    let mut lo = 0;
    while lo < end {
        let mid = (lo + end) / 2;
        let item = entries + mid * 16;
        let key = read::<u32>(item);
        if key < hash {
            lo = mid + 1
        } else if key > hash {
            end = mid
        } else {
            let c = ptr(item + 8);
            if c == 0 || ptr(ptr(c) + 40) != base + 0x4df8430 {
                return None;
            }
            let vis = read::<u32>(c + 52);
            return Some(
                read::<u8>(c + 58) == 2
                    && read::<u16>(c + 56) == 0
                    && (vis & 2 != 0 || vis & 1 == 0),
            );
        }
    }
    None
}
pub fn camera() -> bool {
    hud(0x85f484de) == Some(true)
}
pub fn sample(menu: bool) -> (bool, UpBindings) {
    let b = *BASE.get().unwrap();
    if menu
        || ptr(b + 0xab56e38) == 0
        || [0x9848c01, 0xabbe2e0, 0xabbe2e1, 0x7446278]
            .iter()
            .any(|o| read::<u8>(b + o) != 0)
        || [0x01c46ad2, 0x4ce02008, 0x2c790e9c]
            .iter()
            .any(|k| hud(*k) != Some(false))
    {
        return (false, UpBindings::EMPTY);
    }
    // Same verified control table lock used by the title, on VISE's game tick.
    let up = unsafe {
        type Lock = unsafe extern "system" fn(usize);
        let lock: Lock = std::mem::transmute(b + 0x4b40);
        let unlock: Lock = std::mem::transmute(b + 0x4d9dab0);
        lock(b + 0xab77b98);
        let result = bindings(b);
        unlock(b + 0xab77b98);
        result
    };
    (true, up.unwrap_or(UpBindings::EMPTY))
}
fn bindings(b: usize) -> Option<UpBindings> {
    let count = read::<u32>(b + 0xab77bd4) as usize;
    let controls = ptr(b + 0xab77bd8);
    let groups = read::<u32>(b + 0xab77e80) & 0x0fffffff;
    let table = ptr(b + 0xab77e88);
    if !(1..100000).contains(&count) || !(1..=4096).contains(&groups) || controls == 0 || table == 0
    {
        return None;
    }
    let mut up = UpBindings::EMPTY;
    for i in 0..groups as usize {
        let group = table + i * 0x790;
        let mut data = [0u8; 0x790];
        if !crate::ifruit_host::Memory.read(group, &mut data) {
            return None;
        }
        for j in 0..16 {
            let r = 16 + j * 0x78;
            if data[j] >= 128 || data[r..r + 4] != DPAD_UP.to_le_bytes() {
                continue;
            }
            for offset in [12, 28] {
                let n = read::<u32>(group + r + offset) as usize;
                let list = ptr(group + r + offset + 4);
                if n > 256 || n > 0 && list == 0 {
                    return None;
                }
                for l in 0..n {
                    let m = ptr(list + l * 8);
                    if m == 0 || read::<u8>(m + 65) != 1 {
                        continue;
                    }
                    let index = read::<u16>(m + 24) as usize;
                    if index >= count {
                        return None;
                    }
                    let ctl = controls + index * 0x160;
                    if read::<u8>(ctl + 0x158) & 2 == 0
                        || !matches!(ptr(m).wrapping_sub(b), 0x65b4c80 | 0x65b4e00 | 0x65b4f20)
                    {
                        continue;
                    }
                    let set = ptr(m + 16);
                    let len = read::<u32>(set + 4);
                    let entries = ptr(set + 8);
                    if len > 32 || len > read::<u32>(set) || entries == 0 {
                        return None;
                    }
                    for a in 0..len as usize {
                        if read::<u64>(entries + 12 * a) == 0xf000_00003000 {
                            up.observe(read(ctl + 0x128), 1);
                        }
                    }
                }
            }
        }
    }
    Some(up)
}
