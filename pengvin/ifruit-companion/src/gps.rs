//! Read-only minimap guidance for retail 1.0.2.1. Slot offsets and instruction
//! fields documented by garuspl's GPS HUD (PengVIn catalog, gps-hud/src/lib.rs).
//! All title reads use the host's guarded copy. No raw points leave this module.
use super::{base_addr, host, ptr_ok, u32_at, u64_at};
use crate::server::handset::Road;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Match {
    player: [u64; 2],
    goal: Point,
    end: Point,
    at: Instant,
}

// Map and dashboard sample the same title on different ticks. Retain only
// the endpoint identity. Always read the current route and instructions.
static LAST: Mutex<Option<Match>> = Mutex::new(None);

pub(super) fn reset() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

impl Match {
    fn previous(self, player: [u64; 2], goal: Point, now: Instant) -> Option<Point> {
        (self.player == player
            && self.goal == goal
            && now.saturating_duration_since(self.at) < Duration::from_millis(1500))
        .then_some(self.end)
    }
}

type Point = (f32, f32);
const MANAGER: u64 = 0x7bc7e88;
const STRIDE: u64 = 0x2fb90;
const MAX_POINTS: usize = (0x2f990 - 0xa0) / 16;
const SNAP: f32 = 32.0;

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn word(b: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(b[offset..offset + 4].try_into().unwrap())
}

fn point(b: &[u8]) -> Point {
    (f32::from_bits(word(b, 0)), f32::from_bits(word(b, 4)))
}

fn maneuver(code: u32, side: u32) -> Option<&'static str> {
    Some(match (code, side) {
        (2 | 4 | 5, 2) => "left",
        (2 | 4 | 5, 1) => "right",
        (3, 2) => "keep_left",
        (3, 1) => "keep_right",
        (6, 1 | 2) => "u_turn",
        _ => return None,
    })
}

// Project the vehicle onto the line. Distances are accumulated in driving order,
// even when the title stores the destination at index zero.
#[cfg(test)]
fn guidance(points: &[u8], instructions: &[u8], here: Point, goal: Point) -> Option<Road> {
    project(points, instructions, here, goal, None)
}

fn project(
    points: &[u8],
    instructions: &[u8],
    here: Point,
    goal: Point,
    prior: Option<Point>,
) -> Option<Road> {
    let n = points.len() / 16;
    if !(2..=MAX_POINTS).contains(&n)
        || !points.len().is_multiple_of(16)
        || !instructions.len().is_multiple_of(16)
        || instructions.len() > 64 * 16
    {
        return None;
    }
    let at = |i: usize| point(&points[i * 16..]);
    let reversed = distance(at(0), goal) < distance(at(n - 1), goal);
    let index = |i: usize| if reversed { n - 1 - i } else { i };
    let direct = distance(here, goal);
    let end = at(index(n - 1));
    let radius = match_radius(direct, end, prior);
    if !direct.is_finite() || direct < 5.0 || distance(end, goal) > radius {
        return None;
    }
    let mut along = vec![0.0f32; n];
    let mut closest = f32::INFINITY;
    let mut progress = 0.0;
    let mut total = 0.0;
    let mut a = at(index(0));
    for i in 1..n {
        let b = at(index(i));
        let len = distance(a, b);
        if !len.is_finite() || len > 500.0 {
            return None;
        }
        if len > 0.001 {
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            let t = (((here.0 - a.0) * dx + (here.1 - a.1) * dy) / (len * len)).clamp(0.0, 1.0);
            let gap = distance(here, (a.0 + dx * t, a.1 + dy * t));
            if gap < closest {
                closest = gap;
                progress = total + t * len;
            }
            total += len;
        }
        along[index(i)] = total;
        a = b;
    }
    let remaining = total - progress;
    if closest > SNAP
        || !(5.0..100000.).contains(&remaining)
        || remaining + closest + radius + 1.0 < direct
    {
        return None;
    }
    let mut turn = None;
    let mut next = None;
    for record in instructions.as_chunks::<16>().0 {
        if word(record, 4) != 2 {
            continue;
        }
        let code = word(record, 8);
        if code == 0 || code == 7 {
            continue;
        }
        // A later known maneuver is not the next turn if the title put an
        // unsupported junction ahead of it. Keep distance only in that case.
        let action = maneuver(code, word(record, 12));
        let pos = *along.get(word(record, 0) as usize)?;
        let ahead = pos - progress;
        if ahead < 0.0 {
            continue;
        }
        if turn.is_none_or(|(_, d)| ahead < d) {
            next = turn;
            turn = Some((action, ahead));
        } else if turn.is_some_and(|(_, d)| ahead > d) && next.is_none_or(|(_, d)| ahead < d) {
            next = Some((action, ahead));
        }
    }
    let turn = turn.and_then(|(action, d)| Some((action?, d)));
    let then = next.and_then(|(action, d)| Some((action?, d - turn?.1)));
    Some(Road {
        remaining,
        turn,
        then,
    })
}

fn endpoint(first: Point, last: Point, goal: Point) -> Point {
    if distance(first, goal) < distance(last, goal) {
        first
    } else {
        last
    }
}

