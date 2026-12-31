//! An on-demand driving sketch from gameplay queries. No textures, files or
//! renderer access. Only the title thread can advance one bounded job.
use super::{Native, Point, valid};
use std::time::{Duration, Instant};

const HEIGHT: u64 = 0x12754704d63db404;
const ON_ROAD: u64 = 0x03ac94f6eda40b54;
const SIDE: usize = 32;
const COUNT: usize = SIDE * SIDE;
pub(super) const STEP: usize = 4;
const WIDTH: f32 = (STEP * SIDE) as f32;
type Key = [i16; 2];

fn near([x, y]: Key, p: Point) -> bool {
    (x as f32 - (p.0 / WIDTH).floor()).abs() <= 2. && (y as f32 - (p.1 / WIDTH).floor()).abs() <= 2.
}

struct Job {
    key: Key,
    bits: [u8; COUNT / 4],
    cursor: usize,
    requested: Instant,
}

#[derive(Default)]
pub(super) struct Roads {
    job: Option<Job>,
    unavailable: bool,
}

impl Roads {
    pub(super) fn request(&mut self, key: Key, p: Point, now: Instant) -> Option<String> {
        if self.unavailable || !near(key, p) {
            return None;
        }
        if let Some(job) = &mut self.job {
            if job.key == key {
                job.requested = now;
                if job.cursor == COUNT {
                    let result = job
                        .bits
                        .iter()
                        .map(|&n| b"0123456789abcdef"[n as usize] as char)
                        .collect();
                    self.job = None;
                    return Some(result);
                }
                return None;
            }
            if job.cursor < COUNT && now.saturating_duration_since(job.requested) < super::DISPLAY {
                return None;
            }
        }
        self.job = Some(Job {
            key,
            bits: [0; COUNT / 4],
            cursor: 0,
            requested: now,
        });
        None
    }

    pub(super) fn tick(&mut self, p: Point, now: Instant, invoke: &Native<'_>) {
        let Some(job) = &mut self.job else { return };
        if !near(job.key, p) || now.saturating_duration_since(job.requested) >= super::DISPLAY {
            self.job = None;
            return;
        }
        let start = Instant::now();
        for _ in 0..64 {
            if job.cursor >= COUNT || start.elapsed() >= Duration::from_micros(200) {
                break;
            }
            let i = job.cursor;
            let x = job.key[0] as f32 * WIDTH + ((i % SIDE) as f32 + 0.5) * STEP as f32;
            let y = job.key[1] as f32 * WIDTH + ((i / SIDE) as f32 + 0.5) * STEP as f32;
            if valid((x, y)) {
                let Some(road) = sample(x, y, invoke) else {
                    // Leave an unsupported tile incomplete until the next standby session.
                    self.unavailable = true;
                    self.job = None;
                    break;
                };
                if road {
                    job.bits[i / 4] |= 1 << (i % 4);
                }
            }
            job.cursor += 1;
        }
    }
}

fn sample(x: f32, y: f32, invoke: &Native<'_>) -> Option<bool> {
    let (x, y) = (u64::from(x.to_bits()), u64::from(y.to_bits()));
    let z = invoke(HEIGHT, &[x, y])?[0] as u32;
    if !f32::from_bits(z).is_finite() {
        return None;
    }
    Some(invoke(ON_ROAD, &[x | (y << 32), z.into()])?[0] & 1 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn road_survey_is_bounded_and_oriented_from_the_southwest() {
        let mut roads = Roads::default();
        let now = Instant::now();
        let p = (-20., 50.);
        let key = [-1, 0];
        let calls = Cell::new(0);
        let invoke = |hash, args: &[u64]| {
            assert_eq!(args.len(), 2);
            if hash == HEIGHT {
                return Some([12f32.to_bits().into(), 0]);
            }
            assert_eq!(hash, ON_ROAD);
            assert_eq!(args[1], u64::from(12f32.to_bits()));
            let x = f32::from_bits(args[0] as u32);
            let y = f32::from_bits((args[0] >> 32) as u32);
            calls.set(calls.get() + 1);
            Some([u64::from(x == -126. || y == 126.), 0])
        };
        assert!(roads.request([2, 0], p, now).is_none());
        roads.tick(p, now, &invoke);
        assert_eq!(calls.get(), 0);
        assert!(roads.request(key, p, now).is_none());
        for _ in 0..COUNT {
            let before = calls.get();
            roads.tick(p, now, &invoke);
            assert!(calls.get() - before <= 64);
            if let Some(tile) = roads.request(key, p, now) {
                assert_eq!(calls.get(), COUNT);
                assert_eq!(tile, "10000000".repeat(31) + "ffffffff");
                return;
            }
        }
        panic!("incomplete");
    }

    #[test]
    fn expired_moved_or_missing_queries_never_publish_a_partial_tile() {
        let now = Instant::now();
        let mut roads = Roads::default();
        for (p, time) in [((0., 0.), now + super::super::DISPLAY), ((900., 0.), now)] {
            roads.request([0, 0], (0., 0.), now);
            roads.tick(p, time, &|_, _| panic!("stale"));
            assert!(roads.job.is_none());
        }
        roads.request([0, 0], (0., 0.), now);
        roads.tick((0., 0.), now, &|_, _| None);
        assert!(roads.request([0, 0], (0., 0.), now).is_none());
        assert!(roads.unavailable);
    }
}
