//! In the driver's seat the title denies the ordinary phone permission even
//! when the player can open the grid. Only accept the alternate permission
//! if the live 1.0.2.1 controls also allow an ordinary D-pad Up press.
use pengvin_mod::{Host, hooks::Natives};
use std::sync::Mutex;

const TABLE: usize = 0x0ab7_7bd4;
const STRIDE: usize = 0x160;
const PHONE: u32 = 0x4cf8_71d0;
const SCRIPT_UP: u32 = 0x0dc1_5add;
const ACCELERATE: u32 = 0x5b9f_d4e2;
const HOTWIRE: u32 = 0xf742_c141;
const IDS: [u32; 4] = [PHONE, SCRIPT_UP, ACCELERATE, HOTWIRE];

pub(super) struct Wake {
    can_use: u64,
    seated: u64,
    vehicle: u64,
    occupant: u64,
    enter: u64,
    index: Mutex<Index>,
}

impl Wake {
    pub fn resolve(host: Host, n: &Natives) -> Option<Self> {
        if host.title_timestamp() != 0x6af7_83d4
            || host.title_base() == 0
            || (host.title_image_size() as usize) < TABLE + 12
        {
            return None;
        }
        Some(Self {
            can_use: n.resolve("MOBILE::_CAN_PED_USE_MOBILE_PHONE")?,
            seated: n.resolve("PED::IS_PED_SITTING_IN_ANY_VEHICLE")?,
            vehicle: n.resolve("PED::GET_VEHICLE_PED_IS_USING")?,
            occupant: n.resolve("VEHICLE::GET_PED_IN_VEHICLE_SEAT")?,
            enter: n.resolve("MOBILE::_CAN_PED_ENTER_MOBILE_PHONE_STATE")?,
            index: Mutex::new(Index::default()),
        })
    }

    pub fn allowed(&self, host: Host, ped: &[u64; 2]) -> bool {
        self.check(host, ped) == Some(true)
    }

    fn check(&self, host: Host, ped: &[u64; 2]) -> Option<bool> {
        let n = host.natives();
        // SAFETY: script-thread samples, two cells per handle, no out pointers.
        let driving = unsafe {
            // Grid state 9 stays available while paused. Conversely the usual
            // permission alone can be true in scripted control and seat transitions.
            if ped[0] == 0 || n.call::<1>(self.enter, &[ped[0], ped[1], 9, 0])?[0] as u8 == 0 {
                return None;
            }
            if n.call::<1>(self.seated, ped)?[0] as u8 != 0 {
                let vehicle = n.call::<2>(self.vehicle, &[ped[0], ped[1], 0])?;
                if vehicle[0] == 0
                    || n.call::<2>(self.occupant, &[vehicle[0], vehicle[1], u32::MAX.into()])?
                        != *ped
                {
                    return None;
                }
                true
            } else {
                if n.call::<1>(self.can_use, ped)?[0] as u8 == 0 {
                    return None;
                }
                false
            }
        };
        let memory = host.memory();
        let read = Reader(|at, out: &mut [u8]| memory.read(at, out));
        let mut index = self.index.lock().ok()?;
        index.permits(&read, host.title_base(), driving)
    }
}

// Guarded little-endian reads only. The game rebuilds arrays in place.
struct Reader<F>(F);
impl<F: Fn(usize, &mut [u8]) -> bool> Reader<F> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut out = [0; N];
        (self.0)(at, &mut out).then_some(out)
    }
    fn word(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(at)?))
    }
    fn ptr(&self, at: usize) -> Option<usize> {
        let p = usize::from_le_bytes(self.bytes(at)?);
        (0x10000..=usize::MAX - 0x600000).contains(&p).then_some(p)
    }
    fn table(&self, base: usize) -> Option<(usize, usize)> {
        let at = base.checked_add(TABLE)?;
        let count = self.word(at)? as usize;
        (1..=0x4000)
            .contains(&count)
            .then_some((self.ptr(at.checked_add(4)?)?, count))
    }
    fn up(&self, base: usize, array: usize, slot: usize) -> Option<bool> {
        let action = array + slot * STRIDE;
        let n = self.word(action + 4)? as usize;
        if !(1..=64).contains(&n) {
            return None;
        }
        let list = self.ptr(action + 8)?;
        for i in 0..n {
            let binding = self.ptr(list + 8 * i)?;
            if self.bytes::<1>(binding + 0x41)? != [1] {
                continue;
            }
            if u16::from_le_bytes(self.bytes(binding + 0x18)?) as usize != slot {
                return None;
            }
            let desc = self.ptr(binding + 0x10)?;
            let count = self.word(desc + 4)?;
            if !(1..=32).contains(&count) || count > self.word(desc)? {
                return None;
            }
            let records = self.ptr(desc + 8)?;
            for j in 0..count as usize {
                let record = records + 12 * j;
                if self.word(record)? == 0x3000 && self.word(record + 4)? == 0xf000 {
                    // Plain and threshold records are alternatives. Multi-input
                    // chords do not imply Up on its own is safe.
                    let class = self.ptr(binding)?.checked_sub(base)?;
                    return Some(
                        matches!(class, 0x065b_4c80 | 0x065b_4f20)
                            || (class == 0x065b_4e00 && count == 1),
                    );
                }
            }
        }
        Some(false)
    }
}

#[derive(Default)]
struct Index {
    table: (usize, usize),
    slots: Option<[usize; 4]>,
}