fn match_radius(direct: f32, end: Point, prior: Option<Point>) -> f32 {
    // The Food route ends 12 m from the pin. Keep a small snapped gap
    // only for the exact endpoint already validated on this approach.
    let radius = pin_radius(direct);
    if prior == Some(end) {
        radius.max(15.)
    } else {
        radius
    }
}

fn pin_radius(direct: f32) -> f32 {
    // Road endpoints can be snapped to a nearby street. A pin close to the
    // player needs a tighter bound to avoid accepting a previous destination.
    (direct * 0.15).clamp(8.0, 75.0)
}

fn read(at: u64, len: usize) -> Option<Vec<u8>> {
    if !ptr_ok(at) || len > MAX_POINTS * 16 || !ptr_ok(at.checked_add(len as u64)?) {
        return None;
    }
    let mut buf = vec![0; len];
    host()?.memory().read(at as usize, &mut buf).then_some(buf)
}

fn instruction_table(slot: u64) -> Option<Vec<u8>> {
    let header = read(slot + 0x80, 16)?;
    let count = word(&header, 4);
    let cap = word(&header, 0);
    if count > cap || cap > 64 {
        return None;
    }
    if count == 0 {
        return Some(Vec::new());
    }
    let data = u64::from_le_bytes(header[8..].try_into().unwrap());
    let items = read(data, count as usize * 16)?;
    (header == read(slot + 0x80, 16)?).then_some(items)
}

pub(super) fn read_route(
    player: [u64; 2],
    here: Point,
    goal: Point,
    line: Option<&mut Vec<[i32; 2]>>,
) -> Option<Road> {
    let now = Instant::now();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let prior = last.take().and_then(|m| m.previous(player, goal, now));
    let (road, end) = read_current(here, goal, line, prior)?;
    *last = Some(Match {
        player,
        goal,
        end,
        at: now,
    });
    Some(road)
}

