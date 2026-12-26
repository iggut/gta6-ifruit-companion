use super::*;

const SCREEN: Display = Display {
    id: 37,
    generation: 7,
    width: 690,
    height: 1206,
    readable: true,
};

fn key(code: u8) -> Control {
    Control::Button(code, Duration::from_millis(55))
}

fn page(challenge: u32, revision: u32) -> Page {
    Page {
        app: "contractor".into(),
        target: SCREEN.id,
        challenge,
        revision,
        open: true,
        tap_select: false,
        back_only: false,
        key_capture: false,
        swipe_pages: false,
        swipe_rows: false,
        swipe_values: false,
        settle_home_back: false,
    }
}

fn probe(session: &mut Session, display: Display, now: Instant) -> u32 {
    let message = session.tick(Some(display), now).expect("expected probe");
    assert_eq!(message["kind"], "probe");
    assert_eq!(message["target"], display.id);
    let nonce = message["challenge"].as_u64().unwrap() as u32;
    assert_ne!(nonce, 0);
    nonce
}

fn connected() -> (Session, u32, Instant) {
    let now = Instant::now();
    let mut session = Session::default();
    let challenge = probe(&mut session, SCREEN, now);
    session.acknowledge(page(challenge, 1), now);
    assert!(session.active());
    (session, challenge, now)
}

fn pending(session: &Session) -> Vec<&'static str> {
    session.queue.iter().map(|(a, _)| a.kind).collect()
}

#[test]
fn repaint_before_first_picture_does_not_grant_input() {
    let mut s = Session::default();
    let now = Instant::now();
    assert_eq!(
        s.viewer_tick(Some(SCREEN), now, None),
        Some(json!({"kind":"repaint","target":37}))
    );
    assert!(!s.active());
    assert!(!s.acknowledge(page(0, 1), now));
    assert!(s.viewer_tick(Some(SCREEN), now, None).is_none());
    assert!(s.viewer_tick(None, now + PROBE, None).is_none());
    let probe = s
        .viewer_tick(Some(SCREEN), now + PROBE, Some(false))
        .unwrap();
    assert_eq!(probe["repaint"], true);
    let nonce = probe["challenge"].as_u64().unwrap() as u32;
    assert!(s.acknowledge(page(nonce, 1), now + PROBE));
    let next = s
        .viewer_tick(Some(SCREEN), now + PROBE * 2, Some(true))
        .unwrap();
    assert_eq!(next["challenge"], nonce);
    assert!(next.get("repaint").is_none());
    assert!(s.active());
    s.viewer_tick(Some(SCREEN), now + PROBE * 3, None);
    assert!(!s.active());
}

#[test]
fn only_the_probed_target_can_enable_input() {
    let now = Instant::now();
    let mut s = Session::default();
    let c = probe(&mut s, SCREEN, now);
    for invalid in [
        page(c + 1, 1),
        page(c, 0),
        Page {
            target: SCREEN.id + 1,
            ..page(c, 1)
        },
        Page {
            app: String::new(),
            ..page(c, 1)
        },
        Page {
            app: "x".repeat(97),
            ..page(c, 1)
        },
        Page {
            open: false,
            ..page(c, 1)
        },
    ] {
        s.acknowledge(invalid, now);
        assert!(!s.active());
        assert!(!s.buttons(&[key(0x0d)], false));
        s.touch(Some((0.2, 0.3, true)), Some(2));
        assert!(s.queue.is_empty() && s.finger.is_none());
    }
}

#[test]
fn highlight_selection_belongs_only_to_the_current_page() {
    let (mut s, c, now) = connected();
    assert!(!s.tap_select());
    s.acknowledge(
        Page {
            tap_select: true,
            ..page(c, 2)
        },
        now,
    );
    assert!(s.tap_select());
    s.acknowledge(page(c, 3), now);
    assert!(!s.tap_select());
    s.acknowledge(
        Page {
            tap_select: true,
            ..page(c, 2)
        },
        now,
    );
    assert!(!s.tap_select());
}

