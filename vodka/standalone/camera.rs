// SPDX-License-Identifier: GPL-3.0-or-later
//! Time-limited camera input merged into Vodka's normal gamepad reports.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::server::{Bridge, Control, MAX_QUEUE_LEN};

pub const SHUTTER: u8 = 0xf0;

pub struct Controller {
    aim: Mutex<Option<([f32; 2], Instant)>>,
}

impl Controller {
    pub fn new() -> Self { Self { aim: Mutex::new(None) } }

    pub fn look(&self, bridge: &Bridge, dx: f32, dy: f32) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        let axes = [(dx / 12.0).clamp(-1.0, 1.0), (-dy / 12.0).clamp(-1.0, 1.0)];
        *self.aim.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((axes, Instant::now() + Duration::from_millis(70)));
        Ok(())
    }

    pub(crate) fn sample(&self, now: Instant) -> [f32; 2] {
        self.aim.lock().unwrap_or_else(|e| e.into_inner())
            .filter(|(_, until)| now < *until)
            .map_or([0.0; 2], |(axes, _)| axes)
    }

    pub(crate) fn clear(&self) {
        *self.aim.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn click(&self, bridge: &Bridge) -> Result<(), &'static str> {
        self.button(bridge, SHUTTER, 150)
    }

    pub fn wheel(&self, bridge: &Bridge, steps: i32) -> Result<(), &'static str> {
        self.button(bridge, if steps > 0 { 0x26 } else { 0x28 }, 100)
    }

    fn button(&self, bridge: &Bridge, key: u8, ms: u64) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        let mut controls = bridge.commands.lock().unwrap_or_else(|e| e.into_inner());
        if controls.queue.len() >= MAX_QUEUE_LEN {
            return Err("busy");
        }
        controls.queue.push_back(Control::Button(key, Duration::from_millis(ms)));
        Ok(())
    }
}
