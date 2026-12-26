use super::*;

fn open(side: bool) -> View {
    let mut v = View::default();
    v.rotate(side);
    v.opened();
    v
}

#[test]
fn direct_targets_commit_once_and_keep_focus_on_return() {
    for (side, centers) in [
        (false, [(256, 280), (256, 476), (256, 672), (256, 868)]),
        (true, [(266, 200), (758, 200), (266, 390), (758, 390)]),
    ] {
        let mut v = open(side);
        let (bx, by) = centers[LOCKED];
        for (i, &(x, y)) in centers[..LOCKED].iter().enumerate() {
            let before = v.revision;
            v.tap(before, x, y);
            assert!(v.detail && v.revision > before);
            assert_eq!(v.selected, i);
            let detail = v;
            v.tap(before, bx, by);
            v.tap(v.revision, x, y);
            assert_eq!(v, detail, "stale layout or tap outside Back");
            v.tap(v.revision, bx, by);
            assert!(!v.detail && v.revision > detail.revision);
            assert_eq!(v.selected, i);
        }
    }
}

#[test]
fn gaps_corners_locked_and_outside_do_nothing() {
    for (side, points) in [
        (
            false,
            [(256, 378), (32, 200), (256, 868), (8, 280), (512, 1024)],
        ),
        (
            true,
            [(512, 200), (524, 120), (758, 390), (266, 295), (1024, 512)],
        ),
    ] {
        let mut v = open(side);
        let before = v;
        for (x, y) in points {
            v.tap(v.revision, x, y);
            assert_eq!(v, before);
        }
    }
}

#[test]
fn rotation_and_reopen_deactivate_previous_targets() {
    let mut v = open(false);
    let portrait = v.revision;
    v.rotate(true);
    let landscape = v;
    v.tap(portrait, 266, 200);
    assert_eq!(v, landscape);
    v.open = false;
    v.tap(landscape.revision, 266, 200);
    assert!(!v.detail);
    v.opened();
    let current = v;
    v.tap(landscape.revision, 266, 200);
    assert_eq!(v, current);
}

#[test]
fn physical_controls_follow_the_grid_and_close_only_at_the_top() {
    let mut v = open(false);
    assert!(v.key(PRESS_DOWN));
    assert_eq!(v.selected, 1);
    v.rotate(true);
    let city = v;
    v.key(PRESS_DOWN);
    v.key(PRESS_UP);
    assert_eq!(v, city, "do not enter the locked cell or wrap rows");
    v.key(PRESS_LEFT);
    v.key(PRESS_DOWN);
    v.key(PRESS_RIGHT);
    assert_eq!(v.selected, 2);
    v.key(PRESS_ACCEPT);
    assert!(v.detail);
    assert!(v.key(PRESS_BACK));
    assert!(!v.detail);
    assert!(!v.key(PRESS_BACK));
}

#[test]
fn opaque_frames_in_both_orientations_reflect_the_selected_card() {
    assert_eq!(picture::icon().len(), 128 * 128 * 4);
    for side in [false, true] {
        let mut v = open(side);
        let frame = v.render();
        assert_eq!(frame.len(), 512 * 1024 * 4);
        assert!(frame.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        v.key(PRESS_RIGHT);
        let city = v.render();
        assert!(frame != city, "selection should change the highlight");
        v.key(PRESS_ACCEPT);
        let detail = v.render();
        assert_eq!(detail.len(), frame.len());
        assert!(detail != city, "detail page should replace the list");
        v.key(PRESS_BACK);
        assert!(v.render() == city, "Back should restore the selected card");
    }
}
