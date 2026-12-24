// SPDX-License-Identifier: GPL-3.0-or-later
//! Vodka can create the local player while the loading screen still owns Up.
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(2);
// The scripted spawn camera can stay up until the first player input.
// Give the entry sequence more time, without making movement a prerequisite.
const SCRIPTED_SETTLE: Duration = Duration::from_secs(12);
const POLL_GAP: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(crate) struct WakeGate {
    run: Option<Run>,
}

struct Run {
    since: Instant,
    last: Instant,
    cinematic: bool,
}

impl WakeGate {
    pub(crate) fn ready(
        &mut self,
        now: Instant,
        visible: bool,
        gameplay: bool,
        holding_input: bool,
        cinematic: bool,
        world: Option<Duration>,
    ) -> bool {
        // Keep a visible phone usable even if its camera takes over the scene.
        let Some(age) = world.filter(|_| gameplay && !holding_input) else {
            self.run = None;
            return visible;
        };
        let run = self.run.get_or_insert(Run {
            since: now,
            last: now,
            cinematic,
        });
        if run.cinematic != cinematic || now.duration_since(run.last) > POLL_GAP {
            run.since = now;
            run.cinematic = cinematic;
        }
        run.last = now;
        // A brief loading screen can reset the renderer between input polls.
        let settle = if cinematic { SCRIPTED_SETTLE } else { SETTLE };
        visible || (age >= settle && now.duration_since(run.since) >= settle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal(gate: &mut WakeGate, now: Instant) -> bool {
        gate.ready(
            now,
            false,
            true,
            false,
            false,
            Some(Duration::from_secs(30)),
        )
    }

    #[test]
    fn local_player_alone_does_not_allow_a_wake() {
        let mut gate = WakeGate::default();
        let start = Instant::now();
        for ms in (0..10000).step_by(100) {
            assert!(!gate.ready(
                start + Duration::from_millis(ms),
                false,
                true,
                false,
                false,
                None
            ));
        }
        for ms in (0..=2000).step_by(100) {
            let now = start + Duration::from_millis(10000 + ms);
            assert_eq!(normal(&mut gate, now), ms == 2000);
        }
    }

    #[test]
    fn transition_between_polls_restarts_world_settling() {
        let mut gate = WakeGate::default();
        let start = Instant::now();
        for ms in (0..=2000).step_by(100) {
            normal(&mut gate, start + Duration::from_millis(ms));
        }
        assert!(normal(&mut gate, start + Duration::from_millis(2100)));
        for ms in (0..=2000).step_by(100) {
            let age = Duration::from_millis(ms);
            let now = start + Duration::from_millis(2200) + age;
            assert_eq!(
                gate.ready(now, false, true, false, false, Some(age)),
                ms == 2000
            );
        }
    }

    #[test]
    fn pause_pipeline_hold_and_cinematic_each_interrupt_gameplay() {
        for (gameplay, held, cinematic) in [
            (false, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            let mut gate = WakeGate::default();
            let start = Instant::now();
            for ms in (0..=2000).step_by(100) {
                normal(&mut gate, start + Duration::from_millis(ms));
            }
            let now = start + Duration::from_millis(2100);
            assert!(!gate.ready(now, false, gameplay, held, cinematic, Some(SETTLE)));
            for ms in (100..=2100).step_by(100) {
                assert_eq!(
                    normal(&mut gate, now + Duration::from_millis(ms)),
                    ms == 2100
                );
            }
        }
    }

    #[test]
    fn scripted_spawn_can_wake_without_a_movement_key() {
        let start = Instant::now();
        let mut gate = WakeGate::default();
        for ms in (0..=12000).step_by(100) {
            let age = Duration::from_millis(ms);
            assert_eq!(
                gate.ready(start + age, false, true, false, true, Some(age)),
                ms == 12000
            );
        }
        let now = start + Duration::from_millis(12100);
        assert!(!gate.ready(now, false, true, false, true, Some(Duration::ZERO)));
    }

    #[test]
    fn stalled_polling_cannot_count_as_continuous_gameplay() {
        let mut gate = WakeGate::default();
        let start = Instant::now();
        assert!(!normal(&mut gate, start));
        assert!(!normal(&mut gate, start + Duration::from_secs(10)));
    }

    #[test]
    fn visible_phone_remains_controllable_without_arming_a_hidden_wake() {
        let mut gate = WakeGate::default();
        let now = Instant::now();
        assert!(gate.ready(now, true, false, true, true, None));
        assert!(!normal(&mut gate, now + Duration::from_millis(100)));
    }
}
