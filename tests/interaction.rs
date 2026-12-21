use pastes::{
    annotation::{Document, Tool},
    geometry::*,
    policy::*,
    watcher::{Stamp, Tracker},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}")
}

#[test]
fn pending_clipboard_payload_is_retried_until_stable() {
    let mut g = Generation::new(10);
    assert!(!g.pending(10));
    assert!(g.pending(11));
    assert!(!g.acknowledge(11, 11, false));
    assert!(g.pending(11));
    assert!(!g.acknowledge(11, 12, true));
    assert!(g.pending(12));
    assert!(g.acknowledge(12, 12, true));
    assert!(!g.pending(12));
}
#[test]
fn self_writes_only_suppress_one_generation() {
    let mut g = Generation::new(0);
    g.own(1);
    assert!(!g.pending(1));
    g.own(2);
    assert!(g.pending(3));
    assert!(g.acknowledge(3, 3, true));
    assert!(!g.pending(3));
    g.own(4);
    g.own(5);
    assert!(!g.pending(5));
    assert!(g.pending(6));
}
#[test]
fn clipboard_filters_privacy_and_file_types() {
    for marker in PRIVATE_TYPES {
        assert!(private(marker))
    }
    assert!(!private("public.rtf"));
    assert!(image_path(Path::new("导入.HEIC")));
    assert!(movie_path(Path::new("x.MOV")));
    assert!(!image_path(Path::new("thumbnails.png/普通文件.pdf")));
    assert!(!movie_path(Path::new("film.mp4.txt")));
}
fn selection(focus: &mut Focus, generation: isize) -> PendingPaste {
    focus.observe(91, 89);
    PendingPaste {
        intent: focus.begin().unwrap(),
        generation,
        started: std::time::Instant::now(),
    }
}
fn check_paste(
    focus: &mut Focus,
    p: PendingPaste,
    front: i32,
    generation: isize,
    free: bool,
    ms: u64,
) -> PasteStep {
    focus.poll(
        p,
        front,
        89,
        generation,
        free,
        p.started + Duration::from_millis(ms),
    )
}
#[test]
fn auto_paste_is_bound_to_the_user_chosen_process_and_generation() {
    let mut focus = Focus::default();
    focus.observe(89, 89);
    focus.observe(0, 89);
    assert!(focus.begin().is_none());
    let p = selection(&mut focus, 50);
    assert_eq!(
        check_paste(&mut focus, p, 91, 51, true, 40),
        PasteStep::Cancel
    );
    assert_eq!(
        check_paste(&mut focus, p, 91, 50, true, 60),
        PasteStep::Cancel
    );
    let first = selection(&mut focus, 51);
    let second = selection(&mut focus, 52);
    assert_eq!(
        check_paste(&mut focus, first, 91, 51, true, 40),
        PasteStep::Cancel
    );
    assert_eq!(
        check_paste(&mut focus, second, 91, 52, true, 40),
        PasteStep::Deliver
    );
    assert_eq!(
        check_paste(&mut focus, second, 91, 52, true, 60),
        PasteStep::Cancel
    );
}
#[test]
fn paste_waits_for_the_target_and_for_search_or_modifiers_to_release() {
    let mut focus = Focus::default();
    let p = selection(&mut focus, 12);
    focus.observe(89, 89);
    for (ms, front, free) in [
        (1, 91, true),
        (30, 89, true),
        (90, 0, true),
        (475, 91, false),
    ] {
        assert_eq!(
            check_paste(&mut focus, p, front, 12, free, ms),
            PasteStep::Wait
        );
    }
    assert_eq!(
        check_paste(&mut focus, p, 91, 12, true, 520),
        PasteStep::Deliver
    );
    assert_eq!(
        check_paste(&mut focus, p, 91, 12, true, 560),
        PasteStep::Cancel
    );
}
#[test]
fn paste_does_not_follow_a_different_app_even_when_the_first_app_returns() {
    let mut focus = Focus::default();
    let p = selection(&mut focus, 55);
    focus.observe(93, 89);
    focus.observe(91, 89);
    assert!(!focus.current(p.intent));
    let p = selection(&mut focus, 56);
    assert_eq!(
        check_paste(&mut focus, p, 93, 56, true, 4),
        PasteStep::Cancel
    );
    assert_eq!(
        check_paste(&mut focus, p, 91, 56, true, 45),
        PasteStep::Cancel
    );
    let p = selection(&mut focus, 57);
    focus.cancel();
    assert_eq!(
        check_paste(&mut focus, p, 91, 57, true, 60),
        PasteStep::Cancel
    );
}
#[test]
fn stalled_activation_or_a_late_run_loop_cannot_trigger_a_delayed_paste() {
    let mut focus = Focus::default();
    for (front, free) in [(0, false), (89, false), (91, false), (91, true)] {
        let p = selection(&mut focus, 73);
        assert_eq!(
            check_paste(&mut focus, p, front, 73, free, 800),
            PasteStep::TimedOut
        );
        assert_eq!(
            check_paste(&mut focus, p, 91, 73, true, 810),
            PasteStep::Cancel
        );
    }
}
#[test]
fn modifier_labels_and_function_keys() {
    assert_eq!(
        Binding::defaults(false).map(Binding::label),
        ["⌘⇧V", "⌥⌃T", "⌥⌃S", "⌥⌃O"]
    );
    assert_eq!(
        Binding::defaults(true).map(Binding::label),
        ["⌘⌥⇧V", "⌥⌃⇧T", "⌥⌃⇧S", "⌥⌃⇧O"]
    );
    for (code, name) in [
        (36, "↩"),
        (123, "←"),
        (49, "Space"),
        (100, "F8"),
        (90, "F20"),
    ] {
        assert_eq!(Binding { code, mods: 0 }.label(), name)
    }
    assert_eq!(
        Binding {
            code: 9,
            mods: CMD | SHIFT | CTRL | ALT
        }
        .label(),
        "⌘⌥⌃⇧V"
    );
    for code in [
        122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
    ] {
        assert!(
            Binding { code, mods: 0 }
                .validate(&Binding::defaults(false), 0)
                .is_ok()
        )
    }
}
#[test]
fn remaining_shortcuts_keep_their_saved_keys_and_release_the_desktop_binding() {
    assert_eq!(
        PREFIX,
        [
            "hotkey",
            "captureShortcut",
            "nativeScreenshotShortcut",
            "selectScreenText"
        ]
    );
    for dev in [false, true] {
        let keys = Binding::defaults(dev);
        let old = Binding {
            code: 45,
            mods: CTRL | ALT | CMD | if dev { SHIFT } else { 0 },
        };
        assert!(!keys.contains(&old));
        assert!(old.validate(&keys, 0).is_ok());
        assert_eq!(keys[3].code, 31);
    }
}
#[test]
fn reject_reserved_and_duplicate_combinations() {
    let keys = Binding::defaults(false);
    let check = |code, mods| Binding { code, mods }.validate(&keys, 1);
    assert_eq!(check(9, 0), Err(Conflict::Invalid));
    assert_eq!(check(9, CMD), Err(Conflict::Reserved));
    assert_eq!(check(20, CMD | SHIFT), Err(Conflict::Reserved));
    assert_eq!(check(9, CMD | SHIFT), Err(Conflict::Duplicate));
    assert_eq!(check(128, CTRL), Err(Conflict::Invalid));
    assert!(check(17, CTRL | ALT).is_ok());
    assert!(check(1, CTRL).is_ok());
}
#[test]
fn coordinate_transform_on_offset_and_mixed_scale_screens() {
    let monitor = rect(-1440., 250., 1440., 900.);
    let selection = rect(-1330., 330., 530., 360.);
    assert_eq!(
        crop(selection, monitor, pt(2880., 1800.)),
        Some(rect(220., 920., 1060., 720.))
    );
    assert_eq!(
        crop(selection, monitor, pt(1440., 900.)),
        Some(rect(110., 460., 530., 360.))
    );
    assert_eq!(
        crop(monitor, monitor, pt(2160., 1350.)),
        Some(rect(0., 0., 2160., 1350.))
    );
    assert_eq!(
        crop(rect(-1490., 1110., 100., 90.), monitor, pt(2880., 1800.)),
        Some(rect(0., 0., 100., 80.))
    );
    assert_eq!(
        crop(rect(-1350., 300., 2., 1.), monitor, pt(2880., 1800.)),
        None
    );
    assert_eq!(
        crop(
            rect(0.1, 3.2, 6.4, 4.9),
            rect(0., 0., 20., 20.),
            pt(40., 40.)
        ),
        Some(rect(0., 23., 13., 11.))
    );
}
#[test]
fn all_eight_handles_scale_against_their_opposites() {
    let r = rect(4., 10., 56., 120.);
    for (i, point) in r.handles().into_iter().enumerate() {
        assert_eq!(r.handle(point, 2.), Some(i));
        let resized = r.resize(i, point + pt(3., 2.));
        let opposite = (i + 4) % 8;
        assert_eq!(resized.handles()[opposite], r.handles()[opposite]);
        assert!(resized.w > 0. && resized.h > 0.)
    }
    assert_eq!(
        r.shift(pt(250., 100.)).inside(rect(0., 0., 200., 200.)),
        rect(144., 80., 56., 120.)
    );
}
#[test]
fn image_origin_rejects_stale_or_unrelated_rectangles() {
    let displays = [rect(0., 0., 1800., 1200.), rect(-1200., -400., 1200., 900.)];
    let origin = |p, s| image_origin(p, s, 1200., pt(1024., 512.), &displays);
    assert_eq!(
        origin(pt(-1000., 960.), pt(600., 300.)),
        Some(rect(-1000., -60., 600., 300.))
    );
    for (p, s) in [
        (pt(0., 0.), pt(2., 1.)),
        (pt(0., 10.), pt(400., 400.)),
        (pt(3000., 0.), pt(120., 60.)),
        (pt(f64::NAN, 0.), pt(120., 60.)),
    ] {
        assert_eq!(origin(p, s), None)
    }
}
#[test]
fn sparse_groups_are_centered_and_overflow_can_scroll() {
    let mut l = ShelfLayout {
        width: 1000.,
        count: 3,
        adaptive: true,
        scroll: 0.,
    };
    close(l.center_x(1), 500.);
    close(l.overflow(), 0.);
    l.count = ShelfLayout::capacity(l.width);
    close(l.center_x(0), 100.);
    close(l.center_x(l.count - 1), 900.);
    l.count = 16;
    assert!(l.overflow() > 0.);
    close(l.center_x(15), 900.);
    l.scroll = f64::MAX;
    close(l.center_x(0), 100.);
    let c = l.card(0, 210., pt(120., 360.));
    close(c.w / c.h, 1. / 3.);
}
#[test]
fn preview_prefers_original_resolution_and_never_leaves_display() {
    let screen = rect(-1120., 70., 1120., 710.);
    let card = rect(-1119., 640., 80., 100.);
    let small = preview_rect(pt(100., 70.), card, screen).unwrap();
    assert_eq!(small.size(), pt(100., 70.));
    let big = preview_rect(pt(4000., 2000.), card, screen).unwrap();
    assert_eq!(big.clip(screen), big);
    close(big.w / big.h, 2.);
    assert!(big.top() < card.y);
    assert!(preview_rect(pt(0., 0.), card, screen).is_none());
}

