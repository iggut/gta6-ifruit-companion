//! A gesture belongs to exactly one acknowledged menu page. Its events
//! never enter the title's key queue, including when the receiver vanishes.
use crate::{cues::Cue, phone_display::Display, server::Control};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const PROBE: Duration = Duration::from_millis(95);
const TIMEOUT: Duration = Duration::from_millis(450);
const LIMIT: usize = 12;
const ROW_STEP: f32 = 0.067;

#[derive(Deserialize, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    app: String,
    target: i32,
    challenge: u32,
    revision: u32,
    open: bool,
    #[serde(default)]
    tap_select: bool,
    #[serde(default)]
    back_only: bool,
    #[serde(default)]
    swipe_pages: bool,
    #[serde(default)]
    swipe_rows: bool,
    #[serde(default)]
    swipe_values: bool,
    #[serde(default)]
    settle_home_back: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScrollReceipt {
    app: String,
    target: i32,
    challenge: u32,
    revision: u32,
    scroll_seq: u32,
}

#[derive(Clone, Copy)]
struct Action {
    kind: &'static str,
    x: f32,
    y: f32,
    held_ms: Option<u32>,
}

fn button(c: &Control) -> Option<Action> {
    let Control::Button(code, _) = *c else {
        return None;
    };
    let kind = match code {
        0x26 => "up",
        0x28 => "down",
        0x25 => "left",
        0x27 => "right",
        0x0d => "accept",
        0x1b => "back",
        b'Q' => "tab_left",
        b'E' => "tab_right",
        _ => return None,
    };
    Some(Action {
        kind,
        x: 0.0,
        y: 0.0,
        held_ms: None,
    })
}

#[derive(Clone, Copy)]
struct Finger {
    start: Instant,
    origin: [f32; 2],
    anchor: [f32; 2],
    axis: Option<usize>,
}

#[derive(Default)]
pub(crate) struct Session {
    display: Option<Display>,
    challenge: u32,
    last_probe: Option<Instant>,
    repaint_due: bool,
    // The first probe starts a deadline. Only a matching page response may
    // extend it, even if we keep retrying the probe while waiting for a reply.
    deadline: Option<Instant>,
    owner: Option<Page>,
    // Generation and logical orientation. Private providers have no
    // orientation signal, so only registered apps can set the second field.
    provider: Option<(u64, bool)>,
    conflict: bool,
    seq: u32,
    finger: Option<Finger>,
    queue: VecDeque<(Action, Instant)>,
    sent: Option<Instant>,
    feedback: Option<Cue>,
    scroll_pending: bool,
}
impl Session {
    #[cfg(test)]
    pub(crate) fn test_page(&mut self, screen: Display, revision: u32) {
        let now = Instant::now();
        self.tick(Some(screen), now);
        self.acknowledge(
            Page {
                app: "test".to_owned(),
                target: screen.id,
                challenge: self.challenge,
                revision,
                open: true,
                tap_select: false,
                back_only: false,
                swipe_pages: false,
                swipe_rows: false,
                swipe_values: false,
                settle_home_back: false,
            },
            now,
        );
    }