#[test]
fn back_only_is_a_new_page_even_at_the_same_revision() {
    let (mut s, c, now) = connected();
    let startup = || Page {
        back_only: true,
        ..page(c, 1)
    };
    s.touch(Some((0.2, 0.3, true)), Some(1));
    assert!(s.acknowledge(startup(), now));
    assert!(s.active() && s.back_only() && s.requires_route());
    assert!(!s.touching() && s.queue.is_empty());
    assert!(s.buttons(&[key(0x1b)], false));
    assert!(!s.acknowledge(startup(), now));
    assert!(!s.buttons(&[key(0x1b)], false));
    assert!(!s.buttons(&[key(0x1b); 2], true));
    for code in [0x26, 0x28, 0x25, 0x27, 0x0d, b'Q', b'E'] {
        assert!(!s.buttons(&[key(code)], true));
    }
    s.touch(Some((0.2, 0.3, true)), Some(2));
    assert!(!s.touching());
    s.touch(Some((0.2, 0.3, false)), None);
    assert_eq!(pending(&s), ["back"]);
    assert!(s.acknowledge(
        Page {
            key_capture: true,
            ..startup()
        },
        now
    ));
    assert!(s.key_capture() && s.back_only() && s.queue.is_empty());
    assert!(!s.buttons(&[key(0x0d)], false));
    assert!(s.buttons(&[key(0x1b)], false));
    assert!(s.acknowledge(page(c, 1), now));
    assert!(!s.back_only() && !s.requires_route());
    assert!(s.queue.is_empty());
    assert!(s.buttons(&[key(0x0d)], false));
}

#[test]
fn tap_only_fires_on_release_at_the_original_row_of_the_acknowledged_page() {
    let (mut s, c, now) = connected();
    // Six vertical pixels of jitter cross Contractor's first row boundary (118 / 402).
    let start = (777.0_f32 - 124.) / 2232.;
    let end = (783.0_f32 - 124.) / 2232.;
    assert!(start * 402. < 118. && end * 402. >= 118.);
    s.touch(Some((0.50, start, true)), None);
    assert!(s.tick(Some(SCREEN), now).is_none());
    s.touch(Some((0.501, end, false)), None);
    s.touch(Some((0.501, end, false)), None);
    assert_eq!(
        s.tick(Some(SCREEN), now).unwrap(),
        json!({"app":"contractor","target":SCREEN.id,"challenge":c,"revision":1,
               "seq":1,"kind":"tap","x":0.50_f32,"y":start})
    );
    assert!(s.queue.is_empty());
}

#[test]
fn drags_lock_to_one_axis_reverse_and_never_turn_into_taps() {
    let (mut s, _, _) = connected();
    s.touch(Some((0.50, 0.70, true)), None);
    s.touch(Some((0.51, 0.49, true)), None);
    s.touch(Some((0.95, 0.49, true)), None);
    s.touch(Some((0.95, 0.64, false)), None);
    assert_eq!(pending(&s), ["down", "down", "down", "up", "up"]);
    s.cancel();
    s.touch(Some((0.1, 0.5, true)), None);
    s.touch(Some((0.42, 0.5, true)), None);
    s.touch(Some((0.05, 0.5, false)), None);
    assert_eq!(pending(&s), ["right", "right", "left", "left"]);
    s.cancel();
    // A short drag crosses tap slop but stays below the first scroll step.
    s.touch(Some((0.2, 0.3, true)), None);
    s.touch(Some((0.2, 0.34, false)), None);
    assert!(s.queue.is_empty());
}

#[test]
fn sideways_registered_apps_rotate_swipes_but_keep_the_wire_tap() {
    let now = Instant::now();
    let gesture = |landscape, dx: f32, dy: f32| {
        let mut s = Session::default();
        s.refresh_provider(Some((91, landscape)), now);
        s.touch(Some((0.2, 0.6, true)), None);
        s.touch(Some((0.2 + dx, 0.6 + dy, false)), None);
        s.poll_provider(91, false, now)
    };
    let tap = 1 | (13107 << 8) | (39321_u64 << 24);
    assert_eq!(gesture(true, 0.03, 0.), tap);
    assert_eq!(gesture(false, 0., 0.), tap);
    // The stream is 512 by 1024 in both orientations. Preserve the same
    // pixel slop, scroll and swipe thresholds after undoing its rotation.
    assert_eq!(gesture(true, 0.07, 0.), 0);
    assert_eq!(gesture(true, 0.09, 0.), 10 | (1 << 8)); // visual up -> down
    assert_eq!(gesture(true, -0.09, 0.), 11 | (1 << 8));
    assert_eq!(gesture(true, 0., 0.045), 0);
    assert_eq!(gesture(true, 0., 0.055), 5); // visual right -> right
    assert_eq!(gesture(true, 0., -0.055), 4);
    assert_eq!(gesture(true, 0.10, 0.075), 5); // longer in pixels along stream Y
    assert_eq!(gesture(true, 0.18, 0.075), 10 | (1 << 8));
    assert_eq!(gesture(false, 0.12, 0.), 5);
    assert_eq!(gesture(false, 0., -0.08), 10 | (1 << 8));
}