#[test]
fn zoom_accumulates_subpixel_deltas_and_preserves_pointer() {
    let mut actual = rect(-734., 135., 320., 180.);
    let base = actual;
    let anchor = pt(-660., 228.);
    let mut z = Zoom::new(actual);
    for _ in 0..80 {
        let q = z.changed(actual, 0.0004, anchor);
        close((anchor.x - base.x) / base.w, (anchor.x - q.x) / q.w);
        close((anchor.y - base.y) / base.h, (anchor.y - q.y) / q.h);
        actual = rect(q.x.round(), q.y.round(), q.w.round(), q.h.round());
        z.commit(actual);
    }
    assert!(actual.w > base.w + 8.);
    let upper = z.changed(actual, 90., anchor);
    z.commit(upper);
    close(z.scale, 4.);
    let next = z.changed(upper, -0.05, anchor);
    z.commit(next);
    close(z.scale, 3.8);
    assert!(next.w < upper.w);
    let lower = z.changed(next, -0.998, anchor);
    z.commit(lower);
    close(lower.h, 24.);
    close(lower.w / lower.h, base.w / base.h);
    for bad in [-1., -1.4, f64::NAN, f64::INFINITY, 0.] {
        assert_eq!(z.changed(lower, bad, anchor), lower)
    }
}
#[test]
fn zoom_resumes_at_manually_moved_window_and_clamps_tiny_images() {
    let r = rect(0., 0., 220., 490.);
    let mut z = Zoom::new(r);
    let moved = r.shift(pt(-900., -550.));
    let q = z.changed(moved, 0.1, moved.center());
    close(q.center().x, moved.center().x);
    close(q.center().y, moved.center().y);
    close(q.w, 242.);
    let tiny = rect(0., 0., 2., 3.);
    let mut z = Zoom::new(tiny);
    assert_eq!(z.minimum(), 4.);
    assert!(z.changed(tiny, 0.01, tiny.center()).w <= 8.);
}
fn square() -> Document {
    let mut d = Document::default();
    d.tool = Tool::Rectangle;
    assert!(d.begin(pt(100., 80.), 3.));
    d.update(pt(10., 20.));
    d.finish();
    d.tool = Tool::Select;
    d
}
#[test]
fn annotation_has_one_undo_per_gesture_and_new_edits_clear_redo() {
    let mut d = square();
    let original = rect(10., 20., 90., 60.);
    assert_eq!(d.marks[0].bounds(), original);
    assert!(d.begin(original.center(), 3.));
    for i in 0..10 {
        d.update(original.center() + pt(i as f64, 3.));
    }
    d.finish();
    let moved = original.shift(pt(9., 3.));
    assert_eq!(d.marks[0].bounds(), moved);
    assert!(d.begin(moved.origin(), 4.));
    d.update(pt(2., 8.));
    d.finish();
    assert_eq!(d.marks[0].bounds(), rect(2., 8., 107., 75.));
    d.undo();
    assert_eq!(d.marks[0].bounds(), moved);
    d.undo();
    assert_eq!(d.marks[0].bounds(), original);
    d.redo();
    assert_eq!(d.marks[0].bounds(), moved);
    d.add_text(pt(50., 10.), "保留文字".into(), 24.);
    assert!(!d.can_redo());
    d.delete();
    assert_eq!(d.marks.len(), 1);
    d.undo();
    assert_eq!(d.marks[1].text, "保留文字");
}
#[test]
fn text_revision_is_a_single_undo_step_and_preserves_stacking() {
    let mut d = square();
    let frame = rect(127., 52., 225., 44.);
    d.commit_text(None, frame, "文字 🦆".into(), 3);
    d.commit_text(None, rect(10., 60., 36., 18.), "Top".into(), 0);
    let original = d.marks.clone();
    let revision = rect(128., 51., 297., 52.);
    d.commit_text(Some(1), revision, "已修改".into(), 7);
    assert_eq!(d.marks.len(), 3);
    assert_eq!(d.marks[1].text, "已修改");
    assert_eq!(d.marks[1].bounds(), revision);
    assert_eq!(d.marks[1].color, 7);
    assert_eq!(d.marks[2], original[2]);
    assert_eq!(d.selected, Some(1));
    let changed = d.marks.clone();
    d.undo();
    assert_eq!(d.marks, original);
    d.redo();
    assert_eq!(d.marks, changed);
}
#[test]
fn invalid_text_edits_leave_shapes_and_redo_untouched() {
    let mut d = square();
    let r = rect(28., 12., 300., 30.);
    d.commit_text(None, r, "First".into(), 0);
    d.commit_text(Some(1), r, "Second".into(), 1);
    d.undo();
    let old = d.marks.clone();
    d.commit_text(Some(0), r, "This is a rectangle".into(), 2);
    d.commit_text(Some(12), r, "Missing label".into(), 2);
    d.commit_text(Some(1), r, "  \t ".into(), 2);
    d.commit_text(None, r, " ".into(), 2);
    d.commit_text(None, r, "Bad color".into(), 80);
    d.commit_text(None, rect(f64::NAN, 0., 1., 1.), "Bad frame".into(), 2);
    assert_eq!(d.marks, old);
    assert!(d.can_redo());
    d.redo();
    assert_eq!(d.marks[1].text, "Second");
}
#[test]
fn annotation_cancellation_and_continuous_style_changes() {
    let mut d = square();
    let before = d.marks.clone();
    d.begin_style();
    for w in 1..=30 {
        d.set_style(4, w as f64)
    }
    d.finish();
    assert_eq!(d.marks[0].width, 30.);
    d.undo();
    assert_eq!(d.marks, before);
    assert!(d.can_redo());
    d.tool = Tool::Ellipse;
    d.begin(pt(2., 9.), 1.);
    d.update(pt(200., 400.));
    d.cancel();
    assert_eq!(d.marks, before);
    assert!(d.can_redo());
    d.begin(pt(15., 15.), 1.);
    d.finish();
    assert_eq!(d.marks, before);
    d.undo();
    assert!(d.marks.is_empty());
}
#[test]
fn line_and_pen_hit_testing_uses_actual_segments() {
    let mut d = Document::default();
    d.tool = Tool::Arrow;
    d.begin(pt(0., 0.), 2.);
    d.update(pt(100., 100.));
    d.finish();
    assert_eq!(d.hit(pt(50., 52.), 4.), Some(0));
    assert_eq!(d.hit(pt(50., 15.), 4.), None);
    d.tool = Tool::Pen;
    d.begin(pt(0., 10.), 2.);
    d.update(pt(30., 80.));
    d.update(pt(60., 0.));
    d.finish();
    assert_eq!(d.hit(pt(30., 80.), 2.), Some(1));
    assert_eq!(d.marks[1].bounds(), rect(0., 0., 60., 80.));
    d.marks[1].resize(rect(10., 20., 120., 160.));
    assert_eq!(d.marks[1].bounds(), rect(10., 20., 120., 160.));
}
#[test]
fn screenshot_watcher_waits_for_stability_and_acknowledgement() {
    let mut tracker = Tracker::default();
    let file = PathBuf::from("截图.png");
    let scan = |size| {
        HashMap::from([(
            file.clone(),
            Stamp {
                size,
                modified: SystemTime::UNIX_EPOCH + Duration::from_secs(size),
            },
        )])
    };
    for n in [0, 0, 128, 640] {
        assert!(tracker.scan(scan(n)).is_empty());
    }
    let a = tracker.scan(scan(640));
    assert_eq!(a.len(), 1);
    assert_eq!(tracker.scan(scan(640)), a);
    tracker.ack(file.clone(), a[0].1);
    assert!(tracker.scan(scan(640)).is_empty());
    assert!(tracker.scan(scan(800)).is_empty());
    let b = tracker.scan(scan(800));
    assert_eq!(b.len(), 1);
    tracker.ack(file.clone(), a[0].1);
    assert_eq!(tracker.scan(scan(800)), b);
    tracker.ack(file.clone(), b[0].1);
    assert!(tracker.scan(HashMap::new()).is_empty());
    assert!(tracker.scan(scan(800)).is_empty());
    assert_eq!(tracker.scan(scan(800)), b);
}