    pub(crate) fn cancel(&mut self) {
        self.feedback = None;
        self.scroll_pending = false;
        self.clear_pending();
    }
    fn clear_pending(&mut self) {
        self.queue.clear();
        self.finger = None;
    }
    pub(crate) fn reset(&mut self) {
        self.cancel();
        self.owner = None;
        self.provider = None;
        self.conflict = false;
        self.display = None;
        self.last_probe = None;
        self.repaint_due = false;
        self.deadline = None;
        self.sent = None;
        self.seq = 0;
    }
    fn expired(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|until| now >= until)
    }
    pub(crate) fn active(&self) -> bool {
        !self.conflict
            && (self.owner.is_some() || self.provider.is_some())
            && !self.expired(Instant::now())
    }
    pub(crate) fn requires_route(&self) -> bool {
        self.provider.is_some()
            || self.back_only()
            || self
                .owner
                .as_ref()
                .is_some_and(|p| p.swipe_rows || p.swipe_values)
    }
    pub(crate) fn attached_page(&self) -> bool {
        self.owner.is_some()
    }
    pub(crate) fn tap_select(&self) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|page| page.tap_select && !page.back_only)
    }
    pub(crate) fn swipe_pages(&self) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|page| page.swipe_pages && !page.back_only)
    }
    pub(crate) fn back_only(&self) -> bool {
        self.owner.as_ref().is_some_and(|page| page.back_only)
    }
    pub(crate) fn settle_home_back(&self) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|page| page.settle_home_back)
    }
    pub(crate) fn touching(&self) -> bool {
        self.finger.is_some()
    }
    pub(crate) fn idle_provider(&self) -> bool {
        self.provider.is_some() && self.active() && !self.touching() && self.queue.is_empty()
    }
    // An emitted command alone is not evidence of a hit. Wait for the same
    // app to change its page or close it. Probes and idle redraws are silent.
    fn recent_cue(&self, now: Instant) -> Option<Cue> {
        if self.conflict
            || self.expired(now)
            || now.saturating_duration_since(self.sent?) > Duration::from_millis(250)
        {
            return None;
        }
        self.feedback
    }
    // A highlight can change long before the final sprite batch arrives.
    // Accept a receipt only for the exact scroll still awaiting a result.
    pub(super) fn confirm_scroll(&mut self, receipt: &ScrollReceipt, now: Instant) -> bool {
        if self.scroll_pending
            && self.seq == receipt.scroll_seq
            && self.recent_cue(now) == Some(Cue::Move)
            && self.owner.as_ref().is_some_and(|p| {
                p.swipe_rows
                    && p.target == receipt.target
                    && p.app == receipt.app
                    && p.challenge == receipt.challenge
                    && p.revision == receipt.revision
            })
        {
            self.feedback = None;
            self.scroll_pending = false;
            return true;
        }
        false
    }
    pub(crate) fn page_cue(&self, page: &Page, now: Instant) -> Option<Cue> {
        let old = self.owner.as_ref()?;
        if self.scroll_pending
            || page.app != old.app
            || page.target != old.target
            || page.challenge != old.challenge
            || page.revision < old.revision
            || (page.open && page.revision == old.revision)
        {
            return None;
        }
        self.recent_cue(now)
    }
    pub(crate) fn provider_cue(&self, generation: u64, now: Instant) -> Option<Cue> {
        if self.provider?.0 != generation {
            return None;
        }
        self.recent_cue(now)
    }
    pub(crate) fn reject_feedback(&mut self, generation: u64) {
        if self.provider.is_some_and(|(id, _)| id == generation) {
            self.feedback = None;
        }
    }
    pub(crate) fn acknowledge(&mut self, page: Page, now: Instant) -> bool {
        // Another app on the same challenge causes a conflict. A successful
        // handoff always gets a fresh challenge, even on a reused target.
        let identity = |s: &Self| {
            s.owner.as_ref().map(|p| {
                (
                    p.challenge,
                    p.revision,
                    p.tap_select,
                    p.back_only,
                    p.swipe_pages,
                    p.swipe_rows,
                    p.swipe_values,
                    p.settle_home_back,
                    s.conflict,
                )
            })
        };
        let before = identity(self);
        self.apply_page(page, now);
        before != identity(self)
    }
    fn apply_page(&mut self, page: Page, now: Instant) {
        // Callbacks can run before the next game tick after a long pause.
        if self.expired(now) {
            self.reset();
            return;
        }
        if page.challenge != self.challenge
            || self.display.is_none_or(|d| d.id != page.target)
            || page.app.is_empty()
            || page.app.len() > 96
            || page.revision == 0
            || self.conflict
        {
            return;
        }
        if let Some(old) = &self.owner {
            if old.app != page.app {
                if page.open {
                    self.cancel();
                    self.conflict = true;
                }
                return;
            }
            if old.revision > page.revision {
                return;
            }
        }
        if !page.open {
            // Discard this challenge too. A delayed open with the same
            // revision must not re-arm a closed page on a reused surface.
            self.reset();
            return;
        }
        if self.owner.as_ref() != Some(&page) {
            self.cancel();
            self.repaint_due = true;
            self.owner = Some(page);
        }
        self.deadline = Some(now + TIMEOUT);
    }
    fn push(&mut self, a: Action) {
        if self.queue.len() < LIMIT {
            self.queue.push_back((a, Instant::now()))
        }
    }
    pub(crate) fn buttons(&mut self, controls: &[Control], replace: bool) -> bool {
        if !self.active()
            || controls.is_empty()
            || (self.back_only()
                && (!matches!(controls, [Control::Button(0x1b, _)])
                    || (!replace && !self.queue.is_empty())))
            || controls.iter().any(|c| button(c).is_none())
            || controls.len() + if replace { 0 } else { self.queue.len() } > LIMIT
        {
            return false;
        }
        if replace {
            self.cancel()
        }
        for c in controls {
            self.push(button(c).unwrap())
        }
        true
    }
    #[cfg(test)]
    pub(crate) fn touch(&mut self, point: Option<(f32, f32, bool)>, wheel: Option<i32>) {
        self.contact(point, wheel, None);
    }
    pub(crate) fn contact(
        &mut self,
        point: Option<(f32, f32, bool)>,
        wheel: Option<i32>,
        held_ms: Option<u32>,
    ) {
        if !self.active() || self.back_only() {
            return;
        }
        if point.is_some_and(|(x, y, _)| !x.is_finite() || !y.is_finite()) {
            self.finger = None;
            return;
        }
        if let Some(w) = wheel {
            for _ in 0..w.unsigned_abs().min(5) {
                self.push(Action {
                    kind: if w > 0 { "up" } else { "down" },
                    x: 0.,
                    y: 0.,
                    held_ms: None,
                });
            }
        }
        let Some((x, y, down)) = point else { return };
        let p = [x.clamp(0., 1.), y.clamp(0., 1.)];
        let landscape = matches!(self.provider, Some((_, true)))
            || self.display.is_some_and(|d| d.width > d.height);
        // The drag anchor follows the app's axes. Keep the contact origin
        // and every reported x/y in stream coordinates, including taps.
        let position = if landscape { [p[1], 1. - p[0]] } else { p };
        let Some(mut finger) = self.finger.take() else {
            if down {
                self.finger = Some(Finger {
                    start: Instant::now(),
                    origin: p,
                    anchor: position,
                    axis: None,
                })
            }
            return;
        };
        // Measure both axes in units of the stream's long edge before
        // undoing its clockwise packing. The host rotates taps itself.
        let dx = (p[0] - finger.origin[0]) * 0.5;
        let dy = p[1] - finger.origin[1];
        let (dx, dy) = if landscape { (dy, -dx) } else { (dx, dy) };
        if finger.axis.is_none() && dx.hypot(dy) >= 0.021 {
            finger.axis = Some(usize::from(dy.abs() >= dx.abs()));
        }
        if finger.axis == Some(0) && self.owner.as_ref().is_some_and(|p| p.swipe_pages) {
            // Drag the page with the finger. Commit just one tab on lift,
            // even if the gesture spans the whole screen. A reversal or
            // a turn towards vertical can still cancel the change.
            if down {
                self.finger = Some(finger);
            } else if (position[0] - finger.anchor[0]).abs() >= 0.15 && dx.abs() > dy.abs() {
                self.push(Action {
                    kind: if dx < 0. { "tab_right" } else { "tab_left" },
                    x: p[0],
                    y: p[1],
                    held_ms: None,
                });
            }
            return;
        }
        if finger.axis == Some(0) && self.owner.as_ref().is_some_and(|p| p.swipe_values) {
            // One step per lift, addressed to the original painted control.
            // Never stream repeats as the finger crosses into another row.
            if down {
                self.finger = Some(finger);
            } else if (position[0] - finger.anchor[0]).abs() >= 0.10 && dx.abs() > dy.abs() {
                self.push(Action {
                    kind: if dx > 0. {
                        "adjust_right"
                    } else {
                        "adjust_left"
                    },
                    x: finger.origin[0],
                    y: finger.origin[1],
                    held_ms: None,
                });
            }
            return;
        }
        // A selection-sensitive list retires its route after moving. Send
        // the whole drag once, so no step has to cross that boundary.
        if finger.axis == Some(1) && self.owner.as_ref().is_some_and(|p| p.swipe_rows) {
            let delta = finger.anchor[1] - position[1];
            if down {
                self.finger = Some(finger);
            } else if delta.abs() >= ROW_STEP && dy.abs() > dx.abs() {
                self.push(Action {
                    kind: "scroll",
                    x: 0.,
                    y: delta,
                    held_ms: None,
                });
            }
            return;
        }
        if self.provider.is_some()
            && let Some(axis) = finger.axis
        {
            // Private layers often repaint after every step. Dispatch the
            // entire swipe once on release, against the original revision.
            if down {
                self.finger = Some(finger);
            } else if axis == 1 && dy.abs() >= 0.04 {
                self.push(Action {
                    kind: "scroll",
                    x: 0.,
                    y: -dy,
                    held_ms: None,
                });
            } else if axis == 0 && dx.abs() >= 0.05 {
                self.push(Action {
                    kind: if dx > 0. { "right" } else { "left" },
                    x: 0.,
                    y: 0.,
                    held_ms: None,
                });
            }
            return;
        }
        if let Some(axis) = finger.axis {
            // Drag the list with the finger. Horizontal movement follows
            // the direction of the gesture (folder navigation and steppers).
            let step = if axis == 1 { ROW_STEP } else { 0.15 };
            for _ in 0..5 {
                let amount = position[axis] - finger.anchor[axis];
                if amount.abs() < step {
                    break;
                }
                let kind = match (axis, amount > 0.) {
                    (1, true) => "up",
                    (1, false) => "down",
                    (_, true) => "right",
                    (_, false) => "left",
                };
                self.push(Action {
                    kind,
                    x: p[0],
                    y: p[1],
                    held_ms: None,
                });
                finger.anchor[axis] += step * amount.signum();
            }
        } else if !down {
            // A late lift must never promote an ordinary tap to a hold.
            // Require an explicit client duration and a matching contact here.
            if let Some(ms) = held_ms {
                let elapsed = finger.start.elapsed().as_millis();
                if !(800..=30_000).contains(&ms)
                    || elapsed < 680
                    || elapsed.abs_diff(ms.into()) > 350
                {
                    return;
                }
            }
            // Commit on release, but keep the target under the original
            // press even if a little jitter crossed into the next row.
            self.push(Action {
                kind: "tap",
                x: finger.origin[0],
                y: finger.origin[1],
                held_ms,
            });
        }
        if down {
            self.finger = Some(finger)
        }
    }

    /// No picture yet, an earlier page, or the current page. A static
    /// target may have stopped drawing before we registered the watcher.
    pub(crate) fn viewer_tick(
        &mut self,
        display: Option<Display>,
        now: Instant,
        picture_current: Option<bool>,
    ) -> Option<Value> {
        let display = display.filter(|d| d.readable && d.id >= 0);
        let Some(current) = picture_current else {
            // Request pixels only. Do not establish a challenge or accept
            // any input until the first image has actually been published.
            self.tick(None, now);
            let d = display?;
            if self
                .last_probe
                .is_some_and(|last| now.duration_since(last) < PROBE)
            {
                return None;
            }
            self.last_probe = Some(now);
            return Some(json!({"kind":"repaint", "target":d.id}));
        };
        if !current {
            // Never allow the action-first branch in tick to consume an old
            // picture's input. An acknowledgment can arrive immediately after
            // a probe. Ask once without waiting for the next probe interval.
            self.cancel();
            if self.repaint_due {
                self.last_probe = None;
            }
        }
        self.repaint_due = false;
        let mut command = self.tick(display, now)?;
        if !current && command["kind"] == "probe" {
            command["repaint"] = Value::Bool(true);
        }
        Some(command)
    }

    pub(crate) fn tick(&mut self, display: Option<Display>, now: Instant) -> Option<Value> {
        let display = display.filter(|d| d.readable && d.id >= 0);
        if self.provider.is_some() || self.display != display || self.expired(now) {
            self.reset();
            self.display = display;
            if display.is_some() {
                self.challenge = self.challenge.wrapping_add(1).max(1);
                self.deadline = Some(now + TIMEOUT);
            }
        }
        let d = display?;
        if self.conflict {
            return None;
        }
        if let Some(last) = self.last_probe {
            if now.duration_since(last) < PROBE {
                return self.next_action(d.id, now);
            }
            // At low frame rates every tick can be probe-due. Give one
            // pending action a turn between probes instead of starving input.
            if self.sent.is_none_or(|sent| sent < last)
                && let Some(action) = self.next_action(d.id, now)
            {
                return Some(action);
            }
        }
        self.last_probe = Some(now);
        Some(json!({"target":d.id,"challenge":self.challenge,"kind":"probe"}))
    }

    fn next_action(&mut self, target: i32, now: Instant) -> Option<Value> {
        self.owner.as_ref()?;
        let a = self.pop(now)?;
        let owner = self.owner.as_ref()?;
        let mut event = json!({"app":owner.app,"revision":owner.revision,"target":target,"challenge":self.challenge,
                "seq":self.seq,"kind":a.kind,"x":a.x,"y":a.y});
        if let Some(ms) = a.held_ms {
            event["held_ms"] = ms.into();
        }
        if a.kind == "scroll" {
            event["rows"] = ((a.y / ROW_STEP) as i32).clamp(-5, 5).into();
        }
        Some(event)
    }

    pub(crate) fn refresh_provider(&mut self, provider: Option<(u64, bool)>, now: Instant) {
        if self.provider != provider || provider.is_none() || self.expired(now) {
            self.reset();
        }
        self.provider = provider;
        self.deadline = provider.map(|_| now + TIMEOUT);
    }

    pub(crate) fn poll_provider(&mut self, generation: u64, blocked: bool, now: Instant) -> u64 {
        if self.provider.is_none_or(|(id, _)| id != generation) {
            return 0;
        }
        if self.expired(now) {
            self.cancel();
            return 0;
        }
        if blocked {
            // A provider can poll while preparing the next frame. Drop
            // pending input without forgetting the command already taken.
            self.clear_pending();
            return 0;
        }
        let Some(a) = self.pop(now) else {
            return 0;
        };
        // v1 has no hold action. Never downgrade one into a tap.
        if a.held_ms.is_some() {
            self.feedback = None;
            return 0;
        }
        let xy = |v: f32| (v * 65535.).round() as u64;
        match a.kind {
            "tap" => 1 | (xy(a.x) << 8) | (xy(a.y) << 24),
            "up" => 2,
            "down" => 3,
            "left" => 4,
            "right" => 5,
            "back" => 6,
            "accept" => 7,
            "tab_left" => 8,
            "tab_right" => 9,
            "scroll" => {
                let steps = (a.y.abs() / 0.085).round().clamp(1., 5.) as u64;
                (if a.y > 0. { 10 } else { 11 }) | (steps << 8)
            }
            _ => 0,
        }
    }

    fn pop(&mut self, now: Instant) -> Option<Action> {
        if self
            .sent
            .is_some_and(|sent| now.duration_since(sent) < Duration::from_millis(42))
        {
            return None;
        }
        while let Some((a, queued)) = self.queue.pop_front() {
            if now.duration_since(queued) > Duration::from_millis(350) {
                continue;
            }
            self.seq = self.seq.wrapping_add(1);
            self.sent = Some(now);
            self.scroll_pending = a.kind == "scroll" && self.owner.is_some();
            self.feedback = match a.kind {
                "tap" | "accept" => Some(Cue::Select),
                "back" => Some(Cue::Back),
                "up" | "down" | "left" | "right" | "tab_left" | "tab_right" | "scroll"
                | "adjust_left" | "adjust_right" => Some(Cue::Move),
                _ => None,
            };
            return Some(a);
        }
        None
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