#[test]
fn rotation_discards_a_held_contact_and_queued_press_even_with_the_same_stamp() {
    let now = Instant::now();
    let mut s = Session::default();
    s.refresh_provider(Some((12, false)), now);
    s.touch(Some((0.2, 0.7, true)), None);
    assert!(s.buttons(&[key(0x0d)], false));
    s.refresh_provider(Some((12, true)), now);
    assert!(!s.touching());
    s.touch(Some((0.2, 0.7, false)), None);
    assert_eq!(s.poll_provider(12, false, now), 0);
}

#[test]
fn wide_vise_swipes_follow_the_app_axes_and_keep_wire_coordinates() {
    let mut s = Session::default();
    let now = Instant::now();
    let screen = Display {
        width: 1206,
        height: 690,
        ..SCREEN
    };
    let challenge = probe(&mut s, screen, now);
    s.acknowledge(page(challenge, 1), now);
    // Moving right on the wire is visually up. Reverse past the last
    // vertical step to check that the anchor rotated with the finger.
    s.touch(Some((0.2, 0.4, true)), None);
    s.touch(Some((0.35, 0.41, true)), None);
    assert_eq!(pending(&s), ["down", "down"]);
    for (a, _) in &s.queue {
        assert_eq!((a.x, a.y), (0.35, 0.41));
    }
    s.touch(Some((0.26, 0.41, false)), None);
    assert_eq!(pending(&s), ["down", "down", "up"]);
    s.cancel();
    // Stream Y spans twice as many pixels. Lock to the longer movement
    // in pixels even when its normalized displacement is smaller.
    s.touch(Some((0.2, 0.3, true)), None);
    s.touch(Some((0.39, 0.46, true)), None);
    s.touch(Some((0.39, 0.29, false)), None);
    assert_eq!(pending(&s), ["right", "left"]);
    s.cancel();
    s.touch(Some((0.35, 0.62, true)), None);
    s.touch(Some((0.36, 0.62, false)), None);
    s.touch(None, Some(1));
    assert_eq!(pending(&s), ["tap", "up"]);
    assert_eq!((s.queue[0].0.x, s.queue[0].0.y), (0.35, 0.62));
}

#[test]
fn paged_swipes_commit_once_on_lift_and_respect_the_active_layout() {
    let (mut s, c, now) = connected();
    let paged = |revision| {
        serde_json::from_value(json!({
            "app":"contractor", "target":SCREEN.id, "challenge":c, "revision":revision,
            "open":true, "swipe_pages":true,
        }))
        .unwrap()
    };
    s.touch(Some((0.85, 0.4, true)), None);
    assert!(s.acknowledge(paged(1), now));
    assert!(s.swipe_pages());
    s.touch(Some((0.05, 0.4, false)), None);
    assert!(s.queue.is_empty());
    for x in [0.9, 0.7, 0.4, 0.1] {
        s.touch(Some((x, 0.4, true)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.08, 0.43, false)), None);
    assert_eq!(pending(&s), ["tab_right"]);
    assert!(s.acknowledge(paged(2), now));
    // A coalesced swipe works too, and a reversal or turn cancels it.
    s.touch(Some((0.25, 0.4, true)), None);
    s.touch(Some((0.8, 0.4, false)), None);
    assert_eq!(pending(&s), ["tab_left"]);
    s.cancel();
    for (x, y) in [(0.79, 0.4), (0.61, 0.75)] {
        s.touch(Some((0.8, 0.4, true)), None);
        s.touch(Some((0.5, 0.4, true)), None);
        s.touch(Some((x, y, false)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.6, 0.52, true)), None);
    s.touch(Some((0.6, 0.44, false)), None);
    s.touch(Some((0.6, 0.44, true)), None);
    s.touch(Some((0.6, 0.44, false)), None);
    assert!(s.buttons(&[key(0x27)], false));
    assert_eq!(pending(&s), ["down", "tap", "right"]);
    s.touch(Some((0.7, 0.4, true)), None);
    assert!(s.acknowledge(page(c, 3), now));
    assert!(!s.swipe_pages());
    s.touch(Some((0.25, 0.4, false)), None);
    assert!(s.queue.is_empty());
    s.touch(Some((0.7, 0.4, true)), None);
    s.touch(Some((0.25, 0.4, false)), None);
    assert!(pending(&s).iter().all(|&k| k == "left") && s.queue.len() >= 2);
}

