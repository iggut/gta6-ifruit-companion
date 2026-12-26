use super::*;
use Position::*;

fn sample(phase: &mut Phase, phone: Position, start: Instant, ms: u64) -> bool {
    phase.due(Some(phone), start + Duration::from_millis(ms))
}

#[test]
fn requires_real_home_and_a_continuous_stow_then_spends_the_only_attempt() {
    let t = Instant::now();
    let p = &mut Phase::Waiting;
    assert!(!sample(p, Stowed, t, 0));
    assert!(!sample(p, Other, t, 8000));
    assert!(!sample(p, Stowed, t, 16000));
    assert!(!sample(p, Home, t, 17000));
    assert!(!sample(p, Stowed, t, 18000));
    assert!(!sample(p, Home, t, 24999));
    assert!(!sample(p, Stowed, t, 25000));
    assert!(!sample(p, Other, t, 31000));
    assert!(!sample(p, Stowed, t, 32000));
    assert!(!sample(p, Stowed, t, 38999));
    assert!(sample(p, Stowed, t, 39000));
    assert!(!p.due(None, t + Duration::from_secs(40)));
    assert!(!sample(p, Home, t, 41000));
    assert!(!sample(p, Stowed, t, 42000));
    assert!(!sample(p, Stowed, t, 50000));
}

#[test]
fn optional_message_requires_continuous_stow_and_leaves_call_timing_alone() {
    let t = Instant::now();
    for enabled in [false, true] {
        let mut run = Run {
            phase: Phase::Waiting,
            message_pending: enabled,
            call: CallState::default(),
            events: mpsc::channel().1,
        };
        for (position, ms) in [
            (Stowed, 0),
            (Stowed, 3000),
            (Home, 3100),
            (Stowed, 3200),
            (Other, 5600),
            (Stowed, 6000),
            (Stowed, 8499),
            (Stowed, 8500),
            (Stowed, 8501),
            (Home, 9000),
            (Stowed, 10000),
            (Stowed, 12500),
            (Stowed, 16999),
            (Stowed, 17000),
        ] {
            assert_eq!(sample(&mut run.phase, position, t, ms), ms == 17000);
            assert_eq!(
                run.take_message(t + Duration::from_millis(ms)),
                enabled && ms == 8500
            );
        }
    }
}

#[test]
fn lost_player_disarms() {
    let t = Instant::now();
    let p = &mut Phase::Waiting;
    assert!(!sample(p, Home, t, 0));
    assert!(!sample(p, Stowed, t, 1000));
    assert!(!p.due(None, t + Duration::from_secs(5)));
    assert!(!sample(p, Stowed, t, 8000));
    assert!(!sample(p, Stowed, t, 16000));
}

#[test]
fn only_first_owned_ring_starts_the_single_end_timer() {
    let mut call = CallState {
        id: Some(9),
        ..Default::default()
    };
    let queued = Instant::now();
    assert_eq!(call.observe(8, CALL_RINGS, queued), None);
    let at = queued + Duration::from_secs(25);
    assert_eq!(call.end_due(at), None);
    assert_eq!(call.observe(9, CALL_RINGS, at), Some("RINGS"));
    assert_eq!(call.observe(8, CALL_OVER, at), None);
    let later = at + Duration::from_secs(5);
    assert_eq!(call.observe(9, CALL_RINGS, later), Some("RINGS"));
    assert_eq!(call.observe(9, CALL_ANSWERED, later), Some("ANSWERED"));
    assert_eq!(call.count, 3);
    let end = at + Duration::from_secs(10);
    assert_eq!(call.end_due(end - Duration::from_millis(1)), None);
    assert_eq!(call.end_due(end), Some(9));
    assert_eq!(call.end_due(end + AFTER_RING), None);
    assert_eq!(call.observe(9, CALL_OVER, end + AFTER_RING), Some("OVER"));
}

#[test]
fn all_terminal_events_prevent_end_and_ignore_late_news() {
    let t = Instant::now();
    for terminal in [
        CALL_HUNG_UP,
        CALL_DECLINED,
        CALL_MISSED,
        CALL_OVER,
        CALL_REFUSED,
    ] {
        let mut call = CallState {
            id: Some(9),
            ..Default::default()
        };
        assert_eq!(call.observe(9, CALL_RINGS, t), Some("RINGS"));
        assert!(call.observe(9, terminal, t).is_some());
        assert_eq!(call.observe(9, CALL_RINGS, t), None);
        assert_eq!(call.count, 2);
        assert_eq!(call.end_due(t + AFTER_RING), None);
    }
}
