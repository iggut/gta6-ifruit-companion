//! The arrows below a PengVIn home with extra tiles are drawn by the
//! launcher. They are not widgets the title's normal touch hook can hit.
use pengvin_mod::phone::{PhoneState, PhoneTile};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Grid {
    active: bool,
    focus: crate::cues::HomeFocus,
    finger: Option<Finger>,
    pending: Option<Scroll>,
    returning: Option<Returning>,
}

// On 1.0.2.1 the title can show HOME | FREE while a closing list still
// swallows Cancel. Only a second, explicit handset Back on that same tile
// may wait here. Never retry an edge already sent to the game.
struct Returning {
    tile: (u32, i32),
    release: Instant,
    requested: bool,
}

fn home(state: PhoneState) -> bool {
    state.flags == PhoneState::HOME | PhoneState::FREE
        && state.open == 0
        && (0..16).contains(&state.slot)
        && state.selected != 0
}
struct Finger {
    x: f32,
    y: f32,
    arrow: bool,
    drag: bool,
}
struct Scroll {
    down: bool,
    until: Instant,
    // Read the home layout only for a requested scroll. A single swipe
    // exposes one new row, even when many rows are off screen.
    steps: Option<Vec<u32>>,
    ready: bool,
}

impl Grid {
    pub fn cancel(&mut self) {
        self.pending = None;
        self.finger = None;
        self.returning = None;
    }

    pub fn after_list(&mut self, state: PhoneState, now: Instant) {
        self.returning = home(state).then_some(Returning {
            tile: (state.selected, state.slot),
            release: now + Duration::from_millis(1200),
            requested: false,
        });
    }

    pub fn check_return(
        &mut self,
        state: PhoneState,
        now: Instant,
        interrupted: impl FnOnce() -> bool,
    ) {
        if let Some(r) = &self.returning
            && (!home(state)
                || r.tile != (state.selected, state.slot)
                || now > r.release + Duration::from_millis(150)
                || (now >= r.release && !r.requested)
                || interrupted())
        {
            self.returning = None;
        }
    }

    pub fn interrupt_return(&mut self) {
        self.returning = None;
    }

    pub fn manual_back(&mut self, scoped: bool) -> bool {
        self.pending = None;
        self.finger = None;
        if scoped && let Some(r) = &mut self.returning {
            r.requested = true;
            return true;
        }
        self.interrupt_return();
        false
    }

    pub fn take_back(&mut self, now: Instant) -> bool {
        if let Some(r) = &self.returning
            && r.requested
            && now >= r.release
        {
            let send = self.active && now <= r.release + Duration::from_millis(150);
            self.returning = None;
            return send;
        }
        false
    }
    // Return true to consume the contact instead of lifting over an icon.
    pub fn point(&mut self, x: f32, y: f32, down: bool) -> bool {
        if !self.active {
            return false;
        }
        let arrow = (0.421..=0.579).contains(&x) && (0.772..=0.821).contains(&y);
        let Some(finger) = self.finger.as_mut() else {
            if down {
                self.pending = None;
                self.finger = Some(Finger {
                    x,
                    y,
                    arrow,
                    drag: false,
                });
                return arrow;
            }
            return false;
        };
        let dy = y - finger.y;
        let dx = (x - finger.x).abs();
        let vertical = dy.abs() > 0.085 && dy.abs() > dx;
        finger.drag |= vertical && (0.30..0.825).contains(&finger.y);
        let handled = finger.drag || finger.arrow;
        if !down {
            let tap = finger.arrow && arrow && dx < 0.035 && dy.abs() < 0.025 && !finger.drag;
            if tap || (finger.drag && vertical) {
                self.pending = Some(Scroll {
                    down: if tap { finger.x > 0.5 } else { dy < 0.0 },
                    until: Instant::now() + Duration::from_millis(960),
                    steps: None,
                    ready: false,
                });
            }
            self.finger = None;
        }
        handled
    }

    pub fn focus_changed(&mut self, state: PhoneState) -> bool {
        self.focus.changed(self.active.then_some(state.selected))
    }

    pub fn tracks_focus(&self) -> bool {
        self.active
    }

    pub fn update(&mut self, state: PhoneState, tiles: impl FnOnce() -> Vec<PhoneTile>) {
        self.active = home(state);
        if !self.active {
            self.cancel();
            return;
        }
        let Some(scroll) = &mut self.pending else {
            return;
        };
        if Instant::now() >= scroll.until {
            self.pending = None;
            return;
        }
        let slot = state.slot as usize;
        if scroll.steps.is_none() {
            let tiles = tiles();
            scroll.steps = path(&tiles, slot, scroll.down);
        }
        let Some(steps) = &scroll.steps else {
            self.pending = None;
            return;
        };
        // Recheck the selected tile after every step. Never press again
        // against a stale selection or follow a physical change of column.
        scroll.ready = steps.last() == Some(&state.selected);
    }

    // Called only when the normal phone input queue is empty and the
    // previous key has been released. Nothing survives a change of owner.
    pub fn take(&mut self, now: Instant) -> Option<u8> {
        if self.take_back(now) {
            return Some(0x1b);
        }
        let scroll = self.pending.as_mut()?;
        if !scroll.ready {
            return None;
        }
        let steps = scroll.steps.as_mut()?;
        let key = if scroll.down { 0x28 } else { 0x26 };
        steps.pop()?;
        scroll.ready = false;
        if steps.is_empty() {
            self.pending = None;
        }
        Some(key)
    }
}

