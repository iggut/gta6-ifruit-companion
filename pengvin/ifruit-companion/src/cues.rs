//! One-shot handset effects. No recorded audio, message text, filenames or
//! persistent sound state ever enter the transport.
use super::Bridge;
use serde::Serialize;
use std::sync::{Mutex, atomic::Ordering};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(windows, allow(dead_code))]
pub(crate) enum Cue {
    Move,
    Select,
    Back,
    Message,
    Ring,
    End,
    Ringback,
    Pickup,
    Hangup,
}

impl Cue {
    // Reserve standby for incoming alerts. Dialling out never announces
    // another caller, even if the game uses the same call state for both.
    fn live_only(self) -> bool {
        !matches!(self, Self::Message | Self::Ring | Self::End)
    }

    #[cfg(unix)]
    pub(crate) fn from_mod(body: &str) -> Option<Self> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Event<'a> {
            cue: &'a str,
        }
        match serde_json::from_str::<Event>(body).ok()?.cue {
            "message" => Some(Self::Message),
            "ring" => Some(Self::Ring),
            "end" => Some(Self::End),
            "ringback" => Some(Self::Ringback),
            "pickup" => Some(Self::Pickup),
            "hangup" => Some(Self::Hangup),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Sound {
    id: u32,
    cue: Cue,
    at: Instant,
    stop_ring: bool,
}

impl Sound {
    pub(crate) fn message(self, now: Instant) -> Option<String> {
        let ttl = if self.cue.live_only() { 180 } else { 650 };
        if now.saturating_duration_since(self.at) > Duration::from_millis(ttl) {
            return None;
        }
        let msg = if self.stop_ring {
            serde_json::json!({"t":"phone_ring_stop","id":self.id})
        } else {
            serde_json::json!({"t":"phone_sound","cue":self.cue,"id":self.id})
        };
        Some(msg.to_string())
    }
}

#[derive(Default)]
struct Recent {
    seq: u32,
    navigation: Option<(Cue, Instant)>,
    message: Option<(Cue, Instant)>,
    ring: Option<(Cue, Instant)>,
    // App and local sound number stay in the host. The handset only
    // receives the ID of the exact ring it can stop.
    ringing: Option<((String, u32), u32)>,
    end: Option<(Cue, Instant)>,
    ringback: Option<(Cue, Instant)>,
    pickup: Option<(Cue, Instant)>,
    hangup: Option<(Cue, Instant)>,
}

pub(crate) struct Sounds {
    events: broadcast::Sender<Sound>,
    recent: Mutex<Recent>,
    #[cfg(unix)]
    message_focus: std::sync::atomic::AtomicBool,
}

impl Default for Sounds {
    fn default() -> Self {
        // Android remembers recent IDs across reconnects. Start a new game
        // away from the last session's sequence even when the app stays up.
        let seq = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u32;
        Self {
            events: broadcast::channel(16).0,
            #[cfg(unix)]
            message_focus: false.into(),
            recent: Mutex::new(Recent {
                seq,
                ..Recent::default()
            }),
        }
    }
}

impl Sounds {
    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Sound> {
        self.events.subscribe()
    }

    // A native cue and a successful control can describe the same sound.
    // A slow client may miss a click. Never stall the game for audio.
    fn emit(&self, cue: Cue, now: Instant) {
        self.play(cue, now, None);
    }

    fn play(&self, cue: Cue, now: Instant, owner: Option<(String, u32)>) {
        if self.events.receiver_count() == 0 {
            return;
        }
        let Ok(mut state) = self.recent.try_lock() else {
            return;
        };
        // The same alert can arrive from the title and a mod on opposite
        // sides of another alert, e.g. a text arriving mid-ring.
        let (last, cooldown) = match cue {
            Cue::Move | Cue::Select | Cue::Back => (&mut state.navigation, 65),
            Cue::Message => (&mut state.message, 280),
            Cue::Ring => (&mut state.ring, 280),
            Cue::End => (&mut state.end, 280),
            Cue::Ringback => (&mut state.ringback, 280),
            Cue::Pickup => (&mut state.pickup, 280),
            Cue::Hangup => (&mut state.hangup, 280),
        };
        if last.is_some_and(|(prior, at)| {
            prior == cue && now.saturating_duration_since(at) < Duration::from_millis(cooldown)
        }) {
            return;
        }
        *last = Some((cue, now));
        state.seq = state.seq % i32::MAX as u32 + 1;
        if matches!(cue, Cue::Ring | Cue::End) {
            state.ringing = owner.map(|key| (key, state.seq));
        }
        let _ = self.events.send(Sound {
            cue,
            id: state.seq,
            at: now,
            stop_ring: false,
        });
    }

    #[cfg(unix)]
    fn stop_ring(&self, owner: (String, u32), now: Instant) {
        let Ok(mut state) = self.recent.try_lock() else {
            return;
        };
        let Some((key, id)) = &state.ringing else {
            return;
        };
        if key != &owner {
            return;
        }
        let id = *id;
        state.ringing = None;
        // Don't turn an old scripted hangup into a new network event.
        if state
            .ring
            .is_some_and(|(_, at)| now.saturating_duration_since(at) <= Duration::from_millis(650))
        {
            let _ = self.events.send(Sound {
                id,
                cue: Cue::Ring,
                at: now,
                stop_ring: true,
            });
        }
    }
}

impl Bridge {
    #[cfg(unix)]
    pub(crate) fn mod_ring(&self, body: &str) {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Ring<'a> {
            app: &'a str,
            id: std::num::NonZeroU32,
            playing: bool,
        }
        if !body.trim_start().starts_with('{') || self.stopping.load(Ordering::Relaxed) {
            return;
        }
        let Ok(ring) = serde_json::from_str::<Ring>(body) else {
            return;
        };
        if ring.app.is_empty()
            || ring.app.len() > 24
            || !ring
                .app
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return;
        }
        let owner = (ring.app.to_owned(), ring.id.get());
        if !ring.playing {
            self.sounds.stop_ring(owner, Instant::now());
        } else if self.window_focused.load(Ordering::Relaxed) {
            self.sounds.play(Cue::Ring, Instant::now(), Some(owner));
        }
    }

    // A mod can deliver a new text during a loading screen or scripted
    // idle pose. Only that alert needs window focus without input access.
    #[cfg(unix)]
    pub(crate) fn update_phone_focus(&self, ready: bool, focused: bool) -> bool {
        self.sounds.message_focus.store(focused, Ordering::Relaxed);
        let input = ready && focused;
        self.window_focused.store(input, Ordering::Relaxed);
        input
    }

    #[cfg(unix)]
    pub(crate) fn mod_phone_sound(&self, cue: Cue) {
        if cue != Cue::Message {
            self.phone_sound(cue);
        } else if self.sounds.message_focus.load(Ordering::Relaxed)
            && !self.stopping.load(Ordering::Relaxed)
        {
            self.sounds.emit(cue, Instant::now());
        }
    }

    pub(crate) fn phone_sound(&self, cue: Cue) {
        if self.window_focused.load(Ordering::Relaxed)
            && !self.stopping.load(Ordering::Relaxed)
            && (!cue.live_only()
                || (self.visible.load(Ordering::Acquire)
                    && self.has_viewer()
                    && !self.camera_active.load(Ordering::Relaxed)
                    && !self.stow_active.load(Ordering::Relaxed)))
        {
            self.sounds.emit(cue, Instant::now());
        }
    }

    // Only successful key-down deliveries. Key releases, retries to wake
    // or stow the handset and gameplay controls stay silent.
    pub(crate) fn phone_key_sound(&self, key: u8) {
        // A slow grid can move several frames after the press. Its actual
        // selection change supplies the click, including physical controls.
        #[cfg(unix)]
        if (0x25..=0x28).contains(&key)
            && self
                .grid
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .tracks_focus()
        {
            return;
        }
        match key {
            0x25..=0x28 | b'Q' | b'E' => self.phone_sound(Cue::Move),
            0x0d => self.phone_sound(Cue::Select),
            0x1b => self.phone_sound(Cue::Back),
            _ => {}
        }
    }
}