fn read_current(
    here: Point,
    goal: Point,
    line: Option<&mut Vec<[i32; 2]>>,
    prior: Option<Point>,
) -> Option<(Road, Point)> {
    // The Windows plugin validates the title image before installing the host.
    #[cfg(not(windows))]
    if host()?.title_timestamp() != 0x6af783d4 {
        return None;
    }
    let base = base_addr() as u64;
    if !ptr_ok(base) {
        return None;
    }
    let manager = u64_at(base + MANAGER);
    if !ptr_ok(manager) {
        return None;
    }
    let slots = u64_at(manager + 0x30);
    if !ptr_ok(slots) {
        return None;
    }
    let mut best = None;
    let direct = distance(here, goal);
    let mut limit = f32::INFINITY;
    for i in 0..8 {
        let slot = slots + STRIDE * i;
        let n = u32_at(slot + 0x10) as usize;
        if !(2..=MAX_POINTS).contains(&n) {
            continue;
        }
        let ends = |idx: usize| read(slot + 0xa0 + 16 * idx as u64, 16).map(|b| point(&b));
        let (Some(a), Some(b)) = (ends(0), ends(n - 1)) else {
            continue;
        };
        let end = endpoint(a, b, goal);
        let error = distance(end, goal);
        if error <= match_radius(direct, end, prior) && error < limit {
            best = Some((slot, n, end));
            limit = error;
        }
    }
    let (slot, n, end) = best?;
    let points = read(slot + 0xa0, n * 16)?;
    let instructions = instruction_table(slot)?;
    // Reject a reroute racing the copy. Never retain a slot pointer between ticks.
    if u32_at(slot + 0x10) as usize != n
        || u64_at(manager + 0x30) != slots
        || u64_at(base + MANAGER) != manager
        || read(slot + 0xa0, n * 16)? != points
        || instruction_table(slot)? != instructions
    {
        return None;
    }
    let first = point(&points);
    let last = point(&points[(n - 1) * 16..]);
    if end != endpoint(first, last, goal) {
        return None;
    }
    let road = project(&points, &instructions, here, goal, prior)?;
    if let Some(path) = line {
        let mut ordered: Vec<_> = points
            .as_chunks::<16>()
            .0
            .iter()
            .map(|p| point(p))
            .collect();
        if distance(ordered[0], goal) < distance(ordered[n - 1], goal) {
            ordered.reverse();
        }
        let start = ordered
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| distance(**a, here).total_cmp(&distance(**b, here)))?
            .0;
        let remaining = &ordered[start..];
        let step = remaining.len().div_ceil(120);
        path.extend(
            remaining
                .iter()
                .step_by(step)
                .chain(remaining.last())
                .map(|p| [(p.0 - here.0).round() as i32, (p.1 - here.1).round() as i32]),
        );
        path.dedup();
    }
    Some((road, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(vertices: &[Point]) -> Vec<u8> {
        vertices
            .iter()
            .flat_map(|&(x, y)| [x, y, 0., 0.])
            .flat_map(f32::to_le_bytes)
            .collect()
    }
    fn step(idx: u32, code: u32, side: u32) -> Vec<u8> {
        [idx, 2, code, side]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
    }
    #[test]
    fn follows_both_orders_and_retires_passed_turns() {
        let mut p = [(0., 0.), (100., 0.), (100., 100.), (200., 100.)];
        let end = p[3];
        let a = guidance(
            &path(&p),
            &[step(2, 3, 1), step(1, 2, 2)].concat(),
            (20., 4.),
            end,
        )
        .unwrap();
        assert_eq!(a.remaining, 280.);
        assert_eq!(a.turn, Some(("left", 80.)));
        assert_eq!(a.then, Some(("keep_right", 100.)));
        let unclear_second = guidance(
            &path(&p),
            &[step(3, 3, 1), step(1, 2, 2), step(2, 99, 1)].concat(),
            (20., 4.),
            end,
        )
        .unwrap();
        assert!(unclear_second.then.is_none());
        let uncertain = guidance(
            &path(&p),
            &[step(2, 3, 1), step(1, 99, 1)].concat(),
            (20., 4.),
            end,
        )
        .unwrap();
        assert!(uncertain.turn.is_none() && uncertain.then.is_none());
        p.reverse();
        let b = guidance(
            &path(&p),
            &[step(2, 2, 2), step(1, 3, 1)].concat(),
            (100., 20.),
            end,
        )
        .unwrap();
        assert_eq!(b.remaining, 180.);
        assert!(b.then.is_none());
        assert_eq!(b.turn, Some(("keep_right", 80.)));
        assert_eq!(
            guidance(&path(&p), &step(1, 6, 1), (100., 20.), end)
                .unwrap()
                .turn,
            Some(("u_turn", 80.))
        );
        for cmd in [step(1, 7, 2), step(1, 0, 1), step(1, 42, 1), step(1, 2, 4)] {
            assert!(
                guidance(&path(&p), &cmd, (100., 20.), end)
                    .unwrap()
                    .turn
                    .is_none()
            );
        }
    }
    #[test]
    fn road_end_is_not_the_pin_when_the_dotted_leg_is_long() {
        // Synthetic straight road with final gaps from the PengVIn truck test.
        let here = (0., 0.);
        let road = path(&[here, (250., 0.), (475., 0.)]);
        let guide = |gap: f32| guidance(&road, &step(1, 2, 1), here, (475. + gap, 0.));
        let nearby = guide(62.).unwrap();
        assert_eq!(nearby.remaining, 475.);
        assert_eq!(nearby.turn, Some(("right", 250.)));
        assert!(guide(75.).is_some());
        for gap in [75.1, 99.3, 107.6] {
            assert!(guide(gap).is_none());
        }
        // The upper bound must not override tighter matches on a short route.
        let short = path(&[here, (84., 0.)]);
        assert!(guidance(&short, &[], here, (100., 0.)).is_none());
        assert!(guidance(&short, &[], here, (98., 0.)).is_some());
    }

    #[test]
    fn final_right_survives_only_for_the_same_recent_snapped_endpoint() {
        let now = Instant::now();
        let player = [77, 8];
        let end = (100., -39.);
        let goal = (88., -39.);
        let points = path(&[(0., 0.), (100., 0.), end]);
        let turn = step(1, 2, 1);
        let start = (0., 0.);
        assert!(guidance(&points, &turn, start, goal).is_some());
        let seen = Match {
            player,
            goal,
            end,
            at: now,
        };
        let prior = seen.previous(player, goal, now + Duration::from_millis(450));
        let here = (70., 0.);
        assert!(guidance(&points, &turn, here, goal).is_none());
        let road = project(&points, &turn, here, goal, prior).unwrap();
        assert_eq!(road.turn, Some(("right", 30.)));
        assert_eq!(road.remaining, 69.);
        assert_eq!(project(&points, &[], here, goal, prior).unwrap().turn, None);
        assert!(project(&points, &turn, here, goal, Some((101., -39.))).is_none());
        assert!(project(&points, &turn, (70., 50.), goal, prior).is_none());
        assert!(seen.previous([78, 8], goal, now).is_none());
        assert!(seen.previous(player, (89., -39.), now).is_none());
        assert!(
            seen.previous(player, goal, now + Duration::from_millis(1500))
                .is_none()
        );
        assert!(project(&points, &turn, here, (84., -39.), prior).is_none());
    }

    #[test]
    fn rejects_bad_or_superseded_routes() {
        let p = path(&[(0., 0.), (100., 0.), (100., 0.), (100., 100.)]);
        let here = (0., 0.);
        let end = (100., 100.);
        assert_eq!(guidance(&p, &[], here, end).unwrap().remaining, 200.);
        assert!(guidance(&p, &[], here, (30., 90.)).is_none());
        assert!(guidance(&p, &[], (-40., 0.), end).is_none());
        assert!(guidance(&p, &step(5, 2, 1), here, end).is_none());
        assert!(guidance(&p[1..], &[], here, end).is_none());
        assert!(guidance(&p, &[1; 15], here, end).is_none());
        assert!(guidance(&path(&[here, (f32::NAN, 0.), end]), &[], here, end).is_none());
        assert!(guidance(&path(&[here, (999., 0.), end]), &[], here, end).is_none());
    }
}