fn path(tiles: &[PhoneTile], slot: usize, down: bool) -> Option<Vec<u32>> {
    let home: Vec<_> = tiles.iter().filter(|t| t.folder == 0).collect();
    let first = home.iter().position(|t| t.flags & PhoneTile::SHOWN != 0)?;
    let visible = home[first..]
        .iter()
        .take_while(|t| t.flags & PhoneTile::SHOWN != 0)
        .count();
    if slot >= visible
        || visible > 16
        || !first.is_multiple_of(4)
        || home[first + visible..]
            .iter()
            .any(|t| t.flags & PhoneTile::SHOWN != 0)
        || (if down {
            first + visible == home.len()
        } else {
            first == 0
        })
    {
        return None;
    }
    let shown = &home[first..first + visible];
    let mut route: Vec<u32> = shown
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 4 == slot % 4 && (if down { *i >= slot } else { *i <= slot }))
        .map(|(_, tile)| tile.id)
        .collect();
    if down {
        route.reverse()
    }
    Some(route)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_return_waits_for_one_explicit_back_on_the_same_uninterrupted_tile() {
        let t = Instant::now();
        let state = PhoneState {
            flags: PhoneState::HOME | PhoneState::FREE,
            selected: 7,
            slot: 2,
            ..Default::default()
        };
        let arm = || {
            let mut g = Grid::default();
            g.update(state, Vec::new);
            g.after_list(state, t);
            g
        };
        let release = t + Duration::from_millis(1200);
        let mut g = arm();
        assert!(!g.take_back(release));
        assert!(!g.manual_back(false));
        assert!(!g.manual_back(true));
        let mut g = arm();
        assert!(g.manual_back(true));
        assert!(g.manual_back(true));
        assert!(!g.take_back(t + Duration::from_millis(970)));
        g.check_return(state, release, || false);
        assert!(g.take_back(release));
        assert!(!g.take_back(release));
        for s in [
            PhoneState::default(),
            PhoneState { slot: 3, ..state },
            PhoneState {
                selected: 8,
                ..state
            },
            PhoneState { open: 8, ..state },
            PhoneState {
                flags: PhoneState::HOME,
                ..state
            },
        ] {
            let mut g = arm();
            assert!(g.manual_back(true));
            g.check_return(s, t, || false);
            g.check_return(state, release, || false);
            assert!(!g.take_back(release));
        }
        let mut g = arm();
        assert!(g.manual_back(true));
        g.check_return(state, t, || true);
        assert!(!g.take_back(release));
        let mut g = arm();
        assert!(g.manual_back(true));
        assert!(!g.take_back(release + Duration::from_secs(1)));
    }
    fn tiles(first: usize) -> Vec<PhoneTile> {
        (0..17)
            .map(|i| PhoneTile {
                id: 1 + i as u32,
                flags: if (first..first + 16).contains(&i) {
                    PhoneTile::SHOWN
                } else {
                    0
                },
                ..Default::default()
            })
            .collect()
    }
    fn at(slot: i32) -> PhoneState {
        PhoneState {
            flags: PhoneState::FREE | PhoneState::HOME,
            slot,
            selected: slot as u32 + 1,
            ..Default::default()
        }
    }
    #[test]
    fn drag_advances_only_through_the_expected_column_to_one_new_row() {
        let mut grid = Grid::default();
        grid.update(at(0), || panic!());
        assert!(!grid.point(0.3, 0.72, true));
        assert!(grid.point(0.3, 0.51, true));
        assert!(grid.point(0.3, 0.43, false));
        for slot in [0, 4, 8, 12] {
            grid.update(at(slot), || tiles(0));
            assert_eq!(grid.take(Instant::now()), Some(0x28));
            grid.update(at(slot), || panic!());
            assert_eq!(grid.take(Instant::now()), None);
        }
        assert!(grid.pending.is_none());
        assert_eq!(path(&tiles(4), 12, false).unwrap(), [5, 9, 13, 17]);
        assert_eq!(path(&tiles(4), 12, true), None);
        assert_eq!(path(&tiles(0), 0, false), None);
    }
    #[test]
    fn ordinary_taps_pass_and_loss_of_home_cancels_an_arrow() {
        let mut grid = Grid::default();
        grid.update(at(12), || panic!());
        for down in [true, false] {
            assert!(!grid.point(0.4, 0.42, down))
        }
        for down in [true, false] {
            assert!(grid.point(0.53, 0.80, down))
        }
        grid.update(at(12), || tiles(0));
        grid.update(
            PhoneState {
                open: 123,
                ..at(12)
            },
            || panic!(),
        );
        assert_eq!(grid.take(Instant::now()), None);
        assert!(!grid.point(0.53, 0.8, true));
        grid.update(at(12), || panic!());
        assert!(grid.point(0.53, 0.8, true));
        grid.cancel();
        assert!(!grid.point(0.53, 0.8, false));
        assert_eq!(grid.take(Instant::now()), None);
    }
}
