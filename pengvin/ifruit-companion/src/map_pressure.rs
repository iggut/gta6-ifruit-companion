// SPDX-License-Identifier: GPL-3.0-or-later
//! Yield nonessential atlas work while PengVIn needs RAM for scene streaming.

fn reading(s: &str) -> Option<(u64, u64)> {
    let mib = |name: &str| {
        let mut fields = s
            .lines()
            .find_map(|line| line.strip_prefix(name))?
            .split_whitespace();
        let kib = fields.next()?.parse::<u64>().ok()?;
        (fields.next()? == "kB").then_some(kib / 1024)
    };
    let total = mib("MemTotal:")?;
    let available = mib("MemAvailable:")?;
    (total > 0 && available <= total).then_some((total, available))
}

#[derive(Default)]
pub(super) struct Gate {
    paused: bool,
    pub(super) pinched: bool,
    clear_since: Option<u64>,
}

impl Gate {
    // Linux PSI reports the percentage of time all runnable tasks stalled.
    // Pause optional work independently of the keyboard exit guard.
    pub(super) fn stalled() -> bool {
        [("/proc/pressure/memory", 5.), ("/proc/pressure/io", 25.)]
            .iter()
            .any(|(path, threshold)| {
                std::fs::read_to_string(path)
                    .ok()
                    .is_some_and(|s| Self::over(&s, *threshold))
            })
    }

    fn over(text: &str, threshold: f32) -> bool {
        text.lines()
            .find_map(|line| line.strip_prefix("full avg10="))
            .and_then(|s| s.split_whitespace().next()?.parse::<f32>().ok())
            .is_some_and(|n| n.is_finite() && n >= threshold)
    }

    pub(super) fn check(&mut self) -> bool {
        // Only the background thread reads procfs. Missing data fails open.
        let sample = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .as_deref()
            .and_then(reading);
        self.observe(sample, crate::mono_ms())
    }

    fn observe(&mut self, sample: Option<(u64, u64)>, now: u64) -> bool {
        // Yield before the lower streaming cap takes effect. Use the exit
        // threshold from PengVIn shared_memory::Machine::pinched (MiB).
        if let Some((total, available)) = sample {
            let floor = (total / 40).max(384);
            let margin = (total / 16).max(768);
            let headroom = floor + margin / 2;
            self.pinched = available
                < if self.pinched {
                    headroom
                } else {
                    floor + margin / 4
                };
            // Optional collection competes with streaming well before the exit guard.
            // Reserve up to another 512 MiB without changing keyboard handling.
            let collection_floor = headroom + (margin / 4).min(512);
            if available < collection_floor {
                self.paused = true;
                self.clear_since = None;
            } else if self.paused
                && now.saturating_sub(*self.clear_since.get_or_insert(now)) >= 2000
            {
                *self = Self::default();
            }
        } else {
            *self = Self::default();
        }
        self.paused
    }
}