#[test]
fn adjustment_swipes_use_the_contact_origin_and_wait_for_release() {
    let (mut s, c, now) = connected();
    let values = |revision| {
        serde_json::from_value(json!({
            "app":"contractor","target":SCREEN.id,"challenge":c,"revision":revision,
            "open":true,"swipe_values":true
        }))
        .unwrap()
    };
    assert!(s.acknowledge(values(1), now));
    assert!(s.requires_route());
    for x in [0.25, 0.45, 0.85] {
        s.touch(Some((x, 0.5, true)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.95, 0.53, false)), None);
    let a = s.next_action(SCREEN.id, now).unwrap();
    assert_eq!(a["kind"], "adjust_right");
    assert_eq!(a["x"], 0.25);
    assert_eq!(a["y"], 0.5);
    assert!(s.queue.is_empty());
    assert_eq!(s.page_cue(&values(2), now), Some(Cue::Move));
    s.acknowledge(values(2), now);
    for (x, y) in [(0.79, 0.5), (0.75, 0.5), (0.5, 0.87)] {
        s.touch(Some((0.8, 0.5, true)), None);
        s.touch(Some((0.3, 0.5, true)), None);
        s.touch(Some((x, y, false)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.8, 0.5, true)), None);
    s.touch(Some((0.2, 0.5, false)), None);
    assert!(s.buttons(&[key(0x27)], false));
    assert_eq!(pending(&s), ["adjust_left", "right"]);
    s.touch(Some((0.7, 0.4, true)), None);
    assert!(s.acknowledge(page(c, 2), now));
    s.touch(Some((0.25, 0.4, false)), None);
    assert!(s.queue.is_empty());
}

#[test]
fn paged_forms_send_the_starting_control_but_keep_explicit_tabs() {
    let (mut s, c, now) = connected();
    let form = |rev| Page {
        swipe_pages: true,
        swipe_values: true,
        ..page(c, rev)
    };
    assert!(s.acknowledge(form(1), now));
    assert!(s.requires_route() && s.swipe_pages());
    for x in [0.75, 0.5, 0.25] {
        s.touch(Some((x, 0.5, true)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.1, 0.48, false)), None);
    let drag = s.next_action(SCREEN.id, now).unwrap();
    assert_eq!(drag["kind"], "adjust_left");
    assert_eq!(drag["x"], 0.75);
    assert_eq!(drag["y"], 0.5);
    assert_eq!(s.page_cue(&form(2), now), Some(Cue::Move));
    assert!(s.acknowledge(form(2), now));
    for end in [0.36, 0.25] {
        s.touch(Some((0.25, 0.4, true)), None);
        s.touch(Some((0.7, 0.4, true)), None);
        s.touch(Some((end, 0.4, false)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.25, 0.4, true)), None);
    s.touch(Some((0.8, 0.4, false)), None);
    assert!(s.buttons(&[key(b'Q'), key(b'E')], false));
    assert_eq!(pending(&s), ["adjust_right", "tab_left", "tab_right"]);
    assert!(s.acknowledge(page(c, 3), now));
    assert!(s.queue.is_empty());
}

#[test]
fn row_swipes_commit_one_bounded_move_before_the_selection_changes() {
    let (mut s, c, now) = connected();
    let list = |rev| Page {
        swipe_rows: true,
        swipe_pages: true,
        ..page(c, rev)
    };
    assert!(s.acknowledge(list(1), now));
    assert!(s.requires_route());
    for y in [0.8, 0.5, 0.2] {
        s.touch(Some((0.5, y, true)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.5, 0.1, false)), None);
    assert_eq!(pending(&s), ["scroll"]);
    let a = s.next_action(SCREEN.id, now).unwrap();
    assert_eq!(a["rows"], 5);
    assert_eq!(a["revision"], 1);
    s.touch(Some((0.5, 0.1, true)), None);
    s.touch(Some((0.5, 0.31, false)), None);
    assert_eq!(s.queue.front().unwrap().0.kind, "scroll");
    assert!(s.acknowledge(list(2), now));
    assert!(s.queue.is_empty());
    for (x, y) in [(0.5, 0.45), (0.5, 0.51), (0.9, 0.61)] {
        s.touch(Some((0.5, 0.45, true)), None);
        s.touch(Some((0.5, 0.2, true)), None);
        s.touch(Some((x, y, false)), None);
        assert!(s.queue.is_empty());
    }
    s.touch(Some((0.5, 0.2, true)), None);
    assert!(s.acknowledge(list(3), now));
    s.touch(Some((0.5, 0.8, false)), None);
    assert!(s.queue.is_empty());
    s.touch(Some((0.5, 0.2, true)), None);
    s.touch(Some((0.5, 0.41, false)), None);
    assert_eq!(
        s.next_action(SCREEN.id, now + Duration::from_millis(80))
            .unwrap()["rows"],
        -3
    );
    s.touch(Some((0.8, 0.4, true)), None);
    s.touch(Some((0.1, 0.4, false)), None);
    assert_eq!(pending(&s), ["tab_right"]);
    assert!(s.acknowledge(page(c, 4), now));
    assert!(!s.requires_route());
}