#[cfg(unix)]
#[derive(Default)]
pub(crate) struct HomeFocus(Option<u32>);

#[cfg(unix)]
impl HomeFocus {
    pub(crate) fn changed(&mut self, current: Option<u32>) -> bool {
        let old = std::mem::replace(&mut self.0, current);
        matches!((old, current), (Some(a), Some(b)) if a != b)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::server::{Bridge, Config};
    use std::sync::atomic::Ordering;

    #[test]
    fn pre_wake_message_never_grants_input_or_replays_other_sounds() {
        for (focused, stopping) in [(false, false), (true, true), (true, false)] {
            let bridge = Bridge::new(Config::test_config());
            let mut client = bridge.sounds.subscribe();
            bridge.stopping.store(stopping, Ordering::Release);
            assert!(!bridge.update_phone_focus(false, focused));
            assert!(!bridge.ready.load(Ordering::Acquire));
            assert!(!bridge.window_focused.load(Ordering::Acquire));
            for cue in [Cue::Ring, Cue::End, Cue::Select, Cue::Move, Cue::Back] {
                bridge.mod_phone_sound(cue);
            }
            bridge.phone_sound(Cue::Message);
            assert!(client.try_recv().is_err());
            bridge.mod_phone_sound(Cue::Message);
            if focused && !stopping {
                assert_eq!(client.try_recv().unwrap().cue, Cue::Message);
            }
            assert!(client.try_recv().is_err());
        }
    }

    #[test]
    fn sounds_are_fresh_events_never_replayed_by_login_or_status() {
        let bridge = Bridge::new(Config::test_config());
        let now = Instant::now();
        bridge.window_focused.store(true, Ordering::Release);
        bridge.sounds.emit(Cue::Message, now);
        let mut client = bridge.sounds.subscribe();
        assert!(client.try_recv().is_err());
        bridge.phone_sound(Cue::Move);
        assert!(client.try_recv().is_err(), "no video viewer");
        bridge.phone_sound(Cue::Ring);
        let ring = client.try_recv().unwrap();
        let value: serde_json::Value =
            serde_json::from_str(&ring.message(Instant::now()).unwrap()).unwrap();
        assert_eq!(value["t"], "phone_sound");
        assert_eq!(value["cue"], "ring");
        assert!(value["id"].as_u64().unwrap() > 0);
        assert_eq!(value.as_object().unwrap().len(), 3);
        assert!(ring.message(now + Duration::from_secs(1)).is_none());
        let mut reconnect = bridge.sounds.subscribe();
        bridge.notify_status();
        assert!(reconnect.try_recv().is_err());
        bridge.window_focused.store(false, Ordering::Release);
        bridge.phone_sound(Cue::Message);
        assert!(client.try_recv().is_err());
    }

    #[test]
    fn grid_motion_waits_for_focus_and_camera_controls_stay_silent() {
        use pengvin_mod::phone::PhoneState;
        let bridge = Bridge::new(Config::test_config());
        let mut output = bridge.sounds.subscribe();
        let _viewer = bridge.latest.subscribe();
        bridge.visible.store(true, Ordering::Release);
        bridge.window_focused.store(true, Ordering::Release);
        let home = PhoneState {
            flags: PhoneState::HOME | PhoneState::FREE,
            selected: 42,
            ..Default::default()
        };
        bridge.grid.lock().unwrap().update(home, Vec::new);
        bridge.phone_key_sound(0x26);
        assert!(output.try_recv().is_err());
        bridge.phone_key_sound(0x0d);
        assert_eq!(output.try_recv().unwrap().cue, Cue::Select);
        bridge
            .grid
            .lock()
            .unwrap()
            .update(PhoneState::default(), Vec::new);
        bridge.phone_key_sound(0x26);
        assert_eq!(output.try_recv().unwrap().cue, Cue::Move);
        bridge.camera_active.store(true, Ordering::Release);
        bridge.phone_key_sound(0x1b);
        assert!(output.try_recv().is_err());
    }

    #[test]
    fn distinct_alerts_can_follow_navigation_but_not_echoes() {
        let sounds = Sounds::default();
        let mut output = sounds.subscribe();
        let now = Instant::now();
        for (ms, cue) in [
            (0, Cue::Move),
            (9, Cue::Move),
            (15, Cue::Message),
            (50, Cue::Message),
            (92, Cue::Move),
            (145, Cue::Select),
            (172, Cue::Back),
            (320, Cue::Ring),
            (655, Cue::End),
        ] {
            sounds.emit(cue, now + Duration::from_millis(ms));
        }
        let mut result = Vec::new();
        while let Ok(sound) = output.try_recv() {
            result.push(sound.cue);
        }
        assert_eq!(
            result,
            [
                Cue::Move,
                Cue::Message,
                Cue::Move,
                Cue::Select,
                Cue::Back,
                Cue::Ring,
                Cue::End
            ]
        );
    }

    #[test]
    fn ring_release_targets_only_the_current_playback() {
        let bridge = Bridge::new(Config::test_config());
        let mut out = bridge.sounds.subscribe();
        let send = |body| bridge.mod_ring(body);
        let start = r#"{"app":"dispatch","id":17,"playing":true}"#;
        let stop = r#"{"app":"dispatch","id":17,"playing":false}"#;
        send(start); // No focused game.
        bridge.update_phone_focus(true, true);
        for invalid in [
            r#"{"app":"dispatch","id":0,"playing":true}"#,
            r#"{"app":"a/b","id":17,"playing":true}"#,
            r#"{"app":"","id":17,"playing":true}"#,
            r#"{"app":"dispatch","id":17,"playing":true,"file":"ring"}"#,
            r#"["dispatch",17,true]"#,
            stop,
        ] {
            send(invalid);
        }
        assert!(out.try_recv().is_err());
        send(start);
        let ring = out.try_recv().unwrap();
        assert_eq!(ring.cue, Cue::Ring);
        send(r#"{"app":"other","id":17,"playing":true}"#); // debounce cannot steal release
        send(r#"{"app":"other","id":17,"playing":false}"#);
        send(r#"{"app":"dispatch","id":16,"playing":false}"#);
        assert!(out.try_recv().is_err());
        bridge.phone_sound(Cue::Message);
        assert_eq!(out.try_recv().unwrap().cue, Cue::Message);
        bridge.update_phone_focus(false, false);
        send(stop); // A release never starts playback, even across focus loss.
        let release = out.try_recv().unwrap();
        let msg: serde_json::Value =
            serde_json::from_str(&release.message(release.at).unwrap()).unwrap();
        assert_eq!(msg, serde_json::json!({"t":"phone_ring_stop","id":ring.id}));
        send(stop);
        assert!(out.try_recv().is_err());
        assert!(
            release
                .message(release.at + Duration::from_secs(1))
                .is_none()
        );
    }

    #[test]
    fn end_and_unowned_rings_detach_the_previous_owner() {
        for replacement in [Cue::Ring, Cue::End] {
            let bridge = Bridge::new(Config::test_config());
            let mut out = bridge.sounds.subscribe();
            bridge.update_phone_focus(true, true);
            bridge.mod_ring(r#"{"app":"TRAP","id":1,"playing":true}"#);
            let first = out.try_recv().unwrap();
            bridge
                .sounds
                .emit(replacement, first.at + Duration::from_millis(300));
            assert_eq!(out.try_recv().unwrap().cue, replacement);
            bridge.mod_ring(r#"{"app":"TRAP","id":1,"playing":false}"#);
            assert!(out.try_recv().is_err());
        }
    }

    #[test]
    fn overlapping_mod_and_title_alerts_only_play_once_per_cue() {
        let sounds = Sounds::default();
        let mut output = sounds.subscribe();
        let now = Instant::now();
        for (ms, cue) in [
            (0, Cue::Ring),
            (8, Cue::Message),
            (20, Cue::Ring),
            (45, Cue::End),
            (140, Cue::Message),
            (280, Cue::Ring),
            (285, Cue::End),
            (288, Cue::Message),
        ] {
            sounds.emit(cue, now + Duration::from_millis(ms));
        }
        for cue in [Cue::Ring, Cue::Message, Cue::End, Cue::Ring, Cue::Message] {
            assert_eq!(output.try_recv().unwrap().cue, cue);
        }
        assert!(output.try_recv().is_err());
    }

    #[test]
    fn focus_changes_only_sound_inside_a_live_home_grid() {
        let mut focus = HomeFocus::default();
        assert!(!focus.changed(Some(123)));
        assert!(!focus.changed(Some(123)));
        assert!(focus.changed(Some(200)));
        assert!(!focus.changed(None));
        assert!(!focus.changed(Some(121)));
    }

    #[test]
    fn outgoing_effects_require_an_active_phone_and_expire_quickly() {
        let bridge = Bridge::new(Config::test_config());
        let mut out = bridge.sounds.subscribe();
        let effects = [Cue::Ringback, Cue::Pickup, Cue::Hangup];
        let send = || {
            for cue in effects {
                bridge.mod_phone_sound(cue);
            }
        };
        bridge.update_phone_focus(true, true);
        bridge.visible.store(true, Ordering::Release);
        send(); // no viewer
        let _viewer = bridge.latest.subscribe();
        for (flag, blocked) in [
            (bridge.visible.as_ref(), false),
            (&bridge.window_focused, false),
            (&bridge.stopping, true),
            (&bridge.camera_active, true),
            (&bridge.stow_active, true),
        ] {
            flag.store(blocked, Ordering::Release);
            send();
            flag.store(!blocked, Ordering::Release);
        }
        assert!(out.try_recv().is_err());
        send();
        for expected in effects {
            let effect = out.try_recv().unwrap();
            assert_eq!(effect.cue, expected);
            assert!(
                effect
                    .message(effect.at + Duration::from_millis(181))
                    .is_none()
            );
        }
        assert!(out.try_recv().is_err());
    }

    #[test]
    fn outgoing_call_effects_deduplicate_independently_of_alerts_and_taps() {
        let sounds = Sounds::default();
        let mut out = sounds.subscribe();
        let now = Instant::now();
        let expected = [
            Cue::Select,
            Cue::Ringback,
            Cue::Pickup,
            Cue::Message,
            Cue::Hangup,
            Cue::Back,
        ];
        for cue in expected {
            sounds.emit(cue, now);
        }
        for cue in [Cue::Ringback, Cue::Pickup, Cue::Hangup] {
            sounds.emit(cue, now + Duration::from_millis(100));
        }
        for cue in expected {
            assert_eq!(out.try_recv().unwrap().cue, cue);
        }
        assert!(out.try_recv().is_err());
    }

    #[test]
    fn custom_paths_or_scripts_cannot_request_files_or_fake_navigation() {
        assert_eq!(Cue::from_mod(r#"{"cue":"message"}"#), Some(Cue::Message));
        for invalid in [
            r#"{"cue":"move"}"#,
            r#"{"cue":"other.wav"}"#,
            r#"{"cue":"pickup","voice":"answer"}"#,
            r#"{"cue":"dial"}"#,
            r#"{"cue":"ring","path":"x"}"#,
            r#"{"cue":"end","cue":"message"}"#,
            "ring",
            "null",
        ] {
            assert_eq!(Cue::from_mod(invalid), None);
        }
    }
}
