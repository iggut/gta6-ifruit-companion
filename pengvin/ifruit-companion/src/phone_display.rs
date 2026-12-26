//! Some mods call graphics natives directly through the mod API, outside the script
//! interpreter's native watches. The HUD getter keeps returning the stock ID.
//! Observe the three handlers through PengVIn's shared ABI 1.6 detour chains.
use pengvin_mod::{
    Host, LogLevel,
    detours::{DetourDesc, HOOK_OK},
    hooks::Natives,
};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

type Entity = [u64; 2];

#[derive(Default)]
struct Targets {
    next: u64,
    live: Vec<Surface>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Display {
    pub id: i32,
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub readable: bool,
}

struct Surface {
    width: u32,
    height: u32,
    id: i32,
    generation: u64,
    entity: Option<Entity>,
}

impl Targets {
    fn allocate(&mut self, id: i32, width: u32, height: u32) {
        if id < 0 {
            return;
        }
        self.release(id);
        // Keep dimensions as metadata only. No image is read until a custom
        // target is attached to slot zero of the actual phone.
        self.next += 1;
        self.live.push(Surface {
            width,
            height,
            id,
            generation: self.next,
            entity: None,
        });
    }

    fn attach(&mut self, entity: Entity, slot: u32, id: i32) {
        if slot != 0 || entity == [0, 0] {
            return;
        }
        for surface in &mut self.live {
            if surface.id == id {
                surface.entity = Some(entity);
            } else if surface.entity == Some(entity) {
                surface.entity = None;
            }
        }
    }

    fn release(&mut self, id: i32) {
        self.live.retain(|s| s.id != id);
    }

    fn attached(&self, phone: Entity, stock: i32) -> Option<Display> {
        let active = self.live.iter().find(|s| s.entity == Some(phone))?;
        if active.id == stock {
            return None;
        }
        let (width, height) = (active.width, active.height);
        // The SDK identifies draws by dimensions, not script IDs. Never
        // guess which one to show when two allocations could match.
        let readable = (width, height) != (super::WIDTH, super::HEIGHT)
            && (1..=4096).contains(&width)
            && (1..=4096).contains(&height)
            && !self
                .live
                .iter()
                .any(|s| s.id != active.id && (s.width, s.height) == (width, height));
        Some(Display {
            id: active.id,
            generation: active.generation,
            width,
            height,
            readable,
        })
    }
}

static TARGETS: Mutex<Targets> = Mutex::new(Targets {
    next: 0,
    live: Vec::new(),
});
fn targets() -> std::sync::MutexGuard<'static, Targets> {
    TARGETS.lock().unwrap_or_else(|e| e.into_inner())
}

#[repr(C)]
struct Context {
    args: *const u64,
    result: *const u64,
    argc: i32,
    retc: u32,
}
type Handler = unsafe extern "win64" fn(*mut Context);
static ORIGINAL: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

unsafe extern "win64" fn observe<const I: usize>(ctx: *mut Context) {
    // The SDK fills out_original before enabling this link. Pass through
    // exactly once, including metadata queries (negative argument count).
    let original: Handler = unsafe { std::mem::transmute(ORIGINAL[I].load(Ordering::Acquire)) };
    unsafe { original(ctx) };
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // Native cells are borrowed only for the duration of this call.
        let Some(c) = (unsafe { ctx.as_ref() }) else {
            return;
        };
        let required = if I == 2 { 1 } else { 4 };
        if c.argc < required || c.args.is_null() {
            return;
        }
        let args = unsafe { std::slice::from_raw_parts(c.args, required as usize) };
        match I {
            0 if !c.result.is_null() => {
                targets().allocate(unsafe { *c.result } as i32, args[0] as u32, args[1] as u32)
            }
            1 => targets().attach([args[0], args[1]], args[2] as u32, args[3] as i32),
            2 => targets().release(args[0] as i32),
            _ => {}
        }
    }));
}

// Handler addresses, argument layout and signatures for title 1.0.2.1 only.
const SITES: [(usize, &[u8], Handler); 3] = [
    (
        0x03c0_52d0,
        &[
            0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0, 0x48, 0x89, 0xce, 0x78, 0x3f,
        ],
        observe::<0>,
    ),
    (
        0x03c1_7f90,
        &[
            0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x83, 0x79, 0x10, 0, 0x48, 0x89, 0xce, 0x78,
            0x64,
        ],
        observe::<1>,
    ),
    (
        0x03c0_6ef0,
        &[
            0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0, 0x48, 0x89, 0xce, 0x78, 0x27,
        ],
        observe::<2>,
    ),
];

pub(super) struct PhoneDisplay {
    stock_target: u64,
    phone_model: u64,
    hands: [u64; 2],
    exists: u64,
    model: u64,
    handles: Mutex<Vec<u64>>,
    last_phone: Mutex<Option<Entity>>,
}