#[test]
fn only_the_list_that_moved_can_confirm_its_scroll_once() {
    let (mut s, c, now) = connected();
    s.acknowledge(
        Page {
            swipe_rows: true,
            ..page(c, 2)
        },
        now,
    );
    let mut receipt = ScrollReceipt {
        app: "contractor".into(),
        target: SCREEN.id,
        revision: 2,
        challenge: c,
        scroll_seq: 1,
    };
    let swipe = |s: &mut Session, at| {
        s.touch(Some((0.5, 0.8, true)), None);
        s.touch(Some((0.5, 0.5, false)), None);
        assert_eq!(s.next_action(SCREEN.id, at).unwrap()["kind"], "scroll");
    };
    assert!(!s.confirm_scroll(&receipt, now));
    swipe(&mut s, now);
    receipt.app = "foreign".into();
    assert!(!s.confirm_scroll(&receipt, now));
    receipt.app = "contractor".into();
    receipt.revision = 1;
    assert!(!s.confirm_scroll(&receipt, now));
    receipt.revision = 2;
    assert!(s.confirm_scroll(&receipt, now));
    assert!(!s.confirm_scroll(&receipt, now));
    assert_eq!(s.page_cue(&page(c, 3), now), None);
    let later = now + Duration::from_millis(60);
    swipe(&mut s, later);
    assert!(!s.confirm_scroll(&receipt, later));
    receipt.scroll_seq = 2;
    assert!(!s.confirm_scroll(&receipt, later + Duration::from_millis(350)));
    // A redraw alone cannot confirm a swipe past the last row.
    assert_eq!(s.page_cue(&page(c, 3), later), None);
    s.cancel();
    assert!(!s.confirm_scroll(&receipt, later));
    assert!(s.buttons(&[key(0x28)], false));
    let at = later + Duration::from_millis(60);
    s.next_action(SCREEN.id, at).unwrap();
    receipt.scroll_seq = 3;
    assert!(!s.confirm_scroll(&receipt, at));
    assert_eq!(s.page_cue(&page(c, 3), at), Some(Cue::Move));
}

#[test]
fn paged_swipes_use_the_wide_apps_own_axes() {
    let mut s = Session::default();
    let now = Instant::now();
    let screen = Display {
        width: 1206,
        height: 690,
        ..SCREEN
    };
    let c = probe(&mut s, screen, now);
    s.acknowledge(
        Page {
            swipe_pages: true,
            ..page(c, 1)
        },
        now,
    );
    s.touch(Some((0.3, 0.8, true)), None);
    s.touch(Some((0.3, 0.2, false)), None);
    // A vertical scroll in app coordinates must still move by rows.
    s.touch(Some((0.3, 0.5, true)), None);
    s.touch(Some((0.39, 0.5, false)), None);
    assert_eq!(pending(&s), ["tab_right", "down"]);
}

#[test]
fn wide_adjustments_preserve_the_packed_touch_origin() {
    let mut s = Session::default();
    let now = Instant::now();
    let screen = Display {
        width: 1206,
        height: 690,
        ..SCREEN
    };
    let c = probe(&mut s, screen, now);
    s.acknowledge(
        Page {
            swipe_values: true,
            ..page(c, 1)
        },
        now,
    );
    s.touch(Some((0.75, 0.25, true)), None);
    s.touch(Some((0.71, 0.85, false)), None);
    let event = s.next_action(screen.id, now).unwrap();
    assert_eq!(event["kind"], "adjust_right");
    assert_eq!(event["x"], 0.75);
    assert_eq!(event["y"], 0.25);
    s.touch(Some((0.3, 0.8, true)), None);
    s.cancel();
    s.touch(Some((0.3, 0.2, false)), None);
    assert!(s.queue.is_empty());
}

#[test]
fn wheel_is_bounded_and_cancel_drops_both_scroll_and_press() {
    let (mut s, _, _) = connected();
    s.touch(None, Some(2));
    s.touch(Some((0.2, 0.3, true)), Some(i32::MIN));
    assert_eq!(
        pending(&s),
        ["up", "up", "down", "down", "down", "down", "down"]
    );
    s.cancel();
    s.touch(Some((0.2, 0.3, false)), None);
    assert!(s.queue.is_empty() && s.finger.is_none());
    assert!(s.active());
}

