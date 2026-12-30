//! TRAP draws a GPS route without setting the player's map waypoint.
//! Keep the destination local. Only the usual guidance leaves the game.
use super::edit;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(super) const TOPIC: &str = "ifruit:trap_route_v1";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Goal {
    x: f32,
    y: f32,
}

#[derive(Default)]
pub(crate) struct TrapRoute(Mutex<Option<(Instant, Goal)>>);

impl TrapRoute {
    pub(super) fn report(&self, body: &str, now: Instant) {
        let goal = serde_json::from_str::<Goal>(body)
            .ok()
            .filter(|g| g.x.abs() < 100_000.0 && g.y.abs() < 100_000.0);
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = goal.map(|g| (now, g));
    }

    pub(crate) fn clear(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub(crate) fn current(&self, now: Instant) -> Option<(f32, f32)> {
        // The mod renews once per game second. Expire a silent/crashed
        // provider even if no unload event reached the host.
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (seen, goal) = state.as_ref()?;
        if now.saturating_duration_since(*seen) >= Duration::from_secs(3) {
            *state = None;
            return None;
        }
        Some((goal.x, goal.y))
    }
}

// Applied only after the installed drop-off script's digest has matched.
// The private timer runs for an active job, never for a queued order. A
// walk-up has no fixed destination and must not inherit a previous route.
pub(super) fn adapt(mut s: String) -> Option<String> {
    edit(
        &mut s,
        "local function tell_time()",
        r#"local function tell_time()
    pcall(vise.events.emit, "ifruit:trap_route_v1", if job.walk == nil then {x=job.x, y=job.y} else false)"#,
    )?;
    for anchor in [
        "local function end_job(result, text)",
        "pcall(vise.on_unload, function()\n\tmark(false)",
    ] {
        edit(
            &mut s,
            anchor,
            &format!("{anchor}\n    pcall(vise.events.emit, \"ifruit:trap_route_v1\", false)"),
        )?;
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fresh_finite_destinations_survive() {
        let route = TrapRoute::default();
        let at = Instant::now();
        let here = r#"{"x":-120.25,"y":71}"#;
        for bad in [
            "false",
            "{}",
            r#"{"x":1,"y":2,"id":3}"#,
            r#"{"x":1e90,"y":0}"#,
            r#"{"x":0,"y":-100000}"#,
            r#"{"x":"1","y":1}"#,
        ] {
            route.report(here, at);
            assert_eq!(route.current(at), Some((-120.25, 71.)));
            route.report(bad, at);
            assert!(route.current(at).is_none());
        }
        route.report(here, at);
        route.report(r#"{"x":3,"y":4}"#, at + Duration::from_secs(2));
        assert_eq!(route.current(at + Duration::from_secs(4)), Some((3., 4.)));
        assert!(route.current(at + Duration::from_secs(5)).is_none());
        assert!(route.current(at).is_none());
    }
}