#[test]
#[cfg(target_os = "macos")]
fn mac_scan_requires_capture_metadata_and_skips_links_and_preexisting_items() -> pastes::Result<()>
{
    use std::{fs, os::unix::fs::symlink, process::Command};
    let dir = std::env::temp_dir().join(format!("Pastes-Watcher-{}", pastes::id()));
    fs::create_dir(&dir)?;
    let mark = |p: &Path| {
        assert!(
            Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.metadata:kMDItemIsScreenCapture", "1"])
                .arg(p)
                .status()
                .unwrap()
                .success()
        )
    };
    let old = dir.join("old.png");
    fs::write(&old, b"old")?;
    mark(&old);
    std::thread::sleep(Duration::from_millis(25));
    let start = SystemTime::now();
    std::thread::sleep(Duration::from_millis(25));
    let new = dir.join("Screenshot.PNG");
    fs::write(&new, b"fresh")?;
    mark(&new);
    fs::write(dir.join("photo.png"), b"skip")?;
    symlink(&new, dir.join("linked.png"))?;
    for n in [".hidden.png", "video.mov", "fake.txt"] {
        let p = dir.join(n);
        fs::write(&p, b"ignored")?;
        mark(&p);
    }
    let files = pastes::watcher::scan(&dir, start, &dir.join("CaptureInbox"))?;
    assert_eq!(files.len(), 1);
    assert_eq!(files[&new.canonicalize()?].size, 5);
    fs::remove_dir_all(&dir)?;
    Ok(())
}
#[test]
fn watcher_allows_only_its_own_legacy_private_inbox() {
    let root = Path::new("/Users/sample/Library/Application Support");
    let legacy = root.join("com.pastes.app.pastes/CaptureInbox");
    assert!(pastes::watcher::permitted(&legacy, &legacy));
    assert!(pastes::watcher::permitted(
        Path::new("/Users/sample/Desktop"),
        &legacy
    ));
    for private in [
        root.join("OtherApp"),
        root.join("com.pastes.app.pastes/CaptureInbox-copy"),
    ] {
        assert!(!pastes::watcher::permitted(&private, &legacy));
    }
}
#[test]
fn transparent_shelf_gaps_only_consume_input_if_scrolling() {
    let bounds = rect(-1440., 0., 1440., 210.);
    let items = [
        (rect(-1080., 95., 140., 90.), true),
        (rect(-905., 75., 100., 110.), true),
        (rect(10., 12., 120., 185.), true),
        (rect(-60., -25., 40., 40.), false),
    ];
    for scroll in [false, true] {
        let r = ShelfRegion::new(bounds, items, 234., scroll);
        assert!(r.keeps_open(pt(-980., 230.)));
        assert!(!r.receives(pt(-980., 230.)));
        assert!(r.receives(pt(-1065., 152.)));
        assert!(r.keeps_open(pt(-920., 111.)));
        assert_eq!(r.receives(pt(-920., 111.)), scroll);
        assert!(r.receives(pt(-46., 10.)));
        assert!(!r.receives(pt(-46., -2.)));
        assert!(!r.keeps_open(pt(-970., 46.)));
        assert!(!r.receives(pt(-970., 46.)));
        assert!(!r.keeps_open(pt(140., 100.)));
    }
}
#[test]
fn empty_shelf_button_and_lower_margin_are_distinct() {
    let region = ShelfRegion::new(
        rect(0., 0., 1440., 210.),
        [
            (rect(620., 145., 200., 30.), false),
            (rect(1370., 12., 32., 32.), false),
        ],
        235.,
        false,
    );
    assert!(region.keeps_open(pt(720., 220.)));
    assert!(region.receives(pt(720., 163.)));
    assert!(!region.receives(pt(720., 30.)));
    assert!(region.receives(pt(1380., 30.)));
    assert!(!region.keeps_open(pt(720., 32.)));
}

#[test]
fn debug_pasteboard_is_limited_to_its_own_namespace() {
    assert!(debug_board("com.pastes.paste-debug.test_1-2"));
    for name in [
        "",
        "NSGeneralPboard",
        "com.pastes.paste-debug.",
        "com.pastes.paste-debug.换行",
        "com.pastes.paste-debug.name\n",
        "com.pastes.paste-debug.test/x",
    ] {
        assert!(!debug_board(name));
    }
    let prefix = "com.pastes.paste-debug.";
    let limit = format!("{prefix}{}", "x".repeat(255 - prefix.len()));
    assert!(debug_board(&limit));
    assert!(!debug_board(&format!("{limit}y")));
}