#[test]
fn only_supported_keys_are_queued_and_replacement_is_atomic() {
    let (mut s, _, _) = connected();
    let keys = [0x26, 0x28, 0x25, 0x27, 0x0d, 0x1b, b'Q', b'E'].map(key);
    assert!(s.buttons(&keys, false));
    assert_eq!(
        pending(&s),
        [
            "up",
            "down",
            "left",
            "right",
            "accept",
            "back",
            "tab_left",
            "tab_right"
        ]
    );
    let original = pending(&s);
    for invalid in [Control::Open, Control::Stow, key(b'Z')] {
        assert!(!s.buttons(&[key(0x0d), invalid], true));
    }
    assert!(!s.buttons(&[], true));
    assert!(!s.buttons(&[key(0x26); LIMIT], false));
    assert!(!s.buttons(&[key(0x26); LIMIT + 1], true));
    assert_eq!(pending(&s), original);
    s.touch(Some((0.5, 0.5, true)), None);
    assert!(s.buttons(&[key(0x1b)], true));
    s.touch(Some((0.5, 0.5, false)), None);
    assert_eq!(pending(&s), ["back"]);
}

#[test]
fn page_change_invalidates_old_actions_and_a_late_release() {
    let (mut s, c, now) = connected();
    s.touch(Some((0.25, 0.5, true)), Some(1));
    s.acknowledge(page(c, 1), now);
    assert!(s.touching());
    assert_eq!(pending(&s), ["up"]);
    s.acknowledge(page(c, 2), now);
    assert!(!s.touching());
    s.touch(Some((0.25, 0.5, false)), None);
    assert!(s.queue.is_empty());
    assert!(s.buttons(&[key(0x0d)], false));
    s.acknowledge(
        Page {
            open: false,
            ..page(c, 1)
        },
        now,
    );
    let message = s.tick(Some(SCREEN), now).unwrap();
    assert_eq!(message["revision"], 2);
    assert_eq!(message["kind"], "accept");
    s.touch(Some((0.25, 0.5, true)), Some(1));
    s.acknowledge(
        Page {
            open: false,
            ..page(c, 2)
        },
        now,
    );
    assert!(!s.active() && s.queue.is_empty() && s.finger.is_none());
}

#[test]
fn delayed_open_cannot_reclaim_a_closed_page_even_if_close_arrived_first() {
    for opened in [false, true] {
        let mut s = Session::default();
        let now = Instant::now();
        let old = probe(&mut s, SCREEN, now);
        if opened {
            s.acknowledge(page(old, 1), now);
        }
        s.acknowledge(
            Page {
                open: false,
                ..page(old, 1)
            },
            now,
        );
        s.acknowledge(page(old, 1), now);
        assert!(!s.active());
        let fresh = probe(&mut s, SCREEN, now);
        assert_ne!(old, fresh);
        s.acknowledge(page(old, 2), now);
        assert!(!s.active());
        s.acknowledge(page(fresh, 2), now);
        assert!(s.active());
    }
}

#[test]
fn unreadable_display_revokes_delivery_and_does_not_send_probes() {
    let (mut s, old, now) = connected();
    s.touch(Some((0.5, 0.5, true)), Some(2));
    let hidden = Display {
        readable: false,
        ..SCREEN
    };
    assert!(s.tick(Some(hidden), now).is_none());
    assert!(s.tick(Some(hidden), now + PROBE).is_none());
    assert!(
        s.tick(Some(Display { id: -1, ..SCREEN }), now + PROBE)
            .is_none()
    );
    s.acknowledge(page(old, 1), now + PROBE);
    assert!(!s.active() && s.queue.is_empty() && s.finger.is_none());
    assert_ne!(probe(&mut s, SCREEN, now + PROBE), old);
}

#[test]
fn a_heartbeat_at_expiry_cannot_resurrect_ownership_between_ticks() {
    let (mut s, old, now) = connected();
    let refreshed = now + TIMEOUT - Duration::from_millis(1);
    s.acknowledge(page(old, 1), refreshed);
    assert_eq!(probe(&mut s, SCREEN, now + TIMEOUT), old);
    s.touch(Some((0.5, 0.5, true)), Some(1));
    assert_eq!(pending(&s), ["up"]);
    let expired = refreshed + TIMEOUT;
    s.acknowledge(page(old, 1), expired);
    assert!(!s.active() && s.queue.is_empty() && s.finger.is_none());
    assert_ne!(probe(&mut s, SCREEN, expired), old);
}