use pengvin_mod::{
    Host,
    input::{VK_ESCAPE, VK_GAMEPAD_B, VK_GAMEPAD_MENU},
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct Pressure {
    low: AtomicBool,
    pinched: AtomicBool,
    exit: Mutex<Exit>,
}

impl Pressure {
    pub(super) fn active(&self) -> bool {
        self.low.load(Ordering::Acquire)
    }

    pub(super) fn set(&self, low: bool, pinched: bool) -> bool {
        if self.pinched.swap(pinched, Ordering::AcqRel) && !pinched {
            *self.exit.lock().unwrap_or_else(|e| e.into_inner()) = Exit::default();
        }
        self.low.swap(low, Ordering::AcqRel) != low
    }

    fn focused(&self, host: Host) -> bool {
        self.pinched.load(Ordering::Acquire)
            && host.input().window_focused()
            && !host.input_ext().focus_held()
    }

    pub(super) fn advise(&self, host: Host, pause: Option<u64>) {
        let Some(id) = pause else { return };
        if !self.pinched.load(Ordering::Acquire) {
            return;
        }
        // SAFETY: the no-argument pause query runs on the title thread on 1.0.2.1.
        let paused = self.focused(host)
            && unsafe { host.natives().call::<1>(id, &[]) }
                .is_some_and(|flags| flags[0] as u32 == 1);
        let warn = self
            .exit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .observe(paused, crate::mono_ms());
        if warn {
            host.toast("Low PC memory. Close unused apps.", 5500);
        }
    }

    pub(super) fn confirm(&self, host: Host, key: u8) -> bool {
        if !self.focused(host) {
            return false;
        }
        let hold = self
            .exit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .confirm(key, crate::mono_ms());
        if hold {
            host.toast("Low RAM. Press again to exit anyway.", 6000);
        }
        hold
    }
}

// The title can keep drawing a blank frame indefinitely if the pause menu
// unloads while the stream budget is pinched. Keep the usable menu visible,
// with a deliberate override. Never send a synthetic action or alter a fade.
#[derive(Default)]
struct Exit {
    paused_at: Option<u64>,
    confirm_by: Option<u64>,
}

impl Exit {
    fn observe(&mut self, paused: bool, now: u64) -> bool {
        if !paused {
            *self = Self::default();
            return false;
        }
        self.paused_at.replace(now).is_none()
    }

    fn confirm(&mut self, key: u8, now: u64) -> bool {
        if !matches!(key, VK_ESCAPE | b'M' | VK_GAMEPAD_B | VK_GAMEPAD_MENU)
            || !self
                .paused_at
                .is_some_and(|last| now.saturating_sub(last) < 250)
            || self.confirm_by.is_some_and(|until| now < until)
        {
            return false;
        }
        self.confirm_by = Some(now.saturating_add(6000));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yields_before_streaming_is_pinched_and_recovers_without_chatter() {
        let mut gate = Gate::default();
        let mut sample = |mib, ms| gate.observe(Some((31773, mib)), ms);
        assert!(!sample(3500, 0));
        assert!(sample(2150, 250));
        assert!(sample(1550, 500));
        assert!(sample(1100, 1000));
        assert!(sample(1650, 3500));
        assert!(sample(2000, 4000));
        assert!(sample(1400, 4300));
        assert!(sample(2600, 5000));
        assert!(sample(2600, 6500));
        assert!(!sample(2600, 7000));
    }

    #[test]
    fn unavailable_or_malformed_readings_cannot_disable_gps_forever() {
        assert_eq!(
            reading("MemAvailable:    1126400 kB\nMemTotal: 32536020 kB"),
            Some((31773, 1100))
        );
        for invalid in [
            "",
            "MemTotal: 32536020 kB",
            "MemTotal: 1024 kB\nMemAvailable: 37 GB",
            "MemAvailable: 2048 kB\nMemTotal: 1024 kB",
        ] {
            assert_eq!(reading(invalid), None);
        }
        let mut gate = Gate::default();
        assert!(gate.observe(Some((31773, 1100)), 0));
        assert!(!gate.observe(None, 1500));
    }
}

#[cfg(test)]
#[test]
fn only_confirm_during_real_pinching_with_hysteresis() {
    let mut gate = Gate::default();
    for (mib, pinched) in [(1600, false), (1100, true), (1650, true), (2000, false)] {
        assert!(gate.observe(Some((31773, mib)), 120));
        assert_eq!(gate.pinched, pinched);
    }
    gate.observe(Some((31773, 1100)), 300);
    gate.observe(None, 350);
    assert!(!gate.pinched);
}

#[cfg(test)]
#[test]
fn one_exit_warning_only_with_a_fresh_pause_and_real_exit_edge() {
    for key in [VK_ESCAPE, b'M', VK_GAMEPAD_MENU, VK_GAMEPAD_B] {
        let mut exit = Exit::default();
        assert!(!exit.confirm(key, 90));
        assert!(exit.observe(true, 100));
        assert!(!exit.observe(true, 110));
        assert!(!exit.confirm(b'W', 115));
        assert!(exit.confirm(key, 124));
        assert!(!exit.confirm(key, 175));
        assert!(!exit.confirm(key, 500));
        exit.observe(false, 530);
        assert!(!exit.confirm(key, 540));
        exit.observe(true, 900);
        assert!(!exit.confirm(key, 1400));
        exit.observe(true, 2000);
        assert!(exit.confirm(key, 2001));
        exit.observe(true, 11000);
        assert!(exit.confirm(key, 11001));
    }
}

#[cfg(test)]
#[test]
fn shed_background_work_only_for_full_stalls() {
    assert!(Gate::over(
        "some avg10=80.00\nfull avg10=25.00 avg60=3.10",
        25.
    ));
    for sample in [
        "some avg10=90.00",
        "full avg10=bad",
        "full avg10=0.22 avg60=95.00",
        "",
    ] {
        assert!(!Gate::over(sample, 5.));
    }
}
