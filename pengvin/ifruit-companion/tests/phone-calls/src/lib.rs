//! Opt-in fictional phone call and optional message cue for an isolated test profile.
use pengvin_mod::calls::{
    CALL_ANSWERED, CALL_DECLINED, CALL_HUNG_UP, CALL_MISSED, CALL_OVER, CALL_REFUSED, CALL_RINGS,
    Call, CallDesc, Caller,
};
use pengvin_mod::phone::PhoneState;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const AFTER_STOW: Duration = Duration::from_secs(7);
const MESSAGE_AFTER_STOW: Duration = Duration::from_millis(2500);
const AFTER_RING: Duration = Duration::from_secs(10);

enum Position {
    Home,
    Stowed,
    Other,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Waiting,
    Opened,
    Stowed(Instant),
    Spent,
}

impl Phase {
    fn due(&mut self, position: Option<Position>, now: Instant) -> bool {
        use Phase::*;
        *self = match (*self, position) {
            (Spent, _) => Spent,
            (_, None) => Waiting,
            (_, Some(Position::Home)) => Opened,
            (Waiting, _) => Waiting,
            (_, Some(Position::Other)) => Opened,
            (Opened, Some(Position::Stowed)) => Stowed(now),
            (Stowed(t), Some(Position::Stowed)) if now.duration_since(t) >= AFTER_STOW => {
                *self = Spent;
                return true;
            }
            (phase, _) => phase,
        };
        false
    }
}

// PengVIn retains this callback until the title closes. It keeps no Host or mod reference.
struct Observer(mpsc::Sender<(u32, u32, Instant)>);

impl Caller for Observer {
    fn news(&self, id: u32, news: u32) {
        let _ = self.0.send((id, news, Instant::now()));
    }
}

#[derive(Default)]
struct CallState {
    id: Option<u32>,
    ringing: Option<Instant>,
    count: u32,
}

impl CallState {
    fn observe(&mut self, id: u32, event: u32, at: Instant) -> Option<&'static str> {
        if self.id != Some(id) {
            return None;
        }
        let label = match event {
            CALL_RINGS => {
                if self.count == 0 {
                    self.ringing = Some(at);
                }
                "RINGS"
            }
            CALL_ANSWERED => "ANSWERED",
            CALL_HUNG_UP => "HUNG_UP",
            CALL_DECLINED => "DECLINED",
            CALL_MISSED => "MISSED",
            CALL_OVER => "OVER",
            CALL_REFUSED => "REFUSED",
            _ => return None,
        };
        if !matches!(event, CALL_RINGS | CALL_ANSWERED) {
            self.id = None;
        }
        self.count += 1;
        Some(label)
    }

    fn end_due(&mut self, now: Instant) -> Option<u32> {
        let id = self.id?;
        if now.duration_since(self.ringing?) < AFTER_RING {
            return None;
        }
        self.ringing = None;
        Some(id)
    }
}

struct Run {
    phase: Phase,
    message_pending: bool,
    call: CallState,
    events: mpsc::Receiver<(u32, u32, Instant)>,
}

impl Run {
    // Observe the current stow without advancing or resetting the call timer.
    fn take_message(&mut self, now: Instant) -> bool {
        if self.message_pending
            && let Phase::Stowed(at) = self.phase
            && now.duration_since(at) >= MESSAGE_AFTER_STOW
        {
            self.message_pending = false;
            return true;
        }
        false
    }
}

struct Fixture {
    host: Host,
    dial: bool,
    ped: u64,
    active: u64,
    state: u64,
    task: u64,
    origin: Instant,
    tx: mpsc::Sender<(u32, u32, Instant)>,
    run: Mutex<Run>,
}