#[test]
fn repeated_unanswered_probes_do_not_keep_an_old_challenge_alive() {
    let mut s = Session::default();
    let now = Instant::now();
    let old = probe(&mut s, SCREEN, now);
    assert_eq!(probe(&mut s, SCREEN, now + PROBE), old);
    let fresh = probe(&mut s, SCREEN, now + TIMEOUT);
    assert_ne!(fresh, old);
    s.acknowledge(page(old, 1), now + TIMEOUT);
    assert!(!s.active());
}

#[test]
fn malformed_coordinates_discard_a_press_without_tapping_or_scrolling() {
    let (mut s, _, _) = connected();
    for (x, y) in [(f32::NAN, 0.2), (0.2, f32::INFINITY)] {
        s.touch(Some((0.2, 0.2, true)), None);
        s.touch(Some((x, y, true)), Some(1));
        s.touch(Some((0.2, 0.2, false)), None);
        assert!(s.finger.is_none() && s.queue.is_empty());
    }
}

#[test]
fn disconnect_or_reused_target_id_requires_a_new_challenge() {
    for disconnect in [false, true] {
        let (mut s, old, now) = connected();
        s.touch(Some((0.25, 0.5, true)), Some(1));
        let next = if disconnect {
            assert!(s.tick(None, now).is_none());
            SCREEN
        } else {
            Display {
                generation: SCREEN.generation + 1,
                ..SCREEN
            }
        };
        let fresh = probe(&mut s, next, now);
        assert_ne!(fresh, old);
        s.acknowledge(page(old, 1), now);
        assert!(!s.active());
        s.acknowledge(page(fresh, 1), now);
        s.touch(Some((0.25, 0.5, false)), None);
        assert!(s.active() && s.tick(Some(next), now).is_none());
    }
}

#[test]
fn two_claimants_disable_delivery_instead_of_choosing_one() {
    let (mut s, c, now) = connected();
    s.touch(Some((0.5, 0.5, true)), Some(1));
    s.acknowledge(
        Page {
            app: "garage".into(),
            ..page(c, 1)
        },
        now,
    );
    s.acknowledge(page(c, 2), now);
    assert!(!s.active() && s.queue.is_empty() && s.finger.is_none());
    assert!(!s.buttons(&[key(0x0d)], false));
    assert!(s.tick(Some(SCREEN), now).is_none());
    let fresh = probe(&mut s, SCREEN, now + TIMEOUT);
    assert_ne!(fresh, c);
    s.acknowledge(page(fresh, 1), now + TIMEOUT);
    assert!(s.active() && s.queue.is_empty());
}

#[test]
fn slow_frames_leave_room_for_both_commands_and_probes() {
    let (mut s, c, now) = connected();
    let frame = Duration::from_millis(110);
    assert!(s.buttons(&[key(0x28), key(0x0d)], false));
    assert_eq!(s.tick(Some(SCREEN), now + frame).unwrap()["kind"], "down");
    assert_eq!(probe(&mut s, SCREEN, now + frame * 2), c);
    s.acknowledge(page(c, 1), now + frame * 2);
    assert_eq!(
        s.tick(Some(SCREEN), now + frame * 3).unwrap()["kind"],
        "accept"
    );
}

#[test]
fn probes_and_rate_limit_preserve_order_but_expired_actions_are_dropped() {
    let (mut s, c, now) = connected();
    assert!(s.buttons(&[key(0x26), key(0x28), key(0x0d)], false));
    let first = s.tick(Some(SCREEN), now).unwrap();
    assert_eq!(first["kind"], "up");
    assert_eq!(first["seq"], 1);
    assert!(s.tick(Some(SCREEN), now).is_none());
    assert_eq!(probe(&mut s, SCREEN, now + PROBE), c);
    let second = s.tick(Some(SCREEN), now + PROBE).unwrap();
    assert_eq!(second["kind"], "down");
    assert_eq!(second["seq"], 2);
    // Advance the virtual tick clock without sleeping or relying on scheduler timing.
    let expired = now + Duration::from_millis(400);
    s.queue.front_mut().unwrap().1 = now;
    assert_eq!(probe(&mut s, SCREEN, expired), c);
    assert!(s.tick(Some(SCREEN), expired).is_none());
    assert!(s.queue.is_empty());
    s.touch(Some((0.1, 0.1, true)), Some(1));
    let fresh = probe(&mut s, SCREEN, now + TIMEOUT);
    assert_ne!(fresh, c);
    assert!(!s.active() && s.queue.is_empty() && s.finger.is_none());
}

