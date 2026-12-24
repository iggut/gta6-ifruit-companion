// SPDX-License-Identifier: GPL-3.0-or-later
//! Ownership of D-pad Up is sampled under the title's control-system lock.
//! Both the opening sequence and the idle spawn use a scripted camera.
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const DPAD_UP: u32 = 0x3000;
// Retail 1.0.2.1 control names, hashed with the title's joaat.
const INPUT_PHONE: u32 = 0x4cf8_71d0;
const INPUT_SCRIPT_PAD_UP: u32 = 0x0dc1_5add;

#[derive(Clone, Copy)]
pub(crate) struct UpBindings {
    phone: bool,
    script: bool,
}

impl UpBindings {
    pub(crate) const EMPTY: Self = Self {
        phone: false,
        script: false,
    };

    // The native scan has already checked mapping activation, control index
    // and the enabled bit. A chord containing Up is not a single Up press.
    pub(crate) fn observe(&mut self, action: u32, single_buttons: u16) {
        if single_buttons & 1 != 0 {
            self.phone |= action == INPUT_PHONE;
            self.script |= action == INPUT_SCRIPT_PAD_UP;
        }
    }
}

pub(crate) struct WakeGate(AtomicBool);

impl WakeGate {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    // Publish a complete sample, including empty/invalid tables, on every
    // title input update. Never carry the last good binding through a cut.
    pub(crate) fn publish(&self, bindings: UpBindings) {
        self.0
            .store(bindings.phone && !bindings.script, Ordering::Release);
    }

    pub(crate) fn ready(&self, visible: bool, gameplay: bool, held: bool, world: bool) -> bool {
        if !gameplay || held || !world {
            // Polling can resume before the title updates the bindings.
            self.0.store(false, Ordering::Release);
            return visible;
        }
        visible || self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(actions: &[(u32, u16)]) -> UpBindings {
        let mut up = UpBindings::EMPTY;
        for &(hash, mask) in actions {
            up.observe(hash, mask);
        }
        up
    }

    fn can_wake(gate: &WakeGate) -> bool {
        gate.ready(false, true, false, true)
    }

    #[test]
    fn scripted_up_never_becomes_a_wake_by_waiting() {
        let gate = WakeGate::new();
        assert!(!can_wake(&gate));
        // Replay the live title's script-only D-pad mapping for a long scene.
        for _ in 0..100_000 {
            gate.publish(sample(&[(0x0dc1_5add, 1)]));
            assert!(!can_wake(&gate));
        }
        // Same camera, different owner. No delay or movement required.
        gate.publish(sample(&[(0x4cf8_71d0, 1)]));
        assert!(can_wake(&gate));
    }

    #[test]
    fn cut_or_missing_table_revokes_an_earlier_sample_immediately() {
        let gate = WakeGate::new();
        for next in [UpBindings::EMPTY, sample(&[(INPUT_SCRIPT_PAD_UP, 1)])] {
            gate.publish(sample(&[(INPUT_PHONE, 1)]));
            assert!(can_wake(&gate));
            gate.publish(next);
            assert!(!can_wake(&gate));
        }
    }

    #[test]
    fn script_ownership_wins_regardless_of_scan_order() {
        let gate = WakeGate::new();
        let phone = (INPUT_PHONE, 1);
        let script = (INPUT_SCRIPT_PAD_UP, 1);
        for actions in [[phone, script], [script, phone]] {
            gate.publish(sample(&actions));
            assert!(!can_wake(&gate));
        }
    }

    #[test]
    fn only_a_single_button_phone_mapping_for_up_qualifies() {
        assert_eq!(DPAD_UP, 0x3000);
        let gate = WakeGate::new();
        for mapping in [(INPUT_PHONE, 0), (INPUT_PHONE, 2), (0, 1)] {
            gate.publish(sample(&[mapping]));
            assert!(!can_wake(&gate));
        }
        gate.publish(sample(&[(INPUT_PHONE, 3), (INPUT_SCRIPT_PAD_UP, 2)]));
        assert!(can_wake(&gate));
    }

    #[test]
    fn menus_pipeline_holds_and_missing_world_block_even_with_phone_mapping() {
        let gate = WakeGate::new();
        for (gameplay, held, world) in [
            (false, false, true),
            (true, true, true),
            (true, false, false),
        ] {
            gate.publish(sample(&[(INPUT_PHONE, 1)]));
            assert!(!gate.ready(false, gameplay, held, world));
            assert!(!can_wake(&gate), "stale phone mapping after interruption");
            gate.publish(sample(&[(INPUT_PHONE, 1)]));
            assert!(can_wake(&gate));
        }
    }

    #[test]
    fn visible_phone_can_still_stow_without_a_wake_binding() {
        let gate = WakeGate::new();
        assert!(gate.ready(true, false, true, false));
        assert!(!can_wake(&gate));
    }
}
