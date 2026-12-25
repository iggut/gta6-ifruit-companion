//! Query the surface VISE actually attached to slot zero of the held phone.
//! Screen watcher IDs identify GPU images, not the title's render target IDs.
use pengvin_mod::hooks::Natives;

#[derive(Clone, Copy)]
pub(super) struct Display {
    pub entity: [u64; 2],
    pub target: i32,
}

pub(super) struct PhoneDisplay {
    phone_model: u64,
    hands: [u64; 2],
    exists: u64,
    model: u64,
    target: u64,
}

impl PhoneDisplay {
    pub fn resolve(n: &Natives) -> Option<Self> {
        Some(Self {
            phone_model: n.resolve("MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED")?,
            hands: [
                n.resolve("ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND")?,
                n.resolve("ENTITY::_GET_ENTITY_ATTACHED_TO_PED_LEFT_HAND")?,
            ],
            exists: n.resolve("ENTITY::DOES_ENTITY_EXIST")?,
            model: n.resolve("ENTITY::GET_ENTITY_MODEL")?,
            target: n.resolve("HUD::_GET_ENTITY_RENDER_TARGET_ID")?,
        })
    }

    pub fn sample(&self, n: &Natives, ped: &[u64; 2]) -> Option<Display> {
        // Called only from the script tick. Both ped and entity handles occupy two cells.
        unsafe {
            let model = n.call::<1>(self.phone_model, ped)?[0] as u32;
            if model == 0 {
                return None;
            }
            self.hands.iter().find_map(|&hand| {
                let entity = n.call::<2>(hand, ped)?;
                if entity == [0, 0]
                    || n.call::<1>(self.exists, &entity)?[0] as u8 == 0
                    || n.call::<1>(self.model, &entity)?[0] as u32 != model
                {
                    return None;
                }
                let target = n.call::<1>(self.target, &[entity[0], entity[1], 0])?[0] as i32;
                (target >= 0).then_some(Display { entity, target })
            })
        }
    }
}