impl PhoneDisplay {
    pub fn resolve(n: &Natives) -> Option<Self> {
        Some(Self {
            stock_target: n.resolve("HUD::_GET_ENTITY_RENDER_TARGET_ID")?,
            phone_model: n.resolve("MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED")?,
            hands: [
                n.resolve("ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND")?,
                n.resolve("ENTITY::_GET_ENTITY_ATTACHED_TO_PED_LEFT_HAND")?,
            ],
            exists: n.resolve("ENTITY::DOES_ENTITY_EXIST")?,
            model: n.resolve("ENTITY::GET_ENTITY_MODEL")?,
            handles: Mutex::default(),
            last_phone: Mutex::default(),
        })
    }
    pub fn install(&self, host: Host) -> bool {
        let base = host.title_base();
        if host.title_timestamp() != 0x6af7_83d4
            || base == 0
            || SITES
                .iter()
                .any(|(rva, bytes, _)| rva + bytes.len() > host.title_image_size() as usize)
        {
            return false;
        }
        let api = &host.raw().detours;
        for (i, (rva, bytes, callback)) in SITES.into_iter().enumerate() {
            let desc = DetourDesc {
                size: DetourDesc::SIZE_V1_6,
                flags: 0,
                target: base + rva,
                expected: bytes.as_ptr(),
                expected_len: bytes.len(),
                detour: callback as usize,
                out_original: ORIGINAL[i].as_ptr(),
            };
            let mut handle = 0;
            // Each entry has the Win64 handler signature. The host checks the
            // original bytes even when another mod already observes this site.
            let status = unsafe { (api.install)(api.ctx, &desc, &mut handle) };
            if status != HOOK_OK {
                host.log(
                    LogLevel::Warn,
                    &format!("iFruit display observer {i} unavailable ({status})"),
                );
                self.remove(host);
                return false;
            }
            self.handles.lock().unwrap().push(handle);
        }
        true
    }
    pub fn remove(&self, host: Host) {
        let api = &host.raw().detours;
        for handle in self.handles.lock().unwrap().drain(..).rev() {
            // Only unlink handles returned to this mod.
            unsafe { (api.remove)(api.ctx, handle) };
        }
        targets().live.clear();
    }
    pub fn sample(&self, n: &Natives, ped: &Entity) -> Option<Display> {
        if targets().live.is_empty() {
            return None;
        }
        // Never hold the target lock across native calls. A brief hand-leave
        // can keep the same page attached until the mod rebinds or frees it.
        let current = self.handset(n, ped);
        let mut last = self.last_phone.lock().unwrap();
        if current.is_some() {
            *last = current;
        }
        let phone = (*last)?;
        let stock = unsafe { n.call::<1>(self.stock_target, &[phone[0], phone[1], 0]) }?[0] as i32;
        targets().attached(phone, stock)
    }
    fn handset(&self, n: &Natives, ped: &Entity) -> Option<Entity> {
        // Script tick only. Ped and entity handles each occupy two cells.
        unsafe {
            let model = n.call::<1>(self.phone_model, ped)?[0] as u32;
            if model == 0 {
                return None;
            }
            self.hands.iter().find_map(|&hand| {
                let entity = n.call::<2>(hand, ped)?;
                (entity != [0, 0]
                    && n.call::<1>(self.exists, &entity)?[0] as u8 != 0
                    && n.call::<1>(self.model, &entity)?[0] as u32 == model)
                    .then_some(entity)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_handover_reuses_id_and_ignores_unrelated_updates() {
        let mut targets = Targets::default();
        let phone = [10, 20];
        targets.allocate(35, 512, 1024);
        targets.allocate(32767, 690, 1206);
        assert_eq!(targets.attached(phone, 35), None);
        targets.attach(phone, 0, 32767);
        targets.attach(phone, 1, 35);
        targets.attach([11, 22], 0, 35);
        assert_eq!(targets.attached(phone, 35).map(|d| d.generation), Some(2));
        targets.attach(phone, 0, 35);
        assert_eq!(targets.attached(phone, 35), None);
        targets.release(32767);
        targets.allocate(32767, 690, 1206);
        targets.attach(phone, 0, 32767);
        assert_eq!(targets.attached(phone, 35).map(|d| d.generation), Some(3));
        let replacement = [15, 21];
        targets.attach(replacement, 0, 32767);
        assert_eq!(targets.attached(phone, 35), None);
        assert_eq!(
            targets.attached(replacement, 35).map(|d| d.generation),
            Some(3)
        );
        targets.release(32767);
        assert_eq!(targets.attached(replacement, 35), None);
    }

    #[test]
    fn native_attachments_are_identified_by_hud_not_dimensions() {
        let mut t = Targets::default();
        let phone = [10, 20];
        t.allocate(35, 512, 512);
        t.attach(phone, 0, 35);
        assert_eq!(t.attached(phone, 35), None);
        t.allocate(36, 512, 1024);
        t.attach(phone, 0, 36);
        assert!(!t.attached(phone, 35).unwrap().readable);
    }

    #[test]
    fn any_phone_dimensions_and_no_guessing_on_collisions() {
        let mut t = Targets::default();
        let phone = [5, 6];
        for (w, h) in [(414, 896), (1366, 768), (720, 720), (384, 640)] {
            t.allocate(9, w, h);
            t.attach(phone, 0, 9);
            let found = t.attached(phone, 35).unwrap();
            assert_eq!((found.width, found.height), (w, h));
            assert!(found.readable);
            t.allocate(10, w, h);
            assert!(!t.attached(phone, 35).unwrap().readable);
            t.release(10);
            assert_eq!(t.attached(phone, 35), Some(found));
        }
        t.allocate(9, u32::MAX, 800);
        t.attach(phone, 0, 9);
        assert!(!t.attached(phone, 35).unwrap().readable);
    }
}