impl Index {
    // Cache positions only. Permissions and ownership are never cached.
    fn permits(
        &mut self,
        r: &Reader<impl Fn(usize, &mut [u8]) -> bool>,
        base: usize,
        driving: bool,
    ) -> Option<bool> {
        let (array, count) = r.table(base)?;
        if self.table != (array, count) {
            let mut found = [None; 4];
            const CHUNK: usize = 32;
            let mut bytes = [0; CHUNK * STRIDE];
            for start in (0..count).step_by(CHUNK) {
                let data = &mut bytes[..(count - start).min(CHUNK) * STRIDE];
                if !(r.0)(array + start * STRIDE, data) {
                    return None;
                }
                for (i, raw) in data.as_chunks::<STRIDE>().0.iter().enumerate() {
                    let id = u32::from_le_bytes(raw[0x128..0x12c].try_into().ok()?);
                    if let Some(k) = IDS.iter().position(|&x| x == id)
                        && found[k].replace(start + i).is_some()
                    {
                        return None;
                    }
                }
            }
            let [phone, script, drive, hotwire] = found;
            self.table = (array, count);
            self.slots = match (phone, script, drive, hotwire) {
                (Some(p), Some(s), Some(d), Some(h)) => Some([p, s, d, h]),
                _ => None,
            };
        }
        let slots = self.slots?;
        let mut enabled = [false; 4];
        for (i, slot) in slots.into_iter().enumerate() {
            let action = array + slot * STRIDE;
            if r.word(action + 0x128)? != IDS[i] {
                return None;
            }
            enabled[i] = r.word(action + 0x158)? & 2 != 0;
        }
        // Pause deactivates PHONE. Reject an active scripted Up even
        // if both actions are enabled during the handoff.
        Some(
            enabled == [true, false, driving, false]
                && r.up(base, array, slots[0])?
                && r.table(base)? == self.table,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x1000_0000;
    const ARRAY: usize = 0x20000;
    const LIST: usize = 0x30000;
    const ENTRY: usize = 0x30100;
    const DESC: usize = 0x30200;
    const RECORD: usize = 0x30300;
    struct State(Vec<u8>);
    impl State {
        fn put<const N: usize>(&mut self, at: usize, bytes: [u8; N]) {
            self.0[at - ARRAY..at - ARRAY + N].copy_from_slice(&bytes);
        }
        fn normal() -> Self {
            let mut state = Self(vec![0; 0x10400]);
            for (i, id) in IDS.iter().enumerate() {
                state.put(ARRAY + i * STRIDE + 0x128, id.to_le_bytes());
            }
            state.put(ARRAY + 0x158, [2]);
            state.put(ARRAY + 2 * STRIDE + 0x158, [2]);
            state.put(ARRAY + 4, [1]);
            state.put(ARRAY + 8, LIST.to_le_bytes());
            state.put(LIST, ENTRY.to_le_bytes());
            state.put(ENTRY, (BASE + 0x65b_4c80).to_le_bytes());
            state.put(ENTRY + 0x10, DESC.to_le_bytes());
            state.put(ENTRY + 0x41, [1]);
            state.put(DESC, [1]);
            state.put(DESC + 4, [1]);
            state.put(DESC + 8, RECORD.to_le_bytes());
            state.put(RECORD, 0x3000u32.to_le_bytes());
            state.put(RECORD + 4, 0xf000u32.to_le_bytes());
            state
        }
        fn allows(&self, index: &mut Index, driving: bool) -> bool {
            let read = Reader(|at: usize, out: &mut [u8]| {
                if at == BASE + TABLE {
                    out.copy_from_slice(&4u32.to_le_bytes())
                } else if at == BASE + TABLE + 4 {
                    out.copy_from_slice(&ARRAY.to_le_bytes())
                } else if let Some(src) = at
                    .checked_sub(ARRAY)
                    .and_then(|pos| self.0.get(pos..pos + out.len()))
                {
                    out.copy_from_slice(src)
                } else {
                    return false;
                }
                true
            });
            index.permits(&read, BASE, driving) == Some(true)
        }
    }

    #[test]
    fn pause_and_script_input_block_on_foot_wake() {
        let mut state = State::normal();
        let mut index = Index::default();
        state.put(ARRAY + 2 * STRIDE + 0x158, [0]);
        assert!(state.allows(&mut index, false));
        assert!(!state.allows(&mut index, true));
        state.put(ARRAY + 0x158, [0]);
        assert!(!state.allows(&mut index, false));
        state.put(ARRAY + 0x158, [2]);
        state.put(ARRAY + STRIDE + 0x158, [2]);
        assert!(!state.allows(&mut index, false));
        state.put(ARRAY + STRIDE + 0x158, [0]);
        assert!(state.allows(&mut index, false));
    }

    #[test]
    fn cached_slots_never_cache_permission_or_ownership() {
        let mut index = Index::default();
        assert!(State::normal().allows(&mut index, true));
        for (at, value) in [
            (ARRAY + 0x158, 0),
            (ARRAY + STRIDE + 0x158, 2),
            (ARRAY + 2 * STRIDE + 0x158, 0),
            (ARRAY + 3 * STRIDE + 0x158, 2),
            (ARRAY + STRIDE + 0x128, 0),
            (ARRAY + 4, 65),
            (ENTRY + 0x41, 0),
            (ENTRY + 0x18, 1),
            (DESC + 4, 2),
            (RECORD, 1),
            (RECORD + 4, 1),
        ] {
            let mut state = State::normal();
            state.put(at, [value]);
            assert!(!state.allows(&mut index, true), "failed at {at:x}");
        }
        let mut state = State::normal();
        state.put(ENTRY, (BASE + 0x65b_4e00).to_le_bytes());
        state.put(DESC, [2]);
        state.put(DESC + 4, [2]);
        assert!(!state.allows(&mut index, true));
        state.put(ARRAY + 8, usize::MAX.to_le_bytes());
        assert!(!state.allows(&mut index, true));
    }
}