#[test]
fn a_hold_needs_both_a_stationary_client_release_and_enough_host_time() {
    let (mut s, _, _) = connected();
    let down = Some((0.22, 0.24, true));
    let up = Some((0.22, 0.24, false));
    s.contact(down, None, None);
    s.contact(up, None, Some(950)); // forged or coalesced long press
    assert!(s.queue.is_empty());

    s.contact(down, None, None);
    s.finger.as_mut().unwrap().start -= Duration::from_millis(980);
    s.contact(up, None, None); // slow transport cannot turn a tap into Save
    assert_eq!(s.queue.pop_front().unwrap().0.held_ms, None);

    s.contact(down, None, None);
    s.finger.as_mut().unwrap().start -= Duration::from_millis(980);
    s.contact(Some((0.225, 0.242, false)), None, Some(930));
    let msg = s.tick(Some(SCREEN), Instant::now()).unwrap();
    assert_eq!(msg["held_ms"], 930);
    assert_eq!(msg["kind"], "tap");
    assert_eq!(msg["x"], json!(0.22_f32));
    assert_eq!(msg["y"], json!(0.24_f32));
    s.contact(down, None, None);
    s.finger.as_mut().unwrap().start -= Duration::from_millis(980);
    s.contact(Some((0.22, 0.20, true)), None, None);
    s.contact(up, None, Some(930));
    assert!(s.queue.is_empty());
}

#[test]
fn cue_follows_an_action_only_after_its_own_menu_acknowledges_a_change() {
    use crate::cues::Cue;
    for (keycode, expected) in [(0x28, Cue::Move), (0x0D, Cue::Select), (0x1B, Cue::Back)] {
        let (mut s, challenge, now) = connected();
        let next = page(challenge, 2);
        assert!(s.buttons(&[key(keycode)], false));
        assert_eq!(s.page_cue(&next, now), None);
        let at = now + Duration::from_millis(20);
        assert!(s.next_action(SCREEN.id, at).is_some());
        assert_eq!(s.page_cue(&page(challenge, 1), at), None);
        assert_eq!(s.page_cue(&page(challenge + 1, 2), at), None);
        let mut other = page(challenge, 2);
        other.app = "foreign".into();
        assert_eq!(s.page_cue(&other, at), None);
        assert_eq!(s.page_cue(&next, at + Duration::from_millis(350)), None);
        assert_eq!(s.page_cue(&next, at), Some(expected));
        assert!(s.acknowledge(next, at));
        assert_eq!(s.page_cue(&page(challenge, 3), at), None);
    }
}

#[test]
fn provider_repainting_after_a_tap_drops_new_input_but_keeps_the_receipt() {
    let mut s = Session::default();
    let now = Instant::now();
    s.refresh_provider(Some((12, false)), now);
    assert!(s.buttons(&[key(0x0D)], false));
    assert_eq!(s.poll_provider(12, false, now), 7);
    assert!(s.buttons(&[key(0x1b)], false));
    let later = now + Duration::from_millis(60);
    assert_eq!(s.poll_provider(12, true, later), 0);
    assert_eq!(s.poll_provider(12, false, later), 0);
    assert_eq!(s.provider_cue(12, later), Some(crate::cues::Cue::Select));
    assert_eq!(s.provider_cue(12, now + Duration::from_millis(251)), None);
}

#[test]
fn rejected_held_or_cancelled_provider_actions_have_no_sound() {
    let mut s = Session::default();
    let now = Instant::now();
    s.refresh_provider(Some((7, false)), now);
    s.contact(Some((0.4, 0.5, true)), None, None);
    s.contact(Some((0.4, 0.5, false)), None, Some(1200));
    let at = now + Duration::from_millis(1);
    assert_eq!(s.poll_provider(7, false, at), 0);
    assert_eq!(s.provider_cue(7, at), None);
    assert!(s.buttons(&[key(0x0D)], false));
    assert_eq!(s.poll_provider(7, true, at), 0);
    assert_eq!(s.provider_cue(7, at), None);
    assert!(s.buttons(&[key(0x1b)], false));
    let at = at + Duration::from_millis(50);
    assert_eq!(s.poll_provider(7, false, at), 6);
    assert_eq!(s.provider_cue(8, at), None);
    s.reject_feedback(8);
    assert_eq!(s.provider_cue(7, at), Some(crate::cues::Cue::Back));
    s.reject_feedback(7);
    assert_eq!(s.provider_cue(7, at), None);
    s.cancel();
    assert_eq!(s.provider_cue(7, at), None);
}
