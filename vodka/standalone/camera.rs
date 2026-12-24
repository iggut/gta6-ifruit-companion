// SPDX-License-Identifier: GPL-3.0-or-later
//! Time-limited camera input merged into Vodka's normal gamepad reports.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::server::{Bridge, Control, MAX_QUEUE_LEN};

pub const SHUTTER: u8 = 0xf0;

pub struct Controller {
    aim: Mutex<Option<([f32; 2], Instant)>>,
    last_look: Mutex<Option<Instant>>,
}

impl Controller {
    pub fn new() -> Self {
        Self {
            aim: Mutex::new(None),
            last_look: Mutex::new(None),
        }
    }

    pub fn look(&self, bridge: &Bridge, dx: f32, dy: f32) -> Result<(), &'static str> {
        bridge.camera_mouse_allowed()?;
        let now = Instant::now();
        let scale = {
            let mut last = self.last_look.lock().unwrap_or_else(|e| e.into_inner());
            let dt_ms = last
                .replace(now)
                .map_or(33.0, |prev| now.duration_since(prev).as_millis().clamp(12, 60) as f32);
            33.0 / dt_ms
        };
        let axes = [
            (dx * scale / 12.0).clamp(-1.0, 1.0),
            (-dy * scale / 12.0).clamp(-1.0, 1.0),
        ];
        *self.aim.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((axes, now + Duration::from_millis(45)));
        Ok(())
    }

    pub(crate) fn sample(&self, now: Instant) -> [f32; 2] {
        self.aim.lock().unwrap_or_else(|e| e.into_inner())
            .filter(|(_, until)| now < *until)
            .map_or([0.0; 2], |(axes, _)| axes)
    }

    pub(crate) fn clear(&self) {
        *self.aim.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.last_look.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn click(&self, bridge: &Bridge) -> Result<(), &'static str> {
        self.button(bridge, SHUTTER, 90)
    }

    pub fn wheel(&self, bridge: &Bridge, steps: i32) -> Result<(), &'static str> {
        self.button(bridge, if steps > 0 { 0x26 } else { 0x28 }, 70)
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