impl Fixture {
    fn position(&self) -> Option<Position> {
        let phone = self.host.phone().state();
        let natives = self.host.natives();
        // SAFETY: tick runs on the script thread. Ped handles occupy two cells.
        let out = unsafe {
            let ped = natives.call::<2>(self.ped, &[])?;
            let active = natives.call::<1>(self.active, &ped)?[0] as u8 != 0;
            let state = natives.call::<1>(self.state, &ped)?[0] as u32 as i32;
            let task = natives.call::<1>(self.task, &[ped[0], ped[1], 0])?[0] as u8 != 0;
            active || state >= 0 || task
        };
        let grid = PhoneState::HOME | PhoneState::FREE;
        Some(if out && phone.open == 0 && phone.flags & grid == grid {
            Position::Home
        } else if !out && phone.open == 0 && phone.flags & PhoneState::FREE == 0 {
            Position::Stowed
        } else {
            Position::Other
        })
    }

    fn log(&self, at: Instant, label: &str, id: u32, count: u32) {
        let ms = at.duration_since(self.origin).as_millis();
        self.host.log(
            LogLevel::Info,
            &format!("ms={ms} id={id} {label} count={count}"),
        );
    }
}

impl NativeMod for Fixture {
    fn init(host: Host) -> Result<Self, String> {
        if std::env::var_os("IFRUIT_TEST_NATIVE_CALL").as_deref() != Some("1".as_ref()) {
            return Err("requires IFRUIT_TEST_NATIVE_CALL=1".into());
        }
        let n = host.natives();
        let ped = n.resolve("PLAYER::PLAYER_PED_ID").ok_or("missing player")?;
        let active = n
            .resolve("MOBILE::_IS_PED_MOBILE_PHONE_ACTIVE")
            .ok_or("missing phone activity")?;
        let state = n
            .resolve("MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED")
            .ok_or("missing phone state")?;
        let task = n
            .resolve("PED::IS_PED_RUNNING_MOBILE_PHONE_TASK")
            .ok_or("missing phone task")?;
        if !host.phone().prepare() {
            return Err("phone unavailable".into());
        }
        let (tx, events) = mpsc::channel();
        Ok(Self {
            host,
            dial: std::env::var_os("IFRUIT_TEST_NATIVE_DIAL").as_deref() == Some("1".as_ref()),
            ped,
            active,
            state,
            task,
            origin: Instant::now(),
            tx,
            run: Mutex::new(Run {
                phase: Phase::Waiting,
                message_pending: std::env::var_os("IFRUIT_TEST_NATIVE_MESSAGE").as_deref()
                    == Some("1".as_ref()),
                call: CallState::default(),
                events,
            }),
        })
    }

    fn tick(&self, _: u32, _: f64, player_ready: bool) {
        let Ok(mut run) = self.run.lock() else { return };
        let now = Instant::now();
        if run.phase != Phase::Spent {
            let previous = run.phase;
            let position = if player_ready { self.position() } else { None };
            if run.phase.due(position, now) {
                // RINGS alone does not distinguish a ring from a dial.
                let call = Call {
                    name: "Harbor Test",
                    flags: if self.dial { CallDesc::DIALS } else { 0 },
                    ..Default::default()
                };
                run.call.id = self
                    .host
                    .calls()
                    .start(&call, Arc::new(Observer(self.tx.clone())));
                match run.call.id {
                    Some(id) if self.dial => self.log(now, "START DIALS=1", id, 1),
                    Some(id) => self.log(now, "START DIALS=0", id, 1),
                    None => self.log(now, "START_REFUSED", 0, 1),
                }
            } else if run.phase != previous {
                match run.phase {
                    Phase::Opened => self.log(now, "OPEN", 0, 1),
                    Phase::Stowed(_) => self.log(now, "STOW", 0, 1),
                    _ => {}
                }
            }
            if run.take_message(now) {
                let accepted =
                    self.host
                        .events()
                        .emit("ifruit:sound_v1", r#"{"cue":"message"}"#, 0);
                self.log(now, "MESSAGE_EVENT", 0, u32::from(accepted));
            }
        }
        while let Ok((id, event, at)) = run.events.try_recv() {
            if let Some(label) = run.call.observe(id, event, at) {
                self.log(at, label, id, run.call.count);
            }
        }
        if let Some(id) = run.call.end_due(now) {
            let accepted = self.host.calls().end(id);
            self.log(now, "END_REQUEST", id, u32::from(accepted));
        }
    }
}

declare_mod!(Fixture);

#[cfg(test)]
mod tests;
