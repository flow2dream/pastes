//! Explicitly isolated smoke checks. Uses a unique pasteboard and synthetic data only.
use super::*;
use pastes::{history::Summary, storage::Snapshot};
/// Sanity checks on the real display lists, before rendering any test PNG.
pub(super) fn check_drawing(s: &Scene) {
    use draw::Paint;
    let mut depth = 0;
    for op in &s.ops {
        match op {
            Paint::Clip(..) | Paint::Rotate(..) | Paint::Shadow(..) => depth += 1,
            Paint::Pop => {
                assert!(depth > 0, "Unbalanced drawing state");
                depth -= 1;
            }
            Paint::Icon(r, name, _) => {
                assert!(r.w > 0. && r.h > 0.);
                assert!(
                    NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)
                        .is_some(),
                    "Unknown symbol {name}"
                );
            }
            Paint::Glass(r, radius, _, _) => {
                assert!(r.w > 0. && r.h > 0. && *radius <= r.w.min(r.h) / 2.);
            }
            _ => {}
        }
    }
    assert_eq!(depth, 0);
}
/// Verify the transparent cutouts in the cached view at the actual backing
/// scale. The native shadow and host clip are checked in Window::check_layout.
pub(super) fn check_panel_corners(image: &NSBitmapImageRep, bounds: Rect) {
    assert!(image.hasAlpha());
    let (w, h) = (image.pixelsWide(), image.pixelsHigh());
    let scale = pt(w as f64 / bounds.w, h as f64 / bounds.h);
    let radius = panels::PANEL_RADIUS;
    for y in 0..(radius * scale.y).ceil() as isize {
        for x in 0..(radius * scale.x).ceil() as isize {
            let dx = radius - (x as f64 + 0.5) / scale.x;
            let dy = radius - (y as f64 + 0.5) / scale.y;
            // Exclude the antialiased edge of the rounded stroke.
            if dx.hypot(dy) <= radius + 1. {
                continue;
            }
            for (i, j) in [
                (x, y),
                (w - 1 - x, y),
                (x, h - 1 - y),
                (w - 1 - x, h - 1 - y),
            ] {
                let alpha = image
                    .colorAtX_y(i, j)
                    .expect("corner pixel")
                    .alphaComponent();
                assert_eq!(alpha, 0., "visible pixel outside panel arc at ({i}, {j})");
            }
        }
    }
}
fn check_action(w: &Window, cmd: &Cmd) -> Rect {
    let r = w
        .view
        .rect(cmd)
        .unwrap_or_else(|| panic!("Missing {cmd:?}"));
    assert!(r.w > 0. && r.h > 0. && w.bounds().contains(r.center()));
    assert_eq!(w.view.hit(r.center()).as_ref(), Some(cmd));
    let root = w.panel.contentView().expect("window host");
    let hit = root.hitTest(np(r.center())).expect("native hit target");
    if *cmd == Cmd::SetShelf {
        assert_eq!(
            hit.downcast_ref::<NSTextField>()
                .expect("shelf input target")
                .tag(),
            ui::SHELF_LIMIT_TAG
        );
    } else {
        assert!(
            hit.downcast_ref::<ui::Canvas>().is_some(),
            "Glass blocked {cmd:?}"
        );
    }
    r
}
/// Cover the photographed state as well as transitions into and out of it.
fn check_short_history(dir: &Path, p: &Prefs) -> Result<()> {
    let mut h = panels::HistoryPanel::new();
    let mut snap = Snapshot::default();
    let thumbs = panels::Thumbs::default();
    for (i, content) in [
        "周六下午三点，在湖边见。",
        "周末野餐清单\n野餐垫、保温杯、苹果和鲜花。",
        "从东门出发，沿湖走到松林。",
        "明天记得带上相机",
    ]
    .iter()
    .enumerate()
    {
        snap.history.push(Summary {
            info: Default::default(),
            ocr: None,
            id: format!("short-{i}"),
            content: (*content).to_owned(),
            files: None,
            image: false,
            pinned: false,
            rich: false,
            timestamp: 1725315180. - i as f64 * 405.,
        });
    }
    let f = rr(ui::active_screen().visibleFrame()).inset(6.);
    let origin = pt(
        f.center().x - h.win.bounds().w / 2.,
        f.top() - h.win.bounds().h,
    );
    h.win.panel.setFrameOrigin(np(origin));
    h.needs_paste_access = true;
    h.render(p, &snap, &thumbs, "");
    let initial = h.win.frame();
    let anchor = rr(h.search.frame()).center() + h.win.frame().origin();
    if f.h >= 459. {
        assert_eq!(initial.h, 459.);
        assert_eq!(h.maximum, 0.);
        let mut last = None;
        for item in &snap.history {
            let paste = check_action(&h.win, &Cmd::Paste(item.id.clone()));
            let pin = check_action(&h.win, &Cmd::PinHistory(item.id.clone()));
            let delete = check_action(&h.win, &Cmd::DeleteHistory(item.id.clone()));
            assert!(pin.right() <= delete.x);
            assert!(paste.contains(pin.center()) && paste.contains(delete.center()));
            if let Some(previous) = last {
                assert_eq!(paste.top(), previous);
            }
            last = Some(paste.y);
        }
        let action = check_action(&h.win, &Cmd::AutoPaste);
        assert!((10.0..=20.).contains(&(last.unwrap() - action.top())));
    }
    h.win.snapshot(&dir.join("history-four.png"))?;
    h.needs_paste_access = false;
    h.render(p, &snap, &thumbs, "");
    assert_eq!(initial, h.win.frame());
    assert!(h.win.view.rect(&Cmd::AutoPaste).is_none());
    for (query, expected) in [
        ("野餐垫", Some("short-1")),
        ("山顶", None),
        ("", Some("short-0")),
    ] {
        h.search.setStringValue(&ns(query));
        assert!(h.check_query());
        h.render(p, &snap, &thumbs, "");
        h.win.check_layout();
        assert_eq!(h.first.as_deref(), expected);
        assert_eq!(h.scroll, 0.);
        assert_eq!(h.win.frame().top(), initial.top());
        let current = rr(h.search.frame()).center() + h.win.frame().origin();
        assert!(anchor.distance(current) < 1., "moving search field");
        if let Some(id) = expected {
            check_action(&h.win, &Cmd::Paste(id.to_owned()));
        }
        if !query.is_empty() {
            check_action(&h.win, &Cmd::ClearSearch);
        }
    }
    assert_eq!(initial, h.win.frame());
    h.win.snapshot(&dir.join("history-restored.png"))?;
    check_action(&h.win, &Cmd::TogglePicks);
    h.picks.start();
    for i in [2, 0, 3] {
        h.choose(&snap, &format!("short-{i}"), false)?;
    }
    h.render(p, &snap, &thumbs, "");
    check_action(&h.win, &Cmd::SubmitPicks);
    h.win.snapshot(&dir.join("history-picked.png"))?;
    h.picks.stop();
    h.render(p, &snap, &thumbs, "");
    assert_eq!(
        snap.history[1].content,
        "周末野餐清单\n野餐垫、保温杯、苹果和鲜花。"
    );
    // A long group containing mixed row heights must scroll to its last item.
    for i in 4..64 {
        let mut item = snap.history[i % 4].clone();
        item.id = format!("short-{i}");
        snap.history.push(item);
    }
    snap.history[0].pinned = true;
    h.invalidate();
    h.scroll = 1_000_000.;
    h.render(p, &snap, &thumbs, "");
    assert!(h.maximum > 0. && h.scroll == h.maximum);
    check_action(&h.win, &Cmd::Paste("short-63".into()));
    assert!(h.win.view.rect(&Cmd::Paste("short-0".into())).is_none());
    assert_eq!(h.win.view.hit(pt(177., 27.)), None);
    println!(
        "Four-item history, permission footer, stable search, mixed heights and scrolling passed"
    );
    Ok(())
}
/// Stable sample names and sizes. No directory scan or real user history.
pub(super) fn file_samples() -> Result<Snapshot> {
    let root = Temp(std::env::temp_dir().join(format!("Pastes-files-{}", pastes::id())));
    std::fs::create_dir(&root.0)?;
    let mut snap = Snapshot::default();
    let mut add = |names: &[(&str, u64)]| -> Result<()> {
        let mut paths = vec![];
        for &(name, size) in names {
            let file = root.0.join(name);
            if size == 0 {
                std::fs::create_dir(&file)?;
            } else {
                std::fs::File::create(&file)?.set_len(size)?;
            }
            paths.push(file);
        }
        let files = FileSelection::capture(paths)?;
        let i = snap.history.len();
        snap.history.push(Summary {
            info: Default::default(),
            ocr: None,
            id: format!("finder-{i}"),
            content: files.path_text(),
            files: Some(files),
            image: false,
            rich: false,
            pinned: i == 0,
            timestamp: 1725345180. - i as f64 * 405.,
        });
        Ok(())
    };
    add(&[("海边拍摄素材", 0)])?;
    add(&[("日落延时.mov", 186_000_000)])?;
    add(&[("拍摄计划.pdf", 2_420_000)])?;
    add(&[
        ("封面.png", 240_000),
        ("字幕.srt", 9000),
        ("花絮.mp4", 5_500_000),
    ])?;
    add(&[("海浪声.m4a", 4_760_000)])?;
    add(&[("交付素材.zip", 35_450_000)])?;
    Ok(snap)
}
fn check_file_history(dir: &Path) -> Result<()> {
    let snap = file_samples()?;
    let mut p = Prefs::load(true);
    p.enabled = true;
    p.images = system::ImageVisibility::HideAll;
    let mut h = panels::HistoryPanel::new();
    let thumbs = panels::Thumbs::default();
    h.render(&p, &snap, &thumbs, "");
    h.win.snapshot(&dir.join("history-files.png"))?;
    assert!(h.missing.is_empty());
    for (query, index) in [
        ("文件夹", 0),
        ("mov", 1),
        (".PdF", 2),
        ("花絮", 3),
        ("字幕", 3),
        ("Audio", 4),
        ("压缩包", 5),
        ("视频", 1),
    ] {
        h.search.setStringValue(&ns(query));
        assert!(h.check_query());
        h.render_with_theme(&p, &snap, &thumbs, "", Theme::new(true, false, false));
        let key = &snap.history[index].id;
        assert_eq!(h.first.as_ref(), Some(key));
        check_action(&h.win, &Cmd::CopyHistory(key.clone()));
    }
    check_action(&h.win, &Cmd::CopyHistory("finder-3".into()));
    h.win.snapshot(&dir.join("history-files-search.png"))?;
    println!("Finder history: filename, secondary selection, extension and type search passed");
    Ok(())
}
fn check_controls(dir: &Path) -> Result<()> {
    for cmd in [
        Cmd::SearchHistory,
        Cmd::Shot,
        Cmd::Shelf,
        Cmd::Import,
        Cmd::Settings,
        Cmd::Quit,
        Cmd::LogShow,
        Cmd::Paste(String::new()),
        Cmd::AddFilesToShelf(String::new()),
        Cmd::RevealMedia(String::new()),
        Cmd::CopyPaths(String::new()),
        Cmd::RevealFiles(String::new()),
        Cmd::CopyFloat,
        Cmd::MediaPin(String::new()),
        Cmd::Destroy,
        Cmd::Remove(String::new(), Remove::Left),
        Cmd::Remove(String::new(), Remove::Right),
        Cmd::Float(String::new()),
        Cmd::EditFloat,
        Cmd::Open(String::new()),
        Cmd::Export(String::new()),
        Cmd::Undo,
    ] {
        let name = runtime::menu_symbol(&cmd).expect("menu icon");
        assert!(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None).is_some(),
            "Missing menu symbol {name}"
        );
    }
    let mut p = Prefs::load(true);
    let mut h = panels::HistoryPanel::new();
    let mut settings = panels::Settings::new();
    // Check the actual AppKit properties without starting a network update.
    assert_eq!(settings.win.panel.level(), NSNormalWindowLevel);
    assert!(!settings.win.panel.isFloatingPanel());
    assert!(h.win.panel.isFloatingPanel());
    assert!(h.win.panel.level() > settings.win.panel.level());
    let empty = Snapshot::default();
    let thumbs = panels::Thumbs::default();
    h.render(&p, &empty, &thumbs, "");
    assert!(h.first.is_none());
    h.win.snapshot(&dir.join("history-empty.png"))?;
    let frame = h.win.frame();
    h.win.resize(rect(frame.x, frame.y, frame.w, 300.));
    h.search.setStringValue(&ns("计划"));
    h.check_query();
    h.pinned = true;
    h.render(&p, &empty, &thumbs, "");
    for cmd in [
        Cmd::ClearSearch,
        Cmd::Settings,
        Cmd::KeepPanel,
        Cmd::Clear,
        Cmd::Shot,
    ] {
        check_action(&h.win, &cmd);
    }
    let field = rr(h.search.frame());
    assert!(h.win.bounds().contains(field.center()));
    let host = h.win.panel.contentView().unwrap();
    assert!(
        host.hitTest(np(field.center()))
            .is_some_and(|v| v.downcast_ref::<NSTextField>().is_some())
    );
    assert_eq!(
        h.win.view.hit(pt(40., field.center().y)),
        Some(Cmd::FocusSearch)
    );
    h.win.snapshot(&dir.join("search-empty.png"))?;
    h.needs_paste_access = true;
    settings.access = access::Status {
        paste: true,
        paste_pending: false,
        capture: true,
        finder: create::FinderState::Running,
    };
    for (dark, contrast, reduce) in [
        (false, false, false),
        (true, true, false),
        (false, false, true),
        (true, false, false),
    ] {
        let theme = Theme::new(dark, contrast, reduce);
        h.render_with_theme(&p, &empty, &thumbs, "", theme);
        settings.render_with_theme(&p, None, "", theme);
        assert_eq!(
            settings.win.view.rect(&Cmd::SolidPanels).is_none(),
            contrast || reduce
        );
        for window in [&h.win, &settings.win] {
            let slots = window.check_layout();
            if contrast || reduce {
                assert_eq!(slots, 0);
            } else {
                assert_eq!(slots, 1, "a single backing should cover the full panel");
            }
        }
        if contrast {
            settings.win.snapshot(&dir.join("settings-contrast.png"))?;
        }
        if reduce {
            h.win.snapshot(&dir.join("history-solid.png"))?;
        }
    }
    // All actions must remain reachable after shrinking the viewport. Check
    // the actual native target as rows move past both clipping boundaries.
    let settings_frame = settings.win.frame();
    settings.win.resize(rect(
        settings_frame.x,
        settings_frame.y,
        settings_frame.w,
        390.,
    ));
    for english in [false, true] {
        p.language = system::Language::ALL[usize::from(english)];
        settings.removed = 3;
        let mut missing = vec![
            Cmd::AutoPaste,
            Cmd::CapturePermission,
            Cmd::RevealApp,
            Cmd::SetHistory,
            Cmd::Language,
            Cmd::Login,
            Cmd::IndexText,
            Cmd::Toggle(system::NEW_FILES),
            Cmd::FinderSettings,
            Cmd::SetShelf,
            Cmd::ImageVisibility,
            Cmd::ShelfMode,
            Cmd::Purge,
            Cmd::Record(0),
            Cmd::Record(1),
            Cmd::Record(2),
            Cmd::Record(3),
            Cmd::ResetKeys,
            Cmd::Update,
        ];
        missing.extend(
            [
                system::ENABLED,
                system::COPIED,
                system::VIDEOS,
                system::FILES,
                system::WATCH,
            ]
            .map(Cmd::Toggle),
        );
        for page in panels::Page::ALL {
            settings.select(page);
            settings.recording = (page == panels::Page::Shortcuts).then_some(1);
            settings.scroll = -100.;
            settings.render(&p, None, "");
            assert_eq!(settings.scroll, 0.);
            let end = settings.maximum;
            for i in 0..=(end / 36.).ceil() as usize {
                settings.scroll = i as f64 * 36.;
                settings.render(&p, None, "");
                check_action(&settings.win, &Cmd::Close);
                for other in panels::Page::ALL {
                    let nav = Cmd::SettingsPage(other);
                    check_action(&settings.win, &nav);
                    let label = settings.win.view.label_for(&nav).unwrap();
                    assert_eq!(label.contains(p.l("已选择", "Selected")), other == page);
                }
                assert!(settings.win.view.rect(&Cmd::AutoUpdate).is_none());
                for cmd in [Cmd::Shot, Cmd::Import, Cmd::Shelf] {
                    assert!(settings.win.view.rect(&cmd).is_none());
                }
                for control in [
                    &*settings.shelf_limit as &NSView,
                    &*settings.images as &NSView,
                    &*settings.shelf_mode as &NSView,
                ] {
                    if !control.isHidden() {
                        let f = rr(control.frame());
                        assert_eq!(page, panels::Page::Shelf);
                        assert!(f.y >= 16. && f.top() <= settings.win.bounds().h - 116.);
                    }
                }
                for v in [&*settings.limit as &NSView, &*settings.language as &NSView] {
                    if !v.isHidden() {
                        let frame = rr(v.frame());
                        assert_eq!(page, panels::Page::General);
                        assert!(frame.y >= 16. && frame.top() <= settings.win.bounds().h - 116.);
                    }
                }
                missing.retain(|cmd| {
                    if settings.win.view.rect(cmd).is_none_or(|r| r.h < 28.) {
                        return true;
                    }
                    let hit = check_action(&settings.win, cmd);
                    assert!(hit.y >= 16. && hit.top() <= settings.win.bounds().h - 116.);
                    false
                });
            }
            assert_eq!(settings.scroll, end);
        }
        assert!(missing.is_empty(), "Unreachable settings {missing:?}");
        settings.render(&p, None, p.l("快捷键已保存", "Shortcut saved"));
        assert!(settings.win.view.hit(pt(200., 36.)).is_none());
    }
    settings.win.snapshot(&dir.join("settings-small.png"))?;
    println!(
        "Full-panel glass, opaque fallbacks, symbols, native hits and bilingual compact settings passed"
    );
    Ok(())
}
pub fn panels(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let app = NSApplication::sharedApplication(mt());
    let saved = app.appearance();
    let light = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua });
    let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
    app.setAppearance(light.as_deref());
    let mut p = Prefs::load(true);
    trace::check(&p, dir)?;
    check_controls(dir)?;
    // Render the shipped shortcuts and app name using only synthetic records.
    p.dev = false;
    p.debug = false;
    p.bindings = Binding::defaults(false);
    check_short_history(dir, &p)?;
    check_file_history(dir)?;
    let mut h = panels::HistoryPanel::new();
    let mut settings = panels::Settings::new();
    let mut snap = Snapshot::default();
    for (i, message) in [
        "收到，我会在下班前发给你。",
        "Project Notes · 春日摄影企划",
        "https://github.com/flow2dream/pastes",
        "拍摄清单\n相机、备用电池、三脚架和反光板",
        "周六早上九点，湖边栈道见。",
    ]
    .iter()
    .enumerate()
    {
        snap.history.push(Summary {
            info: Default::default(),
            ocr: None,
            id: pastes::id(),
            content: message.to_string(),
            files: None,
            image: false,
            rich: i == 3,
            pinned: i == 0,
            timestamp: 1725345180. - i as f64 * 405.,
        })
    }
    h.render(&p, &snap, &Default::default(), "");
    h.win.snapshot(&dir.join("history.png"))?;
    assert!(h.win.view.rect(&Cmd::AutoPaste).is_none());
    let id = snap.history[0].id.clone();
    for cmd in [
        Cmd::Paste(id.clone()),
        Cmd::PinHistory(id.clone()),
        Cmd::DeleteHistory(id),
    ] {
        check_action(&h.win, &cmd);
    }
    h.needs_paste_access = true;
    h.render(&p, &snap, &Default::default(), "");
    let allow = h
        .win
        .view
        .rect(&Cmd::AutoPaste)
        .expect("paste permission action");
    assert_eq!(h.win.view.hit(allow.center()), Some(Cmd::AutoPaste));
    h.win.snapshot(&dir.join("history-permission.png"))?;
    h.needs_paste_access = false;
    settings.access = access::Status::read(p.isolated);
    assert_eq!(settings.access, access::Status::default());
    settings.render(&p, None, "");
    settings.win.snapshot(&dir.join("settings.png"))?;
    // These synthetic states model a mismatched privacy grant without touching TCC.
    settings.scroll = 0.;
    for (paste, capture) in [(true, false), (false, true), (true, true), (false, false)] {
        settings.access = access::Status {
            paste,
            paste_pending: false,
            capture,
            finder: if capture && paste {
                create::FinderState::Enabled
            } else {
                create::FinderState::Disabled
            },
        };
        settings.render(&p, None, "");
        if paste && capture {
            settings.win.snapshot(&dir.join("settings-allowed.png"))?;
        }
        for (cmd, enabled) in [(Cmd::AutoPaste, paste), (Cmd::CapturePermission, capture)] {
            let control = settings
                .win
                .view
                .rect(&cmd)
                .ok_or("Permission button missing")?;
            let label = settings
                .win
                .view
                .label_for(&cmd)
                .ok_or("Permission label missing")?;
            assert_eq!(settings.win.view.hit(control.center()), Some(cmd));
            assert!(label.contains(if enabled { "已允许" } else { "请求授权" }));
        }
        let reveal = settings
            .win
            .view
            .rect(&Cmd::RevealApp)
            .ok_or("Reveal button missing")?;
        assert_eq!(settings.win.view.hit(reveal.center()), Some(Cmd::RevealApp));
    }
    settings.scroll = 0.;
    println!("Independent screen and paste permission states and Finder action layout passed");
    for (tab, file) in [
        (panels::Page::Shelf, "settings-shelf"),
        (panels::Page::Shortcuts, "settings-keys"),
        (panels::Page::About, "settings-about"),
    ] {
        settings.select(tab);
        settings.render(&p, None, "");
        if settings.win.bounds().h >= 556. {
            assert_eq!(settings.maximum, 0., "{tab:?} should fit");
        }
        if tab == panels::Page::About {
            settings.scroll = settings.maximum;
            settings.render(&p, None, "");
            for cmd in [Cmd::Project, Cmd::AutoUpdate, Cmd::Update] {
                check_action(&settings.win, &cmd);
            }
        }
        settings.win.snapshot(&dir.join(format!("{file}.png")))?;
    }
    settings.select(panels::Page::General);
    app.setAppearance(dark.as_deref());
    assert!(Theme::current().dark);
    h.render(&p, &snap, &Default::default(), "");
    h.win.snapshot(&dir.join("dark.png"))?;
    p.language = system::Language::English;
    settings.render(&p, None, "");
    settings.win.snapshot(&dir.join("settings-en.png"))?;
    h.search.setStringValue(&ns("pRoJeCt"));
    h.check_query();
    h.render(&p, &snap, &Default::default(), "");
    assert_eq!(h.first, snap.history.get(1).map(|x| x.id.clone()));
    h.win.snapshot(&dir.join("search.png"))?;
    settings.select(panels::Page::Shortcuts);
    settings.render(&p, None, "");
    settings.win.snapshot(&dir.join("shortcuts.png"))?;
    settings.recording = Some(2);
    settings.render(&p, None, "");
    settings.win.snapshot(&dir.join("settings-recording.png"))?;
    settings.recording = None;
    settings.select(panels::Page::About);
    settings.render(&p, None, "");
    settings.win.snapshot(&dir.join("about-en.png"))?;
    app.setAppearance(saved.as_deref());
    h.search.setStringValue(&ns(""));
    h.check_query();
    snap.history = (0..10_000)
        .map(|i| Summary {
            info: Default::default(),
            ocr: None,
            id: format!("Row-{i}"),
            content: format!("历史 {i}"),
            files: None,
            image: true,
            rich: false,
            pinned: i < 40,
            timestamp: 1725345180. - i as f64 * 405.,
        })
        .collect();
    h.invalidate();
    let mut thumbs = panels::Thumbs::default();
    let im = board::image(include_bytes!(
        "../../assets/AppIcon.iconset/icon_32x32.png"
    ))
    .unwrap();
    for index in (0..230).chain([6100, 9999]) {
        h.scroll = index as f64 * panels::ROW;
        h.render(&p, &snap, &thumbs, "");
        assert!(h.missing.len() <= (h.win.bounds().h / panels::ROW).ceil() as usize);
        for id in &h.missing {
            assert!(thumbs.request(id));
            assert!(!thumbs.request(id));
            thumbs.finish(id.clone(), Some(im.clone()));
        }
    }
    assert!(thumbs.get("Row-9999").is_some() && thumbs.get("Row-0").is_none());
    h.render(&p, &snap, &thumbs, "");
    assert!(h.missing.is_empty());
    check_action(&h.win, &Cmd::Paste("Row-9999".into()));
    h.win.snapshot(&dir.join("history-scrolled.png"))?;
    assert!(thumbs.request("bad"));
    thumbs.finish("bad".into(), None);
    assert!(!thumbs.request("bad"));
    p.enabled = true;
    p.images = system::ImageVisibility::HideShelved;
    h.render(&p, &snap, &thumbs, "");
    assert_eq!(
        h.first.as_deref(),
        Some("Row-0"),
        "an empty shelf must not hide history"
    );
    p.images = system::ImageVisibility::HideAll;
    h.render(&p, &snap, &thumbs, "");
    assert!(h.first.is_none());
    p.images = system::ImageVisibility::ShowAll;
    h.search.setStringValue(&ns("历史 8001"));
    h.check_query();
    h.render(&p, &snap, &thumbs, "");
    assert_eq!(h.first.as_deref(), Some("Row-8001"));
    println!(
        "10,000-row history: virtual scrolling, image visibility, cache eviction and search passed"
    );
    Ok(())
}

use pastes::{
    annotation::Tool,
    library::{Remove, Target},
};
use std::time::{Duration, Instant};
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn drain(a: &mut App) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while a.pending > 0 {
        a.tick();
        if Instant::now() > deadline {
            return Err("Storage did not finish".into());
        }
        std::thread::sleep(Duration::from_millis(8))
    }
    Ok(())
}
fn make_image(w: f64, h: f64, color: Color, caption: &str) -> Result<Vec<u8>> {
    let mut s = Scene::default();
    let b = rect(0., 0., w, h);
    s.fill(b, 0., color);
    s.oval(
        rect(w * 0.36, h * 0.23, w * 0.74, w * 0.74),
        WHITE.a(0.12),
        0.,
    );
    s.oval(
        rect(w * 0.56, -h * 0.58, w * 0.8, w * 0.8),
        BLACK.a(0.08),
        0.,
    );
    s.center(
        rect(w * 0.085, h * 0.41, w * 0.83, h * 0.18),
        caption,
        (w * 0.085).min(60.),
        0.54,
        WHITE,
    );
    editor::raster(b.size(), &s)
}
// Use real panel hit regions even in the isolated checks. A mock response to
// a modal prompt would skip the exact field and key routing we need to test.
fn annotation_click(a: &mut App, n: u64, point: Point, count: isize) -> Result<()> {
    for (kind, ty) in [
        (Mouse::Down, NSEventType::LeftMouseDown),
        (Mouse::Up, NSEventType::LeftMouseUp),
    ] {
        let win = &a.editors[&n].win;
        let event=NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            ty, np(point), NSEventModifierFlags::empty(), 0., win.panel.windowNumber(), None, 1, count, 1.,
        ).unwrap();
        a.event(Event::Mouse(Id::Editor(n), kind, point, event))?;
    }
    Ok(())
}
fn annotation_button(a: &mut App, n: u64, cmd: Cmd) -> Result<()> {
    let point = check_action(&a.editors[&n].win, &cmd).center();
    annotation_click(a, n, point, 1)
}
fn annotation_field(a: &App, n: u64) -> R<NSTextView> {
    let win = &a.editors[&n].win;
    let scroll = win
        .view
        .subviews()
        .iter()
        .find_map(|v| v.downcast::<NSScrollView>().ok())
        .expect("Visible annotation scroll view");
    let field = scroll
        .documentView()
        .unwrap()
        .downcast::<NSTextView>()
        .expect("Native annotation text");
    let frame = rr(scroll.frame());
    assert!(!field.isHidden() && field.isEditable() && field.isSelectable());
    assert!(field.delegate().is_some() && frame.w > 120. && frame.h >= 22.);
    assert_eq!(
        field.window().unwrap().windowNumber(),
        win.panel.windowNumber()
    );
    assert!(
        win.bounds().contains(frame.origin())
            && win.bounds().contains(pt(frame.right(), frame.top()))
    );
    assert!(win.view.rect(&Cmd::Finish).is_none() && win.view.rect(&Cmd::Save).is_none());
    for cmd in [
        Cmd::TextCancel,
        Cmd::TextAccept,
        Cmd::TextSize(-2),
        Cmd::TextSize(2),
        Cmd::Swatch(7),
    ] {
        let r = check_action(win, &cmd);
        assert_eq!(frame.clip(r).h * frame.clip(r).w, 0.);
    }
    field
}
fn write_annotation(a: &mut App, n: u64, text: &str) -> Result<()> {
    let field = annotation_field(a, n);
    field.setString(&ns(text));
    a.editor_command(n, Cmd::TextChanged)
}
fn check_text_editor(a: &mut App, n: u64, dir: &Path) -> Result<()> {
    let e = &a.editors[&n];
    let level = e.win.panel.level();
    let board = a.board.raw.changeCount();
    let selection = e.selection.unwrap();
    let point = pt(selection.x + 64., selection.top() - 72.);
    let before = e.output()?.0;
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, point, 1)?;
    let field = annotation_field(a, n);
    assert!(
        NSApplication::sharedApplication(mt())
            .modalWindow()
            .is_none()
    );
    a.editors[&n].win.snapshot(&dir.join("text-empty.png"))?;
    write_annotation(a, n, "中文标注 · Pastes")?;
    annotation_button(a, n, Cmd::TextSize(2))?;
    annotation_button(a, n, Cmd::Swatch(2))?;
    a.editors[&n].win.snapshot(&dir.join("text-editing.png"))?;
    assert_eq!(
        a.editors[&n].output()?.0,
        before,
        "Draft leaked into export"
    );
    annotation_button(a, n, Cmd::TextAccept)?;
    let e = &a.editors[&n];
    assert!(field.window().is_none() && field.delegate().is_none());
    assert_eq!(e.win.panel.level(), level);
    assert_eq!(e.doc.tool, Tool::Select);
    assert_eq!(e.doc.marks.len(), 1);
    assert_eq!(e.doc.marks[0].text, "中文标注 · Pastes");
    assert_eq!(e.doc.marks[0].color, 2);
    let r = e.pixels.map_rect(e.doc.marks[0].bounds(), e.area);
    assert!((r.h * 0.74 - 26.).abs() < 0.01);
    let after = e.output()?.0;
    assert_ne!(before, after);
    pastes::atomic_write(&dir.join("text-export.png"), &after)?;
    annotation_click(a, n, r.center(), 2)?;
    annotation_button(a, n, Cmd::TextAccept)?;
    assert_eq!(a.editors[&n].output()?.0, after);
    annotation_click(a, n, r.center(), 2)?;
    write_annotation(a, n, "取消修改")?;
    annotation_button(a, n, Cmd::TextCancel)?;
    assert_eq!(a.editors[&n].output()?.0, after);
    annotation_click(a, n, r.center(), 2)?;
    write_annotation(a, n, "修订文字")?;
    a.editor_key(n, Binding { code: 36, mods: 0 })?;
    assert_eq!(a.editors[&n].doc.marks.len(), 1);
    assert_eq!(a.editors[&n].doc.marks[0].text, "修订文字");
    a.editor_command(n, Cmd::Undo)?;
    assert_eq!(a.editors[&n].output()?.0, after);
    a.editor_command(n, Cmd::Undo)?;
    assert_eq!(a.editors[&n].output()?.0, before);
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, pt(selection.right() - 10., selection.y + 14.), 1)?;
    write_annotation(a, n, "边缘输入框")?;
    a.editor_command(n, Cmd::TextSize(20))?;
    a.editors[&n].win.snapshot(&dir.join("text-edge.png"))?;
    a.editor_key(n, Binding { code: 53, mods: 0 })?;
    let e = a.editors.get_mut(&n).unwrap();
    assert_eq!(e.selection, Some(selection));
    assert!(e.doc.marks.is_empty() && e.doc.can_redo());
    assert_eq!(a.board.raw.changeCount(), board);
    e.doc = Default::default();
    e.render(&a.prefs);
    // An outside click only confirms this draft. A second empty draft and a
    // right click must not start a crop or exit the editor.
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, point, 1)?;
    write_annotation(a, n, "Click outside")?;
    annotation_click(a, n, pt(22., 45.), 1)?;
    assert_eq!(a.editors[&n].doc.marks.len(), 1);
    assert_eq!(a.editors[&n].selection, Some(selection));
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, pt(selection.right() - 20., selection.top() - 12.), 1)?;
    annotation_button(a, n, Cmd::TextAccept)?;
    assert_eq!(a.editors[&n].doc.marks.len(), 1);
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, point, 1)?;
    let event = mouse_event(&a.editors[&n].win, NSEventType::RightMouseDown, point);
    a.editor_input(n, Mouse::Right, point, &event)?;
    let e = a.editors.get_mut(&n).unwrap();
    assert_eq!(e.selection, Some(selection));
    assert_eq!(e.win.panel.level(), level);
    assert_eq!(e.doc.marks.len(), 1);
    e.doc = Default::default();
    e.render(&a.prefs);
    println!(
        "Inline text field, preview, confirm/cancel, re-edit, undo, output isolation and edges passed"
    );
    Ok(())
}

fn check_extra_tools(a: &mut App, n: u64, dir: &Path) -> Result<()> {
    let sel = a.editors[&n].selection.unwrap();
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, pt(sel.x + 25., sel.top() - 55.), 1)?;
    write_annotation(a, n, "周末计划\n    海边散步 · 16:00")?;
    a.editor_command(n, Cmd::Swatch(7))?;
    a.editors[&n].win.snapshot(&dir.join("multiline.png"))?;
    annotation_button(a, n, Cmd::TextAccept)?;
    assert!(a.editors[&n].doc.marks[0].text.contains("\n    "));
    for i in [8, 7, 6, 9, 10] {
        annotation_button(a, n, Cmd::MoreTools)?;
        check_action(&a.editors[&n].win, &Cmd::Tool(i));
        if i == 8 {
            a.editors[&n].win.snapshot(&dir.join("tools.png"))?;
        }
        annotation_button(a, n, Cmd::Tool(i))?;
        let e = a.editors.get_mut(&n).unwrap();
        let point = |x: f64, y: f64| e.area.map(pt(sel.x + x, sel.y + y), e.pixels);
        match i {
            8 => {
                for x in [96., 493.] {
                    e.doc.begin(point(x, 112.), 14.);
                }
            }
            7 | 6 | 9 => {
                let (x, y, w) = match i {
                    7 => (123., 99., 341.),
                    6 => (50., 58., 165.),
                    _ => (265., 58., 115.),
                };
                assert!(e.doc.begin(point(x, y), 14.));
                e.doc.update(point(x + w, y + 24.));
                e.doc.finish();
            }
            _ => {
                let len = e.doc.marks.len();
                e.doc.begin(point(100., 67.), 1.);
                assert_eq!(e.doc.marks.len(), len - 1);
                e.doc.undo();
            }
        }
        e.render(&a.prefs);
    }
    let e = a.editors.get_mut(&n).unwrap();
    e.doc.tool = Tool::Select;
    e.doc.selected = None;
    e.render(&a.prefs);
    pastes::atomic_write(&dir.join("tools-export.png"), &e.output()?.0)?;
    e.win.snapshot(&dir.join("tools-applied.png"))?;
    // Sample the actual PNG after a later, overlapping mosaic. The cover
    // must stay opaque and flat, with no source pixels restored by the effect.
    let mask = e
        .doc
        .marks
        .iter()
        .find(|m| m.tool == Tool::Cover)
        .unwrap()
        .bounds();
    let previous = e.doc.clone();
    e.doc.tool = Tool::Mosaic;
    e.doc.begin(mask.origin(), 1.);
    e.doc.update(pt(mask.right(), mask.top()));
    e.doc.finish();
    let image = board::decode(&e.output()?.0)?;
    let pixels = e.area.map_rect(sel, e.pixels);
    let local = mask.shift(pt(-pixels.x, -pixels.y));
    for dx in [2., local.w / 2., local.w - 3.] {
        for dy in [2., local.h / 2., local.h - 3.] {
            let color = image
                .colorAtX_y(
                    (local.x + dx) as isize,
                    image.pixelsHigh() - 1 - (local.y + dy) as isize,
                )
                .unwrap();
            assert_eq!(color.alphaComponent(), 1.);
            assert!(
                color.redComponent() < 0.15
                    && color.greenComponent() < 0.15
                    && color.blueComponent() < 0.15,
                "cover leaked pixels"
            );
        }
    }
    e.doc = previous;
    println!("Opaque mask pixel checks after an overlapping mosaic passed");
    a.editor_command(n, Cmd::AddRegion)?;
    let e = a.editors.get_mut(&n).unwrap();
    assert!(e.selection.is_none());
    e.selection = Some(rect(20., 22., 240., 52.));
    e.render(&a.prefs);
    let vertical = e.output()?.0;
    let v = board::decode(&vertical)?;
    assert_eq!((v.pixelsWide(), v.pixelsHigh()), (1140, 700));
    a.editor_command(n, Cmd::RegionAxis)?;
    let im = board::decode(&a.editors[&n].output()?.0)?;
    assert_eq!((im.pixelsWide(), im.pixelsHigh()), (1620, 596));
    a.editor_command(n, Cmd::Undo)?;
    let e = a.editors.get_mut(&n).unwrap();
    assert_eq!(e.selection, Some(sel));
    assert!(e.parts.is_empty());
    let screen = e.win.frame();
    e.selection = None;
    a.last_region = Some([
        screen.x, screen.y, screen.w, screen.h, sel.x, sel.y, sel.w, sel.h,
    ]);
    a.editor_command(n, Cmd::LastRegion)?;
    assert_eq!(a.editors[&n].selection, Some(sel));
    a.editor_command(n, Cmd::MoreTools)?;
    a.event(Event::Key(Id::Editor(n), Binding { code: 53, mods: 0 }))?;
    let e = a
        .editors
        .get_mut(&n)
        .expect("Esc only collapses extended tools");
    e.doc = Default::default();
    e.render(&a.prefs);
    println!(
        "Multi-line annotation, numbering, cover, mosaic, highlight, object eraser, undo and two collage directions passed"
    );
    Ok(())
}
fn check_batch(root: &Path) -> Result<()> {
    use super::board::Prepared;
    use pastes::{
        formats::{Flavor, Packet, RTF, TEXT},
        history::History,
        selection::Action,
    };
    let mut history = History::open(&root.join("batch.sqlite"))?;
    let rtf = |text: &str, style: &str| {
        let mut data = br"{\rtf1\ansi".to_vec();
        data.extend(style.as_bytes());
        data.extend(b" ");
        data.extend(text.as_bytes());
        data.push(b'}');
        Payload::Rich(Packet {
            text: text.into(),
            items: vec![vec![
                Flavor::new(RTF, data),
                Flavor::new(TEXT, text.as_bytes().to_vec()),
            ]],
            partial: false,
        })
    };
    let a = history.remember(&rtf("First", r"\b"), 0)?;
    let b = history.remember(&rtf("Second", r"\i"), 0)?;
    let make = |keys: &[String], plain| {
        batch::Output::load(
            &history,
            keys,
            Action::Text { plain },
            plain,
            &Default::default(),
        )?
        .finish()
    };
    let items = [b, a];
    let Prepared::Text(plain, Some(data)) = make(&items, false)? else {
        panic!("missing RTF")
    };
    assert_eq!(plain, "Second\nFirst");
    assert_eq!(
        board::decoded_rtf(&data, false)
            .unwrap()
            .string()
            .to_string(),
        plain
    );
    let rich = String::from_utf8_lossy(&data);
    assert!(rich.contains(r"\b") && rich.contains(r"\i"));
    assert!(matches!(make(&items, true)?, Prepared::Text(_, None)));
    let first = history.add_image(&make_image(260., 110., SUN, "First")?, 0, false)?;
    let second = history.add_image(&make_image(160., 140., BLUE, "Second")?, 0, false)?;
    let Prepared::Image(_, raw) = batch::Output::load(
        &history,
        &[first, second],
        Action::Images,
        false,
        &Default::default(),
    )?
    .finish()?
    else {
        panic!("missing image")
    };
    let bitmap = board::decode(&raw)?;
    assert_eq!((bitmap.pixelsWide(), bitmap.pixelsHigh()), (260, 250));
    let x = root.join("example one.txt");
    let y = root.join("示例二.txt");
    let z = root.join("last.md");
    for v in [&x, &y, &z] {
        std::fs::write(v, b"test")?;
    }
    let group1 = history.add_files(&FileSelection::capture(vec![y.clone(), x.clone()])?, 0)?;
    let group2 = history.add_files(&FileSelection::capture(vec![z.clone()])?, 0)?;
    let groups = [group2, group1];
    let mut pb = board::Board::new(true);
    let combined = batch::Output::load(
        &history,
        &groups,
        Action::Files(3),
        false,
        &Default::default(),
    )?
    .finish();
    let request = pb.request();
    pb.commit(request, combined)?;
    assert_eq!(board::files(&pb.raw), [z.clone(), y.clone(), x.clone()]);
    let projected = batch::Output::load(
        &history,
        &groups,
        Action::Files(2),
        false,
        &std::collections::HashSet::from([y]),
    )?
    .finish();
    let request = pb.request();
    pb.commit(request, projected)?;
    assert_eq!(board::files(&pb.raw), [z.clone(), x.clone()]);
    assert!(
        batch::Output::load(
            &history,
            &groups,
            Action::Files(2),
            false,
            &std::collections::HashSet::from([z])
        )
        .is_err()
    );
    let generation = pb.write(&Payload::Text("keep this".into(), None))?;
    std::fs::remove_file(x)?;
    let request = pb.request();
    let missing = batch::Output::load(
        &history,
        &groups,
        Action::Files(3),
        false,
        &Default::default(),
    )
    .and_then(batch::Output::finish);
    assert!(pb.commit(request, missing).is_err());
    assert_eq!(pb.raw.changeCount(), generation);
    assert_eq!(
        pb.raw.stringForType(&ns(TEXT)).unwrap().to_string(),
        "keep this"
    );
    println!(
        "RTF styles, image merge, ordered Finder groups and failure before clipboard mutation passed"
    );
    Ok(())
}
fn direct_text_checks(
    a: &mut App,
    dir: &Path,
    image: &[u8],
    page: &pastes::recognition::Page,
) -> Result<()> {
    use pastes::formats::TEXT;
    let key = |n, code, mods| Event::Key(Id::Editor(n), Binding { code, mods });
    let make = || -> Result<Vec<capture::Frame>> {
        Ok(vec![capture::Frame {
            rect: rect(-810., 0., 810., 585.),
            bitmap: board::decode(image)?,
        }])
    };
    let before = a.board.raw.changeCount();
    let count = a.snap.history.len();
    a.reading.screen_request = true;
    a.frozen(make()?)?;
    let n = *a.editors.keys().next().unwrap();
    // This is deliberately before draining Vision. The user's first drag
    // must survive asynchronous recognition without touching the pasteboard.
    let area = a.editors[&n].area;
    let unit = rect(0., 0., 1., 1.);
    let line = page
        .lines
        .iter()
        .find(|l| l.text.contains("湖滨"))
        .unwrap_or(&page.lines[1]);
    let row = unit.map_rect(line.rect, area);
    let left = pt(row.x + row.w * 0.40, row.center().y);
    let right = pt(row.right() - 1., row.center().y);
    for (kind, point, ty) in [
        (Mouse::Down, left, NSEventType::LeftMouseDown),
        (Mouse::Drag, right, NSEventType::LeftMouseDragged),
        (Mouse::Up, right, NSEventType::LeftMouseUp),
    ] {
        let e = mouse_event(&a.editors[&n].win, ty, point);
        a.editor_input(n, kind, point, &e)?;
    }
    drain(a)?;
    assert!(a.reading.panel.is_none());
    assert_eq!(a.editors[&n].selection, None);
    assert_eq!(a.board.raw.changeCount(), before);
    assert_eq!(a.snap.history.len(), count);
    check_action(&a.editors[&n].win, &Cmd::CopyScreenText);
    a.editors[&n].win.snapshot(&dir.join("screen-text.png"))?;
    a.event(key(n, 8, CMD))?;
    drain(a)?;
    assert!(!a.capturing && a.editors.is_empty());
    let copied = a.board.raw.stringForType(&ns(TEXT)).unwrap().to_string();
    assert!(
        !copied.is_empty() && line.text.contains(&copied) && line.text != copied,
        "incorrect inline selection: {copied}"
    );
    println!("Direct screen drag before recognition and Cmd+C: {copied}");
    let generation = a.board.raw.changeCount();
    // Existing screenshot sessions return to their original crop on Escape.
    a.frozen(make()?)?;
    let n = *a.editors.keys().next().unwrap();
    a.event(key(n, 31, 0))?;
    a.event(key(n, 53, 0))?;
    assert!(a.capturing && a.reading.panel.is_none());
    let sel = rect(40., 62., 725., 470.);
    a.editors.get_mut(&n).unwrap().selection = Some(sel);
    a.event(key(n, 31, 0))?;
    drain(a)?;
    check_action(&a.editors[&n].win, &Cmd::SelectTextAll);
    a.editors[&n]
        .win
        .snapshot(&dir.join("screen-text-ready.png"))?;
    a.event(key(n, 0, CMD))?;
    a.editors[&n]
        .win
        .snapshot(&dir.join("screen-text-all.png"))?;
    // Moving the HUD should not change the selection or trigger Copy.
    let button = check_action(&a.editors[&n].win, &Cmd::CopyScreenText);
    let from = button.center() - pt(190., 0.);
    let to = from + pt(16., 104.);
    for (kind, pos, ty) in [
        (Mouse::Down, from, NSEventType::LeftMouseDown),
        (Mouse::Drag, to, NSEventType::LeftMouseDragged),
        (Mouse::Up, to, NSEventType::LeftMouseUp),
    ] {
        let event = mouse_event(&a.editors[&n].win, ty, pos);
        a.editor_input(n, kind, pos, &event)?;
    }
    assert_eq!(
        check_action(&a.editors[&n].win, &Cmd::CopyScreenText),
        button.shift(to - from)
    );
    a.event(key(n, 53, 0))?;
    assert_eq!(a.editors[&n].selection, Some(sel));
    // Recognition uses the flattened crop, including cover marks.
    let editor = a.editors.get_mut(&n).unwrap();
    editor.doc.tool = Tool::Cover;
    editor.doc.color = 6;
    let redaction = unit.map_rect(line.rect, editor.pixels).inset(-7.);
    editor.doc.begin(redaction.origin(), 1.);
    editor.doc.update(pt(redaction.right(), redaction.top()));
    editor.doc.finish();
    a.event(key(n, 31, 0))?;
    drain(a)?;
    a.event(key(n, 0, CMD))?;
    annotation_button(a, n, Cmd::ReviewText)?;
    let visible = a.reading.panel.as_ref().unwrap().copy_text();
    assert!(!visible.contains(&line.text));
    assert!(!visible.is_empty());
    a.close_reader();
    a.event(key(n, 53, 0))?;
    assert_eq!(a.editors[&n].doc.marks.len(), 1);
    println!("Draggable control bar, redacted crop recognition and annotation preservation passed");
    assert_eq!(a.board.raw.changeCount(), generation);
    a.close_editors();
    a.reading.screen_request = true;
    a.frozen(make()?)?;
    let id = *a.editors.keys().next().unwrap();
    a.event(key(id, 53, 0))?;
    drain(a)?;
    assert!(a.editors.is_empty() && a.reading.panel.is_none());
    assert_eq!(a.board.raw.changeCount(), generation);
    // The normal app still cancels a direct selection when its display goes
    // away. A delayed OCR reply must never reopen the window or copy text.
    for event in [Event::Space, Event::Rescreen] {
        a.reading.screen_request = true;
        a.frozen(make()?)?;
        a.event(event)?;
        drain(a)?;
        assert!(!a.capturing && a.editors.is_empty() && a.reading.panel.is_none());
        assert_eq!(a.board.raw.changeCount(), generation);
    }
    println!("Space and display changes cancel direct text selection without copying passed");
    a.select_picture(image.to_owned(), Some(rect(80., 80., 540., 390.)))?;
    drain(a)?;
    let n = *a.editors.keys().next().unwrap();
    let e = &a.editors[&n];
    let picture = e.area;
    let point = unit.map(line.rect.center(), picture);
    annotation_click(a, n, point, 1)?;
    annotation_button(a, n, Cmd::ReviewText)?;
    let preview = a.reading.panel.as_ref().expect("Review via explicit click");
    assert_eq!(preview.copy_text(), line.text);
    a.close_reader();
    annotation_button(a, n, Cmd::CopyScreenText)?;
    drain(a)?;
    assert!(a.reading.panel.is_none() && !a.capturing);
    assert_eq!(
        a.board.raw.stringForType(&ns(TEXT)).unwrap().to_string(),
        line.text
    );
    println!("Original floating location, optional review and click-to-copy passed");
    println!(
        "Direct OCR full screen, crop, select-all, early dismissal and late worker cancellation passed"
    );
    Ok(())
}
fn check_chinese_ocr(a: &mut App, dir: &Path) -> Result<()> {
    // Draw a local fixture and let Vision supply every result.
    let mut scene = Scene::default();
    let b = rect(0., 0., 1080., 780.);
    scene.fill(b, 0., Color(0xeff5ff, 1.));
    scene.fill(b.inset(36.), 38., WHITE);
    scene.fill(rect(84., 572., 180., 7.), 3., Color(0x3373ea, 1.));
    scene.text(rect(84., 594., 870., 88.), "周末野餐计划", 55., 0.52, NAVY);
    scene.fill(rect(82., 553., 910., 3.), 0., Color(0xe2e9f2, 1.));
    for (i, line) in [
        "星期六  15:00",
        "地点：湖滨公园东门",
        "准备野餐垫、水果和鲜花",
        "记得带上相机",
    ]
    .iter()
    .enumerate()
    {
        let y = 425. - i as f64 * 101.;
        scene.text(
            rect(86., y, 927., 83.),
            *line,
            45.,
            0.15,
            Color(0x24334c, 1.),
        );
    }
    let image = editor::raster(b.size(), &scene)?;
    let input = image.clone();
    let page = std::thread::spawn(move || {
        objc2::rc::autoreleasepool(|_| vision::recognize(vision::Input::Encoded(input), true))
    })
    .join()
    .expect("Vision worker")?;
    println!(
        "Local Chinese sample: {}",
        page.plain().replace('\n', " / ")
    );
    assert!(
        page.lines.len() >= 3
            && page
                .plain()
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    );
    let mut reader = reader::Reader::new(&image, &a.prefs)?;
    reader.finish(&a.prefs, Ok(page.clone()));
    reader.win.snapshot(&dir.join("ocr.png"))?;
    reader.check_selection(&a.prefs);
    // A separately isolated application processes real indexes and queries.
    let store = Temp(std::env::temp_dir().join(format!("Pastes-recognition-{}", pastes::id())));
    let mut isolated = App::start(runtime::Hub::create(), true, Some(store.0.clone()))?;
    assert!(!isolated.prefs.index_text);
    direct_text_checks(&mut isolated, dir, &image, &page)?;
    let before = isolated.board.raw.changeCount();
    let mut trial = isolated.prefs.clone();
    trial.dev = true;
    trial.bindings = Binding::defaults(true);
    isolated.settings.select(panels::Page::Shortcuts);
    isolated.settings.render(&trial, None, "");
    check_action(&isolated.settings.win, &Cmd::Record(3));
    let screen_key = isolated
        .settings
        .win
        .view
        .label_for(&Cmd::Record(3))
        .unwrap();
    assert!(screen_key.contains(trial.l("屏幕取字", "Select screen text")));
    assert!(screen_key.contains(&trial.bindings[3].label()));
    assert!(isolated.settings.win.view.rect(&Cmd::Record(4)).is_none());
    isolated
        .settings
        .win
        .snapshot(&dir.join("screen-text-keys.png"))?;
    isolated.edit_data(move |s| s.history.add_image(&image, 0, false).map(|_| ()));
    drain(&mut isolated)?;
    assert!(isolated.snap.history[0].ocr.is_none());
    isolated.prefs.images = system::ImageVisibility::HideAll;
    isolated.prefs.enabled = true;
    isolated.toggle_index();
    isolated.index_next();
    drain(&mut isolated)?;
    let row = &isolated.snap.history[0];
    let key = row.id.clone();
    let query = row
        .ocr
        .as_ref()
        .expect("Indexed OCR")
        .lines()
        .next()
        .unwrap();
    isolated.history.search.setStringValue(&ns(query));
    isolated.history.check_query();
    isolated
        .history
        .render(&isolated.prefs, &isolated.snap, &isolated.thumbs, "");
    assert_eq!(isolated.history.first, Some(key.clone()));
    isolated.command(Id::History, Cmd::ReadHistory(key))?;
    drain(&mut isolated)?;
    assert!(isolated.reading.panel.is_none());
    let editor = *isolated.editors.keys().next().expect("history OCR canvas");
    check_action(&isolated.editors[&editor].win, &Cmd::ReviewText);
    isolated.command(Id::Editor(editor), Cmd::ReviewText)?;
    assert!(isolated.reading.panel.is_some());
    assert_eq!(isolated.board.raw.changeCount(), before);
    isolated.command(Id::Reader, Cmd::ReadMode(true))?;
    isolated.command(Id::Reader, Cmd::CopyRead)?;
    drain(&mut isolated)?;
    assert!(
        isolated
            .board
            .raw
            .dataForType(&ns(pastes::formats::TSV))
            .is_some()
    );
    isolated.close_reader();
    assert!(isolated.capturing);
    isolated.close_editors();
    isolated.toggle_index();
    drain(&mut isolated)?;
    assert!(isolated.snap.history.iter().all(|s| s.ocr.is_none()));
    println!("Local OCR opt-in, hidden image search, explicit TSV copy and index removal passed");
    Ok(())
}
fn check_creation(a: &mut App, root: &Path) -> Result<()> {
    use pastes::newfile;
    use std::fs;
    let language = a.prefs.language;
    let region = a.last_region;
    for &lang in system::Language::ALL {
        a.prefs.language = lang;
        for previous in [None, Some([1.; 8])] {
            a.last_region = previous;
            let menu = a.status_entries();
            assert_eq!(menu.iter().filter(|(label, _)| label.is_empty()).count(), 1);
            let commands = menu
                .into_iter()
                .map(|(_, cmd)| cmd)
                .filter(|cmd| *cmd != Cmd::LogShow)
                .collect::<Vec<_>>();
            assert_eq!(
                commands,
                [
                    Cmd::SearchHistory,
                    Cmd::Shot,
                    Cmd::ScreenText,
                    Cmd::Shelf,
                    Cmd::Noop,
                    Cmd::Settings,
                    Cmd::Quit
                ]
            );
        }
    }
    a.last_region = region;
    a.prefs.language = language;
    let out = root.join("示例项目 #1");
    fs::create_dir(&out)?;
    let request = |ext| Event::NewFile(ext, out.clone());
    let app = NSApplication::sharedApplication(mt());
    let visible = || {
        app.windows()
            .iter()
            .filter(|w| w.isVisible())
            .map(|w| w.windowNumber())
            .collect::<Vec<_>>()
    };
    let before = visible();
    assert!(a.prefs.new_files && a.finder_rename.is_none());
    a.command(Id::Settings, Cmd::Toggle(system::NEW_FILES))?;
    a.event(request("md"))?;
    a.command(Id::History, Cmd::NewAt(out.clone(), "md"))?;
    assert!(fs::read_dir(&out)?.next().is_none());
    a.command(Id::Settings, Cmd::Toggle(system::NEW_FILES))?;
    let old_context = a.context.clone();
    for removed in ["choose", "clip", "template", "badtype", "png", "jpg"] {
        a.event(request(removed))?;
        assert_eq!(a.context, old_context);
    }
    assert!(a.event(Event::NewFile("md", a.folder.clone())).is_err());
    assert!(!a.folder.join("未命名.md").exists());
    assert!(fs::read_dir(&out)?.next().is_none());
    a.board
        .write(&Payload::Text("clipboard-only content".to_owned(), None))?;
    let generation = a.board.raw.changeCount();
    for &ext in newfile::TYPES {
        a.event(request(ext))?;
        let path = out.join(format!("未命名.{ext}"));
        assert_eq!(fs::read(path)?, newfile::blank(ext)?);
        assert_eq!(a.context, old_context, "{ext} opened a host menu");
        assert_eq!(visible(), before, "{ext} opened a Pastes window");
        assert!(a.finder_rename.is_none());
    }
    assert_eq!(fs::read_dir(&out)?.count(), newfile::TYPES.len());
    let previous = out.join("未命名.docx");
    fs::write(&previous, b"unchanged")?;
    for n in 2..=3 {
        a.event(request("docx"))?;
        assert_eq!(
            fs::read(out.join(format!("未命名 {n}.docx")))?,
            newfile::blank("docx")?
        );
        assert_eq!(fs::read(&previous)?, b"unchanged");
    }
    assert_eq!(a.board.raw.changeCount(), generation);
    let nested = out.join("目标文件夹");
    fs::create_dir(&nested)?;
    let raw = make_image(320., 200., SUN, "Pastes")?;
    a.board.write(&Payload::Image(raw))?;
    let generation = a.board.raw.changeCount();
    a.event(Event::NewFile("json", nested.clone()))?;
    assert_eq!(fs::read(nested.join("未命名.json"))?, b"{}\n");
    assert!(!out.join("未命名 2.json").exists());
    assert_eq!(a.context, old_context);
    // Only the separate folder Service offers a host menu. Choosing a format
    // there must retain the selected folder as well.
    a.event(Event::FolderService(nested.clone()))?;
    assert_eq!(a.context.len(), newfile::TYPES.len());
    let idx = a
        .context
        .iter()
        .position(|(_, c)| *c == Cmd::NewAt(nested.clone(), "py"))
        .expect("folder service: Python");
    a.event(Event::Menu(idx))?;
    a.event(Event::Outside(false))?;
    assert!(fs::read(nested.join("未命名.py"))?.is_empty());
    assert_eq!(a.board.raw.changeCount(), generation);
    a.prefs.language = system::Language::English;
    a.event(request("xlsx"))?;
    assert_eq!(
        fs::read(out.join("Untitled.xlsx"))?,
        pastes::newfile::blank("xlsx")?
    );
    assert_eq!(
        visible(),
        before,
        "no editor or confirmation dialog in any language"
    );
    assert!(a.finder_rename.is_none());
    a.prefs.language = language;
    a.context.clear();
    println!(
        "Compact status menu and direct creation of 21 formats without host menus, windows or clipboard changes passed"
    );
    Ok(())
}
/// Order real, completely transparent local panels without stealing focus.
/// Drive the normal capture commands and inject only synthetic display pixels.
fn check_panel_capture(root: &Path) -> Result<()> {
    let mut a = App::start(
        runtime::Hub::create(),
        true,
        Some(root.join("capture-panels")),
    )?;
    a.prefs.enabled = true;
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    a.settings.render(&a.prefs, None, "");
    a.render_shelf();
    let windows = |app: &App| {
        [
            app.history.win.visible(),
            app.settings.win.visible(),
            app.shelf.win.visible(),
        ]
    };
    let image = make_image(900., 620., BLUE, "Pastes panels")?;
    for w in [&a.history.win, &a.settings.win, &a.shelf.win] {
        w.panel.setAlphaValue(0.);
        w.panel.setIgnoresMouseEvents(true);
        w.show(false);
    }
    assert_eq!(windows(&a), [true; 3]);
    let before = a.board.raw.changeCount();
    for cmd in [Cmd::Shot, Cmd::ScreenText] {
        let text = cmd == Cmd::ScreenText;
        a.command(Id::History, cmd)?;
        assert!(a.capturing && a.capture.is_none() && a.reading.screen_request == text);
        a.tick_shelf();
        assert_eq!(windows(&a), [true; 3]);
        a.frozen(capture::Capture::simulated(vec![capture::Frame {
            rect: rect(0., 0., 900., 620.),
            bitmap: board::decode(&image)?,
        }])?)?;
        let id = *a.editors.keys().next().unwrap();
        a.tick_shelf();
        assert_eq!(windows(&a), [true; 3]);
        a.editor_key(id, Binding { code: 53, mods: 0 })?;
        assert!(!a.capturing);
        assert_eq!(windows(&a), [true; 3]);
    }
    a.history.win.hide();
    a.shelf.win.hide();
    a.command(Id::History, Cmd::Shot)?;
    a.close_editors();
    assert_eq!(windows(&a), [false, true, false]);
    a.settings.win.hide();
    drain(&mut a)?;
    assert_eq!(before, a.board.raw.changeCount());
    println!(
        "Screenshot and direct OCR preserved panel visibility through capture and cancellation"
    );
    Ok(())
}
/// Verify the visible rows, not just the preference values. The copy originates
/// on a fresh private pasteboard for each combination, never the system board.
fn check_shelf_visibility(root: &Path) -> Result<()> {
    use system::ImageVisibility::*;
    let data = make_image(160., 100., BLUE, "Sample")?;
    let copy = |a: &mut App| -> Result<()> {
        assert!(a.prefs.isolated);
        a.board.raw.clearContents();
        assert!(
            a.board
                .raw
                .setData_forType(Some(&NSData::with_bytes(&data)), &ns("public.png"))
        );
        let generation = a.board.raw.changeCount();
        a.poll();
        drain(a)?;
        assert_eq!(generation, a.board.raw.changeCount());
        Ok(())
    };
    let check = |a: &mut App, shelf: bool, history: bool| {
        assert_eq!(a.snap.history.len(), 1);
        let row = &a.snap.history[0];
        assert!(row.image);
        a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
        assert_eq!(a.snap.shelf.len(), usize::from(shelf));
        assert_eq!(a.history.first.as_ref(), history.then_some(&row.id));
    };
    for (i, (enabled, copied, images, shelf, history)) in [
        (true, false, HideShelved, false, true),
        (true, false, ShowAll, false, true),
        (true, true, HideShelved, true, false),
        (true, true, ShowAll, true, true),
        (false, true, HideShelved, false, true),
        (true, false, HideAll, false, false),
        (true, true, HideAll, true, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut a = App::start(
            runtime::Hub::create(),
            true,
            Some(root.join(format!("images-{i}"))),
        )?;
        assert_eq!(a.prefs.images, HideShelved);
        a.prefs.enabled = enabled;
        a.prefs.copied = copied;
        a.command(Id::Settings, Cmd::ChooseImageVisibility(images))?;
        copy(&mut a)?;
        check(&mut a, shelf, history);
        let id = a.snap.history[0].id.clone();
        if shelf && images == HideShelved {
            let key = a.snap.shelf[0].id.clone();
            a.shelf_command(Cmd::Remove(key, Remove::One))?;
            drain(&mut a)?;
            check(&mut a, false, true);
            assert_eq!(a.settings.removed, 1);
            a.shelf_command(Cmd::Undo)?;
            drain(&mut a)?;
            check(&mut a, true, false);
            assert_eq!(a.settings.removed, 0);
            a.command(Id::Settings, Cmd::Toggle(system::ENABLED))?;
            drain(&mut a)?;
            check(&mut a, true, true);
            a.command(Id::Settings, Cmd::Toggle(system::ENABLED))?;
            drain(&mut a)?;
            check(&mut a, true, false);
        }
        a.command(Id::Settings, Cmd::ChooseImageVisibility(ShowAll))?;
        check(&mut a, shelf, true);
        assert_eq!(a.snap.history[0].id, id);
    }
    let mut a = App::start(
        runtime::Hub::create(),
        true,
        Some(root.join("images-rollback")),
    )?;
    a.prefs.enabled = true;
    let manifest = a.folder.join("CaptureLibrary/library.json");
    std::fs::create_dir(&manifest)?;
    copy(&mut a)?;
    assert!(!a.notice.is_empty());
    check(&mut a, false, true);
    println!(
        "Shelf visibility: 7 copy combinations, removal, undo, disable, recovery and failed collection passed"
    );
    Ok(())
}
fn check_shelf_controls(root: &Path, dir: &Path) -> Result<()> {
    let mut a = App::start(
        runtime::Hub::create(),
        true,
        Some(root.join("shelf-controls")),
    )?;
    a.settings.select(panels::Page::Shelf);
    a.prefs.copied = false;
    for flag in [system::COPIED, system::VIDEOS, system::FILES, system::WATCH] {
        assert!(!a.prefs.enabled);
        a.command(Id::Settings, Cmd::Toggle(flag))?;
        assert!(a.prefs.enabled);
        a.command(Id::Settings, Cmd::Toggle(system::ENABLED))?;
        drain(&mut a)?;
    }
    assert!(a.prefs.copied && a.prefs.videos && a.prefs.files && a.prefs.watch);
    a.command(Id::Settings, Cmd::Toggle(system::WATCH))?;
    assert!(!a.prefs.enabled && !a.prefs.watch);
    a.enable_shelf();
    let old = a.prefs.shelf;
    for s in [
        "0",
        "",
        "   ",
        "-2",
        "+7",
        "1.3",
        "一",
        "9223372036854775808",
    ] {
        a.command(Id::Settings, Cmd::CommitShelf(s.into()))?;
        assert!(!a.notice.is_empty());
        assert_eq!(a.prefs.shelf, old);
        assert!(a.settings.saving_shelf.is_none());
    }
    a.command(Id::Settings, Cmd::CommitShelf(" 12 ".into()))?;
    a.command(Id::Settings, Cmd::ChooseShelfMode(true))?;
    drain(&mut a)?;
    assert!(a.prefs.adaptive && a.prefs.shelf == 12 && a.settings.saving_shelf.is_none());
    a.settings.render(&a.prefs, None, "");
    assert_eq!(a.settings.shelf_mode.indexOfSelectedItem(), 1);
    assert!(a.settings.shelf_limit.isHidden());
    assert!(a.settings.win.view.rect(&Cmd::SetShelf).is_none());
    assert!(a.settings.win.view.rect(&Cmd::Purge).is_none());
    a.settings.win.snapshot(&dir.join("shelf-adaptive.png"))?;
    a.command(Id::Settings, Cmd::ChooseShelfMode(false))?;
    drain(&mut a)?;
    assert!(!a.prefs.adaptive && a.prefs.shelf == 12);
    a.settings.render(&a.prefs, None, "");
    assert!(!a.settings.shelf_limit.isHidden());
    assert_eq!(a.settings.shelf_limit.stringValue().to_string(), "12");
    assert_eq!(a.settings.shelf_mode.indexOfSelectedItem(), 0);
    assert!(a.settings.language.isHidden() && a.settings.limit.isHidden());
    assert_eq!(a.prefs.history, 20);
    for &language in system::Language::ALL {
        a.prefs.language = language;
        for choice in system::ImageVisibility::ALL {
            a.command(Id::Settings, Cmd::ChooseImageVisibility(choice))?;
            a.settings.render(&a.prefs, None, "");
            assert_eq!(
                a.settings.images.titleOfSelectedItem().unwrap().to_string(),
                choice.label(&a.prefs)
            );
            assert_eq!(a.settings.images.numberOfItems(), 3);
            assert_eq!(a.settings.shelf_mode.numberOfItems(), 2);
        }
    }
    for en in [false, true] {
        a.prefs.language = system::Language::ALL[usize::from(en)];
        a.prefs.copied = !en;
        a.prefs.adaptive = true;
        a.command(
            Id::Settings,
            Cmd::ChooseImageVisibility(system::ImageVisibility::HideAll),
        )?;
        a.settings
            .render_with_theme(&a.prefs, None, "", Theme::new(en, false, false));
        let link = Cmd::ChooseImageVisibility(system::ImageVisibility::HideShelved);
        check_action(&a.settings.win, &link);
        a.settings.win.snapshot(&dir.join(if en {
            "shelf-privacy-en.png"
        } else {
            "shelf-privacy.png"
        }))?;
        a.command(Id::Settings, link.clone())?;
        a.settings.render(&a.prefs, None, "");
        assert!(a.settings.win.view.rect(&link).is_none());
        assert_eq!(a.settings.images.indexOfSelectedItem(), 0);
    }
    println!(
        "Inline shelf count, source switches, paused preferences, fixed/adaptive modes and localized choices passed"
    );
    Ok(())
}
fn check_context_actions(root: &Path, dir: &Path) -> Result<()> {
    let mut a = App::start(runtime::Hub::create(), true, Some(root.join("menu-check")))?;
    a.prefs.enabled = true;
    a.settings.select(panels::Page::Shelf);
    let sample = make_image(160., 90., BLUE, "Card")?;
    a.edit_data(move |s| {
        for _ in 0..3 {
            s.save_image(&sample, "Card", Target::Snapshot, false, 0)?;
        }
        s.history.add_text("First", None, 0)?;
        s.history.add_text("Last", None, 0)?;
        Ok(())
    });
    drain(&mut a)?;
    let check_menu = |a: &App| {
        for (i, item) in a.snap.shelf.iter().enumerate() {
            let cmds = a
                .shelf_menu(item)
                .into_iter()
                .map(|(_, cmd)| cmd)
                .collect::<Vec<_>>();
            let remove = |side| cmds.contains(&Cmd::Remove(item.id.clone(), side));
            assert!(remove(Remove::One));
            assert_eq!(remove(Remove::Left), i > 0);
            assert_eq!(remove(Remove::Right), i + 1 < a.snap.shelf.len());
            assert_eq!(cmds.contains(&Cmd::Undo), a.snap.can_undo);
        }
    };
    assert_eq!(a.snap.shelf.len(), 3);
    check_menu(&a);
    a.shelf_command(Cmd::Remove(a.snap.shelf[0].id.clone(), Remove::Right))?;
    drain(&mut a)?;
    assert_eq!(a.snap.shelf.len(), 1);
    check_menu(&a);
    a.settings.render(&a.prefs, None, "");
    assert_eq!(a.settings.removed, 2);
    check_action(&a.settings.win, &Cmd::Purge);
    a.settings.win.snapshot(&dir.join("shelf-removed.png"))?;
    a.shelf_command(Cmd::Undo)?;
    drain(&mut a)?;
    assert_eq!(a.snap.shelf.len(), 3);
    a.settings.render(&a.prefs, None, "");
    assert!(a.settings.win.view.rect(&Cmd::Purge).is_none());
    let choices = |a: &App| {
        a.selection_menu()
            .into_iter()
            .map(|(_, cmd)| cmd)
            .collect::<Vec<_>>()
    };
    let rows = a
        .snap
        .history
        .iter()
        .map(|row| row.id.clone())
        .collect::<Vec<_>>();
    let ids = rows.iter().map(String::as_str).collect::<Vec<_>>();
    assert!(!a.snap.history[0].image && !a.snap.history[1].image && a.snap.history[2].image);
    a.history.picks.start();
    assert_eq!(choices(&a), [Cmd::TogglePicks]);
    a.history.picks.select(ids[0], false, &ids)?;
    a.history.picks.select(ids[2], false, &ids)?;
    assert_eq!(choices(&a), [Cmd::TogglePicks]);
    a.history.picks.select(ids[2], false, &ids)?;
    a.history.picks.select(ids[1], false, &ids)?;
    assert_eq!(choices(&a), [Cmd::CopyPicks, Cmd::TogglePicks]);
    a.snap.history[0].rich = true;
    a.snap.history[0].info.combinable = false;
    assert_eq!(choices(&a), [Cmd::CopyPicks, Cmd::TogglePicks]);
    a.snap.history[0].info.combinable = true;
    assert_eq!(
        choices(&a),
        [Cmd::CopyPicks, Cmd::SubmitPlain, Cmd::TogglePicks]
    );
    a.snap.history.remove(0);
    assert_eq!(choices(&a), [Cmd::TogglePicks]);
    a.history.picks.stop();
    a.history.invalidate();
    a.history.win.panel.setAlphaValue(0.);
    a.history.win.panel.setIgnoresMouseEvents(true);
    assert!(!a.history.win.visible());
    a.command(Id::History, Cmd::SearchHistory)?;
    assert!(a.history.win.visible() && a.history.search.currentEditor().is_some());
    a.history
        .win
        .panel
        .makeFirstResponder(Some(&a.history.win.view));
    assert!(a.history.search.currentEditor().is_none());
    a.history.search.setStringValue(&ns("First"));
    a.command(Id::History, Cmd::SearchHistory)?;
    assert!(a.history.win.visible() && a.history.search.currentEditor().is_some());
    assert_eq!(a.history.search.stringValue().to_string(), "First");
    a.history.win.hide();
    println!(
        "Choice menus: invalid selections, rich text, edge cards, undo, purge, opening and refocusing search passed"
    );
    Ok(())
}
fn check_limits(root: &Path) -> Result<()> {
    let mut a = App::start(
        runtime::Hub::create(),
        true,
        Some(root.join("history-limit")),
    )?;
    let original = a.prefs.history;
    a.edit_data(|s| {
        for label in ["first", "second", "third"] {
            s.history.add_text(label, None, 0)?;
        }
        Ok(())
    });
    drain(&mut a)?;
    assert_eq!(a.snap.history.len(), 3);
    let keep = a.snap.history.last().unwrap().id.clone();
    a.command(Id::History, Cmd::PinHistory(keep.clone()))?;
    drain(&mut a)?;
    for invalid in [
        "-1",
        "1.3",
        "",
        "  ",
        "１２abc",
        "999999999999999999999999999",
        "+2",
    ] {
        a.command(Id::Settings, Cmd::CommitHistory(invalid.into()))?;
        assert!(!a.notice.is_empty());
        assert_eq!(a.prefs.history, original);
        assert_eq!(a.snap.history.len(), 3);
    }
    a.command(Id::Settings, Cmd::CommitHistory(" 2 ".into()))?;
    drain(&mut a)?;
    assert_eq!(a.snap.history.len(), 2);
    assert!(
        a.snap
            .history
            .iter()
            .any(|row| row.id == keep && row.pinned)
    );
    assert_eq!(a.prefs.history, 2);
    a.command(Id::Settings, Cmd::CommitHistory("0".into()))?;
    drain(&mut a)?;
    assert_eq!(a.prefs.history, 0);
    assert!(a.settings.saving_limit.is_none());
    a.settings.render(&a.prefs, None, "");
    assert_eq!(a.settings.limit.stringValue().to_string(), "0");
    println!("Inline history limit, invalid input, unlimited and pinned item checks passed");
    Ok(())
}
pub fn app(dir: &Path) -> Result<()> {
    let root = Temp(std::env::temp_dir().join(format!("Pastes-Checks-{}", pastes::id())));
    let mut a = App::start(runtime::Hub::create(), true, Some(root.0.join("data")))?;
    check_limits(&root.0)?;
    check_shelf_visibility(&root.0)?;
    check_shelf_controls(&root.0, dir)?;
    check_context_actions(&root.0, dir)?;
    check_panel_capture(&root.0)?;
    check_batch(&root.0.canonicalize()?)?;
    check_chinese_ocr(&mut a, dir)?;
    check_creation(&mut a, &root.0)?;
    a.settings.scroll = 0.;
    for (state, hint) in [
        (
            create::FinderState::Unknown,
            a.prefs.l("查看设置", "Check settings"),
        ),
        (
            create::FinderState::Disabled,
            a.prefs.l("未启用", "Disabled"),
        ),
        (create::FinderState::Enabled, a.prefs.l("已启用", "Enabled")),
        (create::FinderState::Running, a.prefs.l("运行中", "Running")),
    ] {
        a.settings.access.finder = state;
        a.settings.render(&a.prefs, None, "");
        let label = a.settings.win.view.label_for(&Cmd::FinderSettings).unwrap();
        assert!(
            label.contains(a.prefs.display_name()) && label.contains(hint),
            "{label}"
        );
    }
    let mut trial = a.prefs.clone();
    trial.debug = false;
    trial.dev = true;
    a.settings.access = access::Status {
        paste: false,
        paste_pending: false,
        capture: false,
        finder: create::FinderState::Disabled,
    };
    a.settings
        .render_with_theme(&trial, None, "", Theme::new(false, false, false));
    a.settings.win.snapshot(&dir.join("settings-new.png"))?;
    check_action(&a.settings.win, &Cmd::FinderHelp);
    assert!(a.settings.win.view.rect(&Cmd::RenameHelp).is_none());
    a.settings.access.finder = create::FinderState::Enabled;
    a.settings.render(&trial, None, "");
    check_action(&a.settings.win, &Cmd::RenameHelp);
    assert!(a.settings.win.view.rect(&Cmd::FinderHelp).is_none());
    a.settings.win.snapshot(&dir.join("settings-rename.png"))?;
    trial.new_files = false;
    a.settings.render(&trial, None, "");
    assert!(a.settings.win.view.rect(&Cmd::RenameHelp).is_none());
    trial.new_files = true;
    a.settings.access.finder = create::FinderState::Disabled;
    // Model a grant, revocation, and an OS that reports Accessibility first.
    for (paste, pending, expected) in [
        (true, false, "已允许"),
        (false, false, "请求授权"),
        (false, true, "等待生效"),
        (true, false, "已允许"),
    ] {
        a.apply_access(access::Status {
            paste,
            paste_pending: pending,
            ..a.settings.access
        });
        assert_eq!(a.history.needs_paste_access, !paste);
        a.settings.render(&trial, None, "");
        assert!(
            a.settings
                .win
                .view
                .label_for(&Cmd::AutoPaste)
                .unwrap()
                .contains(expected)
        );
        assert!(!a.settings.access.capture && !a.settings.access.finder.enabled());
    }
    a.settings.access = access::Status::default();
    println!(
        "Auto-paste grant, revocation, pending authorization and history footer synchronization passed"
    );
    assert_eq!(a.settings.win.bounds().w, 436.);
    if a.settings.win.bounds().h >= 556. {
        assert_eq!(a.settings.maximum, 0.);
    }
    assert!(!a.settings.language.isHidden() && !a.settings.limit.isHidden());
    let host = a.settings.win.panel.contentView().unwrap();
    assert!(
        host.hitTest(np(rr(a.settings.limit.frame()).center()))
            .unwrap()
            .downcast_ref::<NSTextField>()
            .is_some()
    );
    assert!(
        host.hitTest(np(rr(a.settings.language.frame()).center()))
            .unwrap()
            .downcast_ref::<NSPopUpButton>()
            .is_some()
    );
    assert_eq!(
        a.settings.language.numberOfItems() as usize,
        system::Language::ALL.len()
    );
    assert_eq!(
        a.settings.limit.stringValue().to_string(),
        a.prefs.history.to_string()
    );
    a.settings.access.finder = create::FinderState::Unknown;
    a.settings.scroll = 0.;
    assert!(!a.prefs.solid_panels);
    let normal = Theme::new(false, false, false);
    for solid in [true, false] {
        a.settings.render_with_theme(&a.prefs, None, "", normal);
        let switch = check_action(&a.settings.win, &Cmd::SolidPanels);
        let close = check_action(&a.settings.win, &Cmd::Close);
        assert!(switch.right() < close.x);
        a.command(Id::Settings, Cmd::SolidPanels)?;
        assert_eq!(a.prefs.solid_panels, solid);
        a.settings.render_with_theme(&a.prefs, None, "", normal);
        a.history
            .render_with_theme(&a.prefs, &a.snap, &a.thumbs, "", normal);
        for win in [&a.settings.win, &a.history.win] {
            assert_eq!(win.check_layout(), usize::from(!solid));
        }
        let label = a
            .settings
            .win
            .view
            .label_for(&Cmd::SolidPanels)
            .expect("opaque preference");
        assert!(label.contains(if solid { "已开启" } else { "已关闭" }));
    }
    println!("Local solid panel switch, system override and independent close button passed");
    for cmd in [
        Cmd::AutoPaste,
        Cmd::CapturePermission,
        Cmd::FinderSettings,
        Cmd::RevealApp,
    ] {
        a.command(Id::Settings, cmd)?;
        assert_eq!(a.settings.access, access::Status::default());
    }
    for (i, page) in panels::Page::ALL.into_iter().enumerate() {
        a.event(Event::Key(
            Id::Settings,
            Binding {
                code: 18 + i as u32,
                mods: CMD,
            },
        ))?;
        assert_eq!(a.settings.page, page);
    }
    a.command(Id::Settings, Cmd::SettingsPage(panels::Page::Shortcuts))?;
    a.command(Id::Settings, Cmd::Record(1))?;
    assert_eq!(a.settings.recording, Some(1));
    a.settings.scroll = 120.;
    a.command(Id::Settings, Cmd::SettingsPage(panels::Page::General))?;
    assert!(a.settings.recording.is_none());
    assert_eq!(a.settings.scroll, 0.);
    let pb = &a.board.raw;
    pb.clearContents();
    pb.setString_forType(&ns("第一条记录"), &ns("public.utf8-plain-text"));
    std::thread::sleep(Duration::from_millis(485));
    a.tick();
    drain(&mut a)?;
    assert_eq!(a.snap.history[0].content, "第一条记录");
    let first = a.snap.history[0].id.clone();
    a.command(Id::History, Cmd::PinHistory(first.clone()))?;
    drain(&mut a)?;
    assert!(a.snap.history[0].pinned);
    // A newer edit to the clipboard wins, even when the SQLite read has completed
    // and the callback is already in the reply queue.
    a.command(Id::History, Cmd::Paste(first.clone()))?;
    a.board.raw.clearContents();
    a.board
        .raw
        .setString_forType(&ns("Newer"), &ns("public.utf8-plain-text"));
    let external = a.board.raw.changeCount();
    drain(&mut a)?;
    assert_eq!(a.board.raw.changeCount(), external);
    assert_eq!(
        a.board
            .raw
            .stringForType(&ns("public.utf8-plain-text"))
            .unwrap()
            .to_string(),
        "Newer"
    );
    a.command(Id::History, Cmd::Paste(first.clone()))?;
    a.event(Event::Space)?;
    drain(&mut a)?;
    assert_eq!(a.board.raw.changeCount(), external);
    a.command(Id::History, Cmd::CopyHistory(first.clone()))?;
    a.command(Id::History, Cmd::CopyHistory(first))?;
    drain(&mut a)?;
    assert_eq!(
        a.board
            .raw
            .stringForType(&ns("public.utf8-plain-text"))
            .unwrap()
            .to_string(),
        "第一条记录"
    );
    assert!(a.board.poll().is_none());
    println!("Newer clipboard data and cancellation during an asynchronous history read passed");
    let data = make_image(1600., 1000., Color(0x345b8b, 1.), "Capture your next idea")?;
    let bytes = data.clone();
    let result = std::thread::spawn(move || {
        objc2::rc::autoreleasepool(|_| vision::recognize(vision::Input::Encoded(bytes), true))
    })
    .join()
    .expect("Vision worker")?;
    assert!(result.plain().to_lowercase().contains("capture"));
    assert!(!result.lines[0].letters.is_empty());
    let mut reader = reader::Reader::new(&data, &a.prefs)?;
    reader.finish(&a.prefs, Ok(result));
    check_action(&reader.win, &Cmd::CopyRead);
    reader.win.snapshot(&dir.join("ocr-en.png"))?;
    let recognized = reader.copy_text();
    assert!(recognized.to_lowercase().contains("capture"));
    reader.memo.field.setSelectedRange(NSRange::new(0, 7));
    assert_eq!(reader.copy_text().to_lowercase(), "capture");
    reader.mode(true, &a.prefs);
    reader.mode(false, &a.prefs);
    assert_eq!(reader.copy_text(), recognized);
    reader.check_selection(&a.prefs);
    drop(reader);
    println!("On-device Vision recognition and character range boxes passed");
    let thumb = board::thumbnail(&data, 120)?;
    let t = board::decode(&thumb)?;
    assert_eq!((t.pixelsWide(), t.pixelsHigh()), (120, 75));
    let frames = vec![capture::Frame {
        rect: rect(-800., 0., 800., 500.),
        bitmap: board::decode(&data)?,
    }];
    a.frozen(capture::Capture::simulated(frames)?)?;
    let n = *a.editors.keys().next().unwrap();
    let editor = a.editors.get_mut(&n).unwrap();
    editor.win.snapshot(&dir.join("screenshot-start.png"))?;
    editor.selection = Some(rect(110., 138., 570., 298.));
    editor.render(&a.prefs);
    editor.win.snapshot(&dir.join("screenshot.png"))?;
    let (png, bounds) = editor.output()?;
    let b = board::decode(&png)?;
    assert_eq!((b.pixelsWide(), b.pixelsHigh()), (1140, 596));
    assert_eq!(bounds, rect(-690., 138., 570., 298.));
    for cmd in (0..6)
        .map(Cmd::Tool)
        .chain((0..8).map(Cmd::Swatch))
        .chain((0..=4).map(Cmd::Size))
        .chain([Cmd::Reselect, Cmd::Hold, Cmd::Save, Cmd::Finish, Cmd::Close])
    {
        check_action(&editor.win, &cmd);
    }
    let slider = editor.win.view.rect(&Cmd::Size(4)).unwrap();
    let event = mouse_event(&editor.win, NSEventType::LeftMouseDown, slider.center());
    for (kind, x, expected) in [
        (Mouse::Down, slider.x + 1., 1.),
        (Mouse::Drag, slider.center().x, 21.),
        (Mouse::Up, slider.right() - 1., 40.),
    ] {
        a.editor_input(n, kind, pt(x, slider.center().y), &event)?;
        assert_eq!(a.editors[&n].doc.width, expected);
    }
    a.editor_command(n, Cmd::Size(1))?;
    check_text_editor(&mut a, n, dir)?;
    check_extra_tools(&mut a, n, dir)?;
    let editor = a.editors.get_mut(&n).unwrap();
    assert_eq!(editor.output()?.0, png);
    let d = &mut editor.doc;
    d.tool = Tool::Arrow;
    d.begin(pt(1170., 328.), 2.);
    d.update(pt(864., 416.));
    d.finish();
    d.tool = Tool::Rectangle;
    d.begin(pt(452., 428.), 1.);
    d.update(pt(1138., 570.));
    d.finish();
    d.undo();
    d.redo();
    d.tool = Tool::Select;
    d.selected = Some(1);
    editor.render(&a.prefs);
    editor.win.snapshot(&dir.join("annotation-editor.png"))?;
    let (marked, _) = editor.output()?;
    assert_ne!(marked, png);
    check_action(&editor.win, &Cmd::Delete);
    check_action(&editor.win, &Cmd::Undo);
    editor.busy = true;
    editor.render(&a.prefs);
    assert!(editor.win.view.rect(&Cmd::Finish).is_none());
    editor.win.snapshot(&dir.join("annotation-saving.png"))?;
    editor.busy = false;
    editor.doc.selected = None;
    editor.doc.tool = Tool::Pen;
    editor.render(&a.prefs);
    assert_eq!(
        editor.output()?.0,
        marked,
        "selection and toolbar must stay out of the image"
    );
    pastes::atomic_write(&dir.join("annotated.png"), &marked)?;
    let before = a.board.raw.changeCount();
    a.editor_command(n, Cmd::Hold)?;
    assert!(a.snap.shelf.is_empty());
    assert_eq!(before, a.board.raw.changeCount());
    let f = *a.floats.keys().next().unwrap();
    a.floats[&f].win.snapshot(&dir.join("floating.png"))?;
    // A directory in place of the manifest deterministically fails the commit.
    // The same held window must stay editable and retry without duplicates.
    let manifest = a.folder.join("CaptureLibrary/library.json");
    std::fs::create_dir(&manifest)?;
    a.float_command(f, Cmd::Return)?;
    drain(&mut a)?;
    assert!(!a.floats[&f].closing);
    assert!(a.snap.shelf.is_empty());
    assert_eq!(a.snap.history.len(), 1);
    std::fs::remove_dir(&manifest)?;
    a.float_command(f, Cmd::Return)?;
    drain(&mut a)?;
    assert!(a.floats.is_empty());
    assert_eq!(a.snap.shelf.len(), 1);
    assert_eq!(a.board.raw.changeCount(), before);
    let k = a.snap.shelf[0].id.clone();
    a.float_shelf(&k)?;
    drain(&mut a)?;
    assert!(a.snap.shelf.is_empty());
    let f = *a.floats.keys().next().unwrap();
    a.float_command(f, Cmd::Return)?;
    drain(&mut a)?;
    assert_eq!(a.snap.shelf[0].id, k);
    assert_eq!(a.snap.history.len(), 2);
    a.shelf_command(Cmd::Remove(k.clone(), Remove::One))?;
    drain(&mut a)?;
    assert!(a.snap.shelf.is_empty());
    a.shelf_command(Cmd::Undo)?;
    drain(&mut a)?;
    // Edit an existing floating item and verify the same item gets the new pixels.
    a.float_shelf(&k)?;
    drain(&mut a)?;
    let f = *a.floats.keys().next().unwrap();
    a.float_command(f, Cmd::EditFloat)?;
    let e = *a.editors.keys().next().unwrap();
    let origin = a.editors[&e].area.center();
    annotation_button(&mut a, e, Cmd::Tool(5))?;
    annotation_click(&mut a, e, origin, 1)?;
    write_annotation(&mut a, e, "Latest")?;
    a.editor_key(e, Binding { code: 76, mods: 0 })?;
    assert_eq!(a.editors[&e].doc.marks[0].text, "Latest");
    check_action(&a.editors[&e].win, &Cmd::Finish);
    a.editors[&e]
        .win
        .snapshot(&dir.join("floating-editor.png"))?;
    let expected = a.editors[&e].output()?.0;
    assert_ne!(a.floats[&f].data, expected);
    a.editor_command(e, Cmd::Finish)?;
    assert_eq!(a.floats[&f].data, expected);
    a.float_command(f, Cmd::Return)?;
    drain(&mut a)?;
    assert_eq!(a.snap.shelf[0].id, k);
    assert_eq!(std::fs::read(a.media_path(&a.snap.shelf[0])?)?, expected);
    assert_eq!(a.board.raw.changeCount(), before);
    a.shelf_command(Cmd::MediaCopy(k.clone()))?;
    drain(&mut a)?;
    assert_eq!(
        a.board.raw.dataForType(&ns("public.png")).unwrap().to_vec(),
        expected
    );
    assert!(a.board.poll().is_none());
    a.float_shelf(&k)?;
    drain(&mut a)?;
    let f = *a.floats.keys().next().unwrap();
    a.float_command(f, Cmd::Destroy)?;
    drain(&mut a)?;
    assert!(a.floats.is_empty() && a.snap.shelf.is_empty());
    assert!(a.snap.can_undo);
    a.render_shelf();
    for cmd in [Cmd::Shot, Cmd::Undo, Cmd::Import] {
        check_action(&a.shelf.win, &cmd);
    }
    a.shelf.win.snapshot(&dir.join("shelf-empty.png"))?;
    println!(
        "Floating image retry, edit, return with latest pixels, async shelf copy and destroy passed"
    );
    for (i, c) in [0x009fb4, 0x694bd6, 0xe98525, 0xfa2953, 0x007de9]
        .into_iter()
        .enumerate()
    {
        let bytes = make_image(
            if i == 1 { 240. } else { 640. },
            390.,
            Color(c, 1.),
            &format!("Ref {:02}", i + 1),
        )?;
        a.queue(
            true,
            move |s| s.save_image(&bytes, "Reference", Target::Copy, i == 0, 20),
            |_, r| {
                r.unwrap();
            },
        );
    }
    drain(&mut a)?;
    assert_eq!(a.snap.shelf.len(), 5);
    a.shelf.position(rect(0., 0., 1110., 900.));
    a.render_shelf();
    drain(&mut a)?;
    a.render_shelf();
    a.shelf.win.snapshot(&dir.join("shelf.png"))?;
    for i in &a.snap.shelf {
        check_action(&a.shelf.win, &Cmd::Media(i.id.clone()));
    }
    a.shelf.dropping = true;
    a.render_shelf();
    a.shelf.win.snapshot(&dir.join("shelf-drop.png"))?;
    a.shelf.dropping = false;
    a.render_shelf();
    a.frozen(vec![capture::Frame {
        rect: rect(0., 0., 800., 500.),
        bitmap: board::decode(&data)?,
    }])?;
    let n = *a.editors.keys().next().unwrap();
    a.editors.get_mut(&n).unwrap().selection = Some(rect(45., 30., 380., 220.));
    a.editor_command(n, Cmd::Finish)?;
    drain(&mut a)?;
    assert!(a.editors.is_empty());
    assert_eq!(a.snap.shelf.len(), 6);
    assert!(a.board.raw.dataForType(&ns("public.png")).is_some());
    assert!(a.board.poll().is_none());
    // A cancelled or failed Save As keeps the editor. A successful save is file-only.
    let image_count = a.snap.history.len();
    let board_count = a.board.raw.changeCount();
    a.frozen(capture::Capture::simulated(vec![
        capture::Frame {
            rect: rect(-1600., 0., 1600., 1000.),
            bitmap: board::decode(&data)?,
        },
        capture::Frame {
            rect: rect(0., 0., 800., 500.),
            bitmap: board::decode(&data)?,
        },
    ])?)?;
    let n = *a
        .editors
        .iter()
        .find(|(_, ed)| ed.area.w == 1600.)
        .unwrap()
        .0;
    let e = a.editors.get_mut(&n).unwrap();
    e.selection = Some(rect(12., 40., 320., 180.));
    let expected = e.output()?.0;
    a.editor_action(n, Cmd::Save, |_| None)?;
    assert_eq!(a.editors.len(), 2);
    let forbidden = a.folder.join("clipboard.sqlite");
    assert!(a.editor_action(n, Cmd::Save, |_| Some(forbidden)).is_err());
    assert!(a.capturing);
    let dest = root.0.join("Only-file.png");
    a.editor_action(n, Cmd::Save, |_| Some(dest.clone()))?;
    assert_eq!(std::fs::read(&dest)?, expected);
    assert!(a.editors.is_empty());
    assert_eq!(a.board.raw.changeCount(), board_count);
    assert_eq!(a.snap.history.len(), image_count);
    assert_eq!(a.snap.shelf.len(), 6);
    // Saving an edited copy from a shelf item writes both an independent file and a new item.
    let old = a.snap.shelf[0].clone();
    let from = a.media_path(&old)?;
    let original_bytes = std::fs::read(&from)?;
    a.shelf_command(Cmd::Edit(old.id.clone()))?;
    let n = *a.editors.keys().next().unwrap();
    let image_area = a.editors[&n].area;
    let anchor = pt(
        image_area.x + image_area.w * 0.16,
        image_area.y + image_area.h * 0.78,
    );
    annotation_button(&mut a, n, Cmd::Tool(5))?;
    annotation_click(&mut a, n, anchor, 1)?;
    write_annotation(&mut a, n, "批注")?;
    annotation_button(&mut a, n, Cmd::Swatch(7))?;
    a.editors[&n].win.snapshot(&dir.join("shelf-text.png"))?;
    annotation_button(&mut a, n, Cmd::TextAccept)?;
    assert_eq!(a.editors[&n].doc.marks[0].text, "批注");
    check_action(&a.editors[&n].win, &Cmd::SaveCopy);
    check_action(&a.editors[&n].win, &Cmd::Save);
    a.editors[&n].win.snapshot(&dir.join("shelf-editor.png"))?;
    let edited = root.0.join("Edited-copy.png");
    a.editor_action(n, Cmd::SaveCopy, |_| Some(edited.clone()))?;
    drain(&mut a)?;
    assert_eq!(a.snap.shelf.len(), 7);
    assert_eq!(std::fs::read(&from)?, original_bytes);
    assert_ne!(std::fs::read(&edited)?, original_bytes);
    assert_eq!(a.board.raw.changeCount(), board_count);
    assert!(a.editors.is_empty());
    println!(
        "1x/2x display crops, save cancellation, file-only output, clipboard, hold and edited copies passed"
    );
    let original = root.0.join("Test.mov");
    let bytes = include_bytes!("../../tests/fixtures/fade.mov");
    std::fs::write(&original, bytes)?;
    let trimmed = movie::check(&original)?;
    let count = a.snap.history.len();
    a.import_files(vec![original.clone(), original.clone()], false);
    a.import_file(trimmed, false, None, true);
    drain(&mut a)?;
    assert_eq!(
        a.snap
            .shelf
            .iter()
            .filter(|i| i.kind == pastes::library::Kind::Movie)
            .count(),
        2
    );
    assert_eq!(a.snap.history.len(), count);
    assert_eq!(std::fs::read(&original)?, bytes);
    a.render_shelf();
    drain(&mut a)?;
    a.render_shelf();
    a.shelf.win.snapshot(&dir.join("shelf-mixed.png"))?;
    let media = a
        .snap
        .shelf
        .iter()
        .find(|m| m.kind == pastes::library::Kind::Movie)
        .unwrap();
    let file = a.media_path(media)?;
    a.shelf_command(Cmd::MediaCopy(media.id.clone()))?;
    drain(&mut a)?;
    assert_eq!(board::files(&a.board.raw), std::slice::from_ref(&file));
    assert!(a.board.poll().is_none());
    assert_eq!(a.snap.history.len(), count, "Shelf copy added a duplicate");
    assert!(
        a.snap
            .shelf
            .iter()
            .any(|i| i.source.as_ref().is_some_and(|s| s.path == original))
    );
    a.open_movie(&original, false)?;
    a.open_movie(&original, true)?;
    assert_eq!(a.movies.len(), 2);
    for movie in a.movies.values_mut() {
        movie.check_ui(&a.prefs, dir)?;
    }
    a.movies.clear();
    let invalid = root.0.join("Invalid.mov");
    std::fs::write(&invalid, b"Not a movie")?;
    assert!(!movie::playable(&invalid));
    println!("AVFoundation thumbnail, duplicate import, one-second trim and AVKit players passed");
    check_file_click(&mut a, &root.0, &original)?;
    check_reference_shelf(&root.0, dir)
}
/// A file-capable receiver in the same process replaces Finder here. It reads
/// only URLs from the named board. The initial clipboard came from a URL array.
fn check_file_click(a: &mut App, root: &Path, movie: &Path) -> Result<()> {
    assert!(a.prefs.isolated);
    let dir = root.join("样片文件夹");
    std::fs::create_dir(&dir)?;
    let doc = root.join("分镜.docx");
    std::fs::write(&doc, b"Notes")?;
    let paths = vec![
        dir.canonicalize()?,
        doc.canonicalize()?,
        movie.canonicalize()?,
    ];
    let selection = FileSelection::capture(paths.clone())?;
    let urls = board::urls(&selection);
    let writers = urls
        .iter()
        .map(|u| ProtocolObject::from_ref(&**u))
        .collect::<Vec<_>>();
    let shelf = a.snap.shelf.len();
    a.board.raw.clearContents();
    assert!(a.board.raw.writeObjects(&NSArray::from_slice(&writers)));
    std::thread::sleep(Duration::from_millis(485));
    a.tick();
    drain(a)?;
    assert_eq!(a.snap.shelf.len(), shelf);
    assert_eq!(a.snap.history[0].files.as_ref(), Some(&selection));
    let key = a.snap.history[0].id.clone();
    a.command(Id::History, Cmd::CopyPaths(key.clone()))?;
    assert_eq!(
        a.board
            .raw
            .stringForType(&ns("public.utf8-plain-text"))
            .unwrap()
            .to_string(),
        selection.path_text()
    );
    assert!(a.board.poll().is_none());
    a.history.search.setStringValue(&ns("分镜"));
    a.history.check_query();
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    assert_eq!(a.history.first.as_ref(), Some(&key));
    let input = NSTextView::initWithFrame(NSTextView::alloc(mt()), nr(rect(0., 0., 360., 80.)));
    a.test_input = Some(input.clone());
    let own = std::process::id() as i32;
    a.focus.observe(own + 1, own);
    let point = check_action(&a.history.win, &Cmd::CopyHistory(key.clone())).center();
    for (kind, ty) in [
        (Mouse::Down, NSEventType::LeftMouseDown),
        (Mouse::Up, NSEventType::LeftMouseUp),
    ] {
        let event = mouse_event(&a.history.win, ty, point);
        a.event(Event::Mouse(Id::History, kind, point, event))?;
    }
    drain(a)?;
    std::thread::sleep(Duration::from_millis(40));
    a.tick();
    assert_eq!(input.string().to_string(), "", "File click sent Cmd+V");
    assert_eq!(board::files(&a.board.raw), paths);
    a.event(Event::Key(Id::History, Binding { code: 36, mods: 0 }))?;
    drain(a)?;
    std::thread::sleep(Duration::from_millis(40));
    a.tick();
    assert_eq!(input.string().to_string(), "", "File Return sent Cmd+V");
    assert_eq!(board::files(&a.board.raw), paths);
    // Explicit paste is still available through the file's context menu.
    a.command(Id::History, Cmd::Paste(key.clone()))?;
    drain(a)?;
    std::thread::sleep(Duration::from_millis(40));
    a.tick();
    assert_eq!(
        input.string().to_string(),
        format!("URLs\n{}", selection.path_text())
    );
    assert_eq!(board::files(&a.board.raw), paths);
    assert!(a.board.poll().is_none());
    std::fs::remove_file(doc)?;
    let generation = a.board.write(&Payload::Text("Keep".into(), None))?;
    a.command(Id::History, Cmd::Paste(key.clone()))?;
    drain(a)?;
    assert_eq!(a.board.raw.changeCount(), generation);
    assert!(a.notice.contains(a.prefs.l("不可用", "unavailable")));
    a.command(Id::History, Cmd::DeleteHistory(key))?;
    drain(a)?;
    assert!(dir.is_dir() && movie.is_file());
    println!(
        "File history: observed selection, copied paths, copy-only click and Return, explicit local paste, missing source and deletion passed"
    );
    Ok(())
}

/// Exercise ordinary changes and the per-kind switches without using Finder or
/// the general pasteboard. Keep the originals in their own scratch directory.
fn check_reference_shelf(root: &Path, dir: &Path) -> Result<()> {
    let mut a = App::start(
        runtime::Hub::create(),
        true,
        Some(root.join("reference-check")),
    )?;
    let folder = root.join("原文件");
    std::fs::create_dir(&folder)?;
    let folder = folder.canonicalize()?;
    let paths =
        ["旅行素材", "海边.mov", "分镜.pdf", "旁白.m4a", "项目.zip"].map(|name| folder.join(name));
    std::fs::create_dir(&paths[0])?;
    std::fs::write(paths[0].join("原件.txt"), b"Keep this file")?;
    std::fs::write(&paths[1], include_bytes!("../../tests/fixtures/fade.mov"))?;
    for path in &paths[2..] {
        std::fs::write(path, b"test")?;
    }
    let files = FileSelection::capture(paths.to_vec())?;
    assert!(!a.prefs.videos && !a.prefs.files && !a.prefs.enabled);
    let copy = |a: &mut App| -> Result<()> {
        let urls = board::urls(&files);
        let writers = urls
            .iter()
            .map(|u| ProtocolObject::from_ref(&**u))
            .collect::<Vec<_>>();
        a.board.raw.clearContents();
        assert!(a.board.raw.writeObjects(&NSArray::from_slice(&writers)));
        let generation = a.board.raw.changeCount();
        a.poll();
        drain(a)?;
        assert_eq!(
            a.board.raw.changeCount(),
            generation,
            "Listener must not rewrite the clipboard"
        );
        Ok(())
    };
    copy(&mut a)?;
    assert_eq!(a.snap.history[0].files.as_ref(), Some(&files));
    assert!(a.snap.shelf.is_empty());
    a.command(Id::Settings, Cmd::Toggle(system::VIDEOS))?;
    assert!(a.prefs.enabled);
    // Force a manifest write failure in this private store. The incoming
    // selection must still be available from history, in its original order.
    let manifest = a.folder.join("CaptureLibrary/library.json");
    std::fs::create_dir(&manifest)?;
    copy(&mut a)?;
    assert!(a.snap.shelf.is_empty());
    assert_eq!(a.snap.history[0].files.as_ref(), Some(&files));
    assert!(!a.notice.is_empty());
    std::fs::remove_dir(&manifest)?;
    a.notice.clear();
    let initial = a.snap.history[0].id.clone();
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    a.history.choose(&a.snap, &initial, false)?;
    assert!(a.history.picks.active);
    copy(&mut a)?;
    assert!(!a.history.picks.active);
    assert_eq!(a.snap.shelf.len(), 1);
    assert_eq!(a.media_path(&a.snap.shelf[0])?, paths[1]);
    let remaining = [&paths[0], &paths[2], &paths[3], &paths[4]].map(Clone::clone);
    let key = a.snap.history[0].id.clone();
    assert_eq!(
        a.snap.files(&key),
        Some(&FileSelection::capture(remaining.to_vec())?)
    );
    for (search, expected) in [
        ("海边.mov", None),
        ("分镜.pdf", Some(&key)),
        ("", Some(&key)),
    ] {
        a.history.search.setStringValue(&ns(search));
        assert!(a.history.check_query());
        a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
        assert_eq!(a.history.first.as_ref(), expected);
    }
    a.command(Id::History, Cmd::CopyHistory(key.clone()))?;
    drain(&mut a)?;
    assert_eq!(board::files(&a.board.raw), remaining);
    assert_eq!(a.snap.history.len(), 1);
    a.command(Id::History, Cmd::CopyPaths(key.clone()))?;
    assert!(
        !a.board
            .raw
            .stringForType(&ns(pastes::formats::TEXT))
            .unwrap()
            .to_string()
            .contains("海边.mov")
    );
    let video = a.snap.shelf[0].id.clone();
    a.shelf_command(Cmd::Remove(video, Remove::One))?;
    drain(&mut a)?;
    assert_eq!(a.snap.files(&key), Some(&files));
    a.command(Id::Settings, Cmd::Toggle(system::VIDEOS))?;
    a.command(Id::Settings, Cmd::Toggle(system::FILES))?;
    copy(&mut a)?;
    assert_eq!(a.snap.shelf.len(), 4);
    assert_eq!(
        a.snap.files(&key),
        Some(&FileSelection::capture(vec![paths[1].clone()])?)
    );
    assert!(
        a.snap
            .shelf
            .iter()
            .all(|i| i.kind == pastes::library::Kind::File)
    );
    a.command(Id::Settings, Cmd::Toggle(system::FILES))?;
    a.command(Id::Settings, Cmd::Toggle(system::ENABLED))?;
    drain(&mut a)?;
    assert_eq!(a.snap.files(&key), Some(&files));
    let key = a.snap.history[0].id.clone();
    let generation = a.board.raw.changeCount();
    for _ in 0..2 {
        a.command(Id::History, Cmd::AddFilesToShelf(key.clone()))?;
        drain(&mut a)?;
        assert!(a.prefs.enabled && !a.prefs.files && !a.prefs.videos);
        assert_eq!(a.snap.shelf.len(), 5);
        assert_eq!(a.board.raw.changeCount(), generation);
    }
    assert!(a.snap.history.is_empty());
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    assert!(a.history.first.is_none());
    a.event(Event::Key(Id::History, Binding { code: 36, mods: 0 }))?;
    drain(&mut a)?;
    assert_eq!(a.board.raw.changeCount(), generation);
    assert_eq!(a.shelf.win.view.drag_mask(), NSDragOperation::Copy);
    a.shelf.position(rect(0., 0., 950., 900.));
    a.render_shelf();
    drain(&mut a)?;
    a.render_shelf();
    a.shelf.win.snapshot(&dir.join("shelf-files.png"))?;
    let mut example = a.prefs.clone();
    example.videos = true;
    example.files = true;
    a.settings.select(panels::Page::Shelf);
    for (language, image) in [(false, "shelf-sources"), (true, "shelf-sources-en")] {
        example.language = system::Language::ALL[usize::from(language)];
        a.settings
            .render_with_theme(&example, None, "", Theme::new(language, false, false));
        check_action(&a.settings.win, &Cmd::Toggle(system::VIDEOS));
        check_action(&a.settings.win, &Cmd::Toggle(system::FILES));
        a.settings.win.snapshot(&dir.join(format!("{image}.png")))?;
    }
    for item in a.snap.shelf.clone() {
        let path = a.media_path(&item)?;
        assert!(paths.contains(&path));
        assert!(
            !a.folder
                .join("CaptureLibrary")
                .join(&item.filename)
                .exists()
        );
        check_action(&a.shelf.win, &Cmd::Media(item.id.clone()));
        if item.source.as_ref().unwrap().kind == FileKind::Folder {
            a.shelf.focus = Some(item.id);
            a.event(Event::Key(Id::Shelf, Binding { code: 8, mods: CMD }))?;
        } else {
            a.command(Id::Shelf, Cmd::MediaCopy(item.id))?;
        }
        drain(&mut a)?;
        assert_eq!(board::files(&a.board.raw), std::slice::from_ref(&path));
        assert!(a.board.poll().is_none());
        assert!(a.snap.history.is_empty());
    }
    assert!(a.snap.history.is_empty());
    let before = a.board.raw.changeCount();
    a.import_files(paths.to_vec(), true);
    drain(&mut a)?;
    assert!(a.snap.shelf.iter().all(|i| i.pinned));
    assert_eq!(a.snap.shelf.len(), paths.len());
    assert_eq!(
        a.board.raw.changeCount(),
        before,
        "Add to shelf must not write to the clipboard"
    );
    let moved = folder.join("移走.mov");
    let key = a
        .snap
        .shelf
        .iter()
        .find(|i| i.kind == pastes::library::Kind::Movie)
        .unwrap()
        .id
        .clone();
    std::fs::rename(&paths[1], &moved)?;
    let g = a.board.write(&Payload::Text("Keep".into(), None))?;
    a.command(Id::Shelf, Cmd::MediaCopy(key))?;
    drain(&mut a)?;
    assert_eq!(a.board.raw.changeCount(), g);
    assert_eq!(
        std::fs::read_dir(a.folder.join("CaptureLibrary"))?.count(),
        1
    );
    assert_eq!(std::fs::read_dir(&folder)?.count(), 5);
    assert_eq!(std::fs::read(paths[0].join("原件.txt"))?, b"Keep this file");
    println!(
        "Shelf reference switches, manual linking, mixed selection, original URLs, missing file and no duplicate passed"
    );
    Ok(())
}

/// Render into a new staging folder. Never change the checked-in artwork.
pub fn dev_iconset(source: &Path, out: &Path) -> Result<()> {
    std::fs::create_dir(out)?;
    for entry in std::fs::read_dir(source)? {
        let file = entry?.path();
        if file.extension().is_none_or(|s| s != "png") {
            continue;
        }
        let data = std::fs::read(&file)?;
        let w = board::decode(&data)?.pixelsWide() as f64;
        let original = board::image(&data).ok_or("Invalid app icon")?;
        let mut s = Scene::default();
        s.image(rect(0., 0., w, w), &original, 0.);
        let badge = rect(w * 0.08, w * 0.07, w * 0.84, w * 0.28);
        s.fill(badge, w * 0.05, Color(0xff9500, 1.));
        s.center(badge, "DEV", w * 0.22, 0.62, BLACK);
        pastes::atomic_write(
            &out.join(file.file_name().ok_or("Invalid icon path")?),
            &editor::raster(pt(w, w), &s)?,
        )?;
    }
    Ok(())
}
/// Exercise the delegate, a real scheduled timer and responder methods on hidden
/// panels. No global hotkeys, real keyboard input or general clipboard are used.
pub fn event_loop(a: &mut App) {
    // Exercise a URL delivered before applicationDidFinishLaunching returns.
    let uri = pastes::newfile::request_url("md", &a.folder);
    let urls = NSArray::from_retained_slice(&[NSURL::URLWithString(&ns(&uri)).unwrap()]);
    unsafe {
        let _: () =
            msg_send![&*a.hub,application:&*NSApplication::sharedApplication(mt()),openURLs:&*urls];
    }
    // A syntactically valid URL without the embedded extension's audit token
    // cannot enqueue a write. Two trusted early actions must both be drained.
    assert!(!runtime::launching_from_finder());
    let dest = Temp(std::env::temp_dir().join(format!("Pastes-Early-{}", pastes::id())));
    std::fs::create_dir(&dest.0).unwrap();
    for kind in ["md", "txt"] {
        dispatch(Event::NewFile(kind, dest.0.clone()));
    }
    assert!(runtime::launching_from_finder());
    let sample = "AppKit 事件回调";
    a.board.raw.clearContents();
    assert!(
        a.board
            .raw
            .setString_forType(&ns(sample), &ns("public.utf8-plain-text"))
    );
    a.after(10, move |a| {
        assert!(dest.0.join("未命名.md").is_file());
        assert!(dest.0.join("未命名.txt").is_file());
        assert!(a.finder_rename.is_none());
        drop(dest);
        begin_events(a);
        let id = floating_events(a);
        a.after(80, move |a| {
            assert!(a.history.pinned && a.prefs.english() && !a.prefs.copied);
            assert!(a.prefs.new_files);
            assert!(a.prefs.history == 41 || a.settings.saving_limit == Some(41));
            assert_eq!(a.prefs.images,system::ImageVisibility::ShowAll);
            assert_eq!(a.settings.saving_shelf.unwrap_or((a.prefs.adaptive,a.prefs.shelf)),(true,28));
            println!("Inline shelf editing, redraw, cancel, both Return keys, focus loss and native menus passed");
            println!("Native history editing, Escape, Return, popup selection and accessibility button dispatch passed");
            assert_eq!(a.prefs.bindings[1].label(), "F1");
            assert!(a.settings.recording.is_none());
            assert!(!a.floats[&id].win.visible());
            assert!((a.floats[&id].zoom.scale - 1.25).abs() < 0.001);
            assert!((a.floats[&id].win.frame().w - 424.).abs() < 1.);
            a.float_command(id, Cmd::Destroy).unwrap();
            assert!(a.floats.is_empty());
            println!("Passive panels, floating selection, drag, pinch, scroll, deselection and discard passed");
            verify_sample(a, sample);
        });
    });
}
fn mouse_event(win: &Window, ty: NSEventType, p: Point) -> R<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        ty, np(p), NSEventModifierFlags::empty(), 0., win.panel.windowNumber(), None, 1, 1, 1.,
    ).unwrap()
}
fn floating_events(a: &mut App) -> u64 {
    assert!(!a.shelf.preview.panel.canBecomeKeyWindow());
    assert!(a.shelf.win.panel.canBecomeKeyWindow());
    let id = a.next();
    let data = make_image(320., 200., BLUE, "Pinch").unwrap();
    a.present_float(id, data, None, Some(rect(60., 60., 320., 200.)), None)
        .unwrap();
    let win = &a.floats[&id].win;
    let gestures = win.view.gestureRecognizers();
    let magnifier = gestures
        .iter()
        .find_map(|g| g.downcast::<NSMagnificationGestureRecognizer>().ok())
        .expect("pinch recognizer");
    let pinch = |delta| {
        magnifier.setMagnification(delta);
        // Invoke the recognizer's action on its real view, without posting any input.
        unsafe {
            let _: () = msg_send![&*win.view,pinch:&*magnifier];
        }
        assert_eq!(magnifier.magnification(), 0.);
    };
    let point = pt(20., 20.);
    let down = mouse_event(win, NSEventType::LeftMouseDown, point);
    let drag = mouse_event(win, NSEventType::LeftMouseDragged, point + pt(16., 7.));
    let up = mouse_event(win, NSEventType::LeftMouseUp, point);
    pinch(0.5);
    win.view.mouseDown(&down);
    win.view.mouseDragged(&drag);
    pinch(0.5);
    win.view.mouseUp(&up);
    pinch(0.25);
    dispatch(Event::Mouse(Id::Floating(id), Mouse::Scroll, point, up));
    dispatch(Event::Key(Id::Floating(id), Binding { code: 53, mods: 0 }));
    pinch(0.5);
    id
}
fn begin_events(a: &mut App) {
    let icon = a
        .hooks
        .as_ref()
        .and_then(|h| h.status.button(mt()))
        .and_then(|button| button.image())
        .expect("Pastes menu bar icon");
    assert!(icon.isTemplate());
    assert_eq!(icon.size(), NSSize::new(18., 18.));
    assert_eq!(
        icon.accessibilityDescription().as_deref(),
        Some(&*ns(a.prefs.display_name()))
    );
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    let win = &a.history.win;
    let p = win.view.rect(&Cmd::KeepPanel).unwrap().center();
    for ty in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        let e = mouse_event(win, ty, p);
        if ty == NSEventType::LeftMouseDown {
            win.view.mouseDown(&e)
        } else {
            win.view.mouseUp(&e)
        }
    }
    a.settings.scroll = 10000.;
    a.settings.render(&a.prefs, None, "");
    check_action(&a.settings.win, &Cmd::Toggle(system::NEW_FILES));
    a.settings.scroll = 0.;
    a.settings.render(&a.prefs, None, "");
    check_action(&a.settings.win, &Cmd::FinderSettings);
    a.command(Id::Settings, Cmd::SetHistory).unwrap();
    let field = a
        .settings
        .limit
        .currentEditor()
        .expect("inline native editor");
    field.setString(&ns("73"));
    a.command(Id::Settings, Cmd::CommitShelf("-3".into()))
        .unwrap();
    assert!(a.settings.limit.currentEditor().is_some());
    a.notice.clear();
    a.settings.render(&a.prefs, None, "");
    assert_eq!(field.string().to_string(), "73");
    a.event(Event::Key(Id::Settings, Binding { code: 53, mods: 0 }))
        .unwrap();
    assert_eq!(
        a.settings.limit.stringValue().to_string(),
        a.prefs.history.to_string()
    );
    a.command(Id::Settings, Cmd::SetHistory).unwrap();
    let field = a
        .settings
        .limit
        .currentEditor()
        .expect("history field re-entry");
    field.setString(&ns("40"));
    a.event(Event::Key(Id::Settings, Binding { code: 36, mods: 0 }))
        .unwrap();
    assert!(a.settings.limit.currentEditor().is_none());
    a.command(Id::Settings, Cmd::SetHistory).unwrap();
    a.settings
        .limit
        .currentEditor()
        .unwrap()
        .setString(&ns("41"));
    a.settings.finish_edit();
    assert!(a.settings.limit.currentEditor().is_none());
    // Exercise the actual AppKit field delegate while switching between pages.
    // Commits of the two limits arrive through the same deferred event queue.
    a.settings.select(panels::Page::Shelf);
    a.settings.scroll = 10000.;
    a.settings.render(&a.prefs, None, "");
    check_action(&a.settings.win, &Cmd::SetShelf);
    assert!(a.settings.limit.isHidden());
    a.command(Id::Settings, Cmd::SetShelf).unwrap();
    let edit = a.settings.shelf_limit.currentEditor().unwrap();
    edit.setString(&ns("71"));
    a.command(Id::Settings, Cmd::CommitHistory("-3".into()))
        .unwrap();
    assert!(a.settings.shelf_limit.currentEditor().is_some());
    a.notice.clear();
    a.settings.render(&a.prefs, None, "");
    assert_eq!(edit.string().to_string(), "71");
    a.event(Event::Key(Id::Settings, Binding { code: 53, mods: 0 }))
        .unwrap();
    assert_eq!(
        a.settings.shelf_limit.stringValue().to_string(),
        a.prefs.shelf.to_string()
    );
    for (value, code) in [("26", 36), ("27", 76)] {
        a.command(Id::Settings, Cmd::SetShelf).unwrap();
        a.settings
            .shelf_limit
            .currentEditor()
            .unwrap()
            .setString(&ns(value));
        a.event(Event::Key(Id::Settings, Binding { code, mods: 0 }))
            .unwrap();
        assert!(!a.settings.editing_limit());
    }
    a.command(Id::Settings, Cmd::SetShelf).unwrap();
    a.settings
        .shelf_limit
        .currentEditor()
        .unwrap()
        .setString(&ns("28"));
    a.settings.finish_edit();
    assert!(!a.settings.editing_limit());
    for button in [&a.settings.images, &a.settings.shelf_mode] {
        button.selectItemAtIndex(1);
        assert!(unsafe { button.sendAction_to(button.action(), button.target().as_deref()) });
    }
    a.settings.select(panels::Page::General);
    a.settings.render(&a.prefs, None, "");
    assert!(
        a.settings.shelf_limit.isHidden()
            && a.settings.shelf_mode.isHidden()
            && a.settings.images.isHidden()
    );
    let lang = &a.settings.language;
    assert_eq!(lang.indexOfSelectedItem(), 0);
    lang.selectItemAtIndex(1);
    // The popup's configured action is the selector on its own canvas.
    assert!(unsafe { lang.sendAction_to(lang.action(), lang.target().as_deref()) });
    assert!(
        a.settings
            .win
            .view
            .check_accessibility(&Cmd::Toggle(system::NEW_FILES))
    );
    assert!(
        a.settings
            .win
            .view
            .check_accessibility(&Cmd::Toggle(system::NEW_FILES))
    );
    a.context.push((Id::Settings, Cmd::Toggle(system::COPIED)));
    let item = NSMenuItem::new(mt());
    item.setTag(0);
    // This is our own target/action, sent synchronously during timer handling.
    unsafe {
        let _: () = msg_send![&*a.hub,chosen:&*item];
    }
    a.settings.select(panels::Page::Shortcuts);
    a.record(Some(1));
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::empty(), 0., a.settings.win.panel.windowNumber(),
        None, &ns(""), &ns(""), false, 122,
    ).unwrap();
    a.settings.win.view.keyDown(&event);
    test_services(a).unwrap();
    let board = board::Board::new(true);
    let service_dir = Temp(std::env::temp_dir().join(format!("Pastes-Service-{}", pastes::id())));
    std::fs::create_dir(&service_dir.0).unwrap();
    let folder = service_dir.0.canonicalize().unwrap();
    let selection = FileSelection::capture(vec![folder.clone()]).unwrap();
    let mut board = board;
    board.write(&Payload::Files(selection)).unwrap();
    unsafe {
        let mut error: *mut NSString = std::ptr::null_mut();
        let _: () = msg_send![&*a.hub,createInPastesFolder:&*board.raw,userData:None::<&NSString>,error:&raw mut error];
        assert!(error.is_null());
    }
    a.after(20, move |a| {
        assert!(a.finder_rename.is_none());
        assert!(
            a.context
                .iter()
                .any(|(_, c)| matches!(c, Cmd::NewAt(d,"txt") if d==&folder))
        );
        assert!(std::fs::read_dir(&service_dir.0).unwrap().next().is_none());
        drop(service_dir);
        println!(
            "Untrusted URL rejection, early Finder actions and new-file folder service passed"
        );
    });
}
fn verify_sample(a: &mut App, sample: &'static str) {
    if a.pending == 0
        && a.snap.history.iter().any(|x| x.content == sample)
        && !a.snap.shelf.is_empty()
    {
        assert_eq!(a.snap.shelf.len(), 1);
        assert!(a.snap.shelf[0].pinned);
        assert_eq!(a.snap.history.len(), 2);
        assert_eq!(a.prefs.history, 41);
        assert_eq!(a.settings.saving_limit, None);
        println!("Finder service callback, duplicate import and pinned media passed");
        test_copy_service(a).unwrap();
        a.after(160, move |a| verify_copy_service(a, sample));
    } else {
        a.after(80, move |a| verify_sample(a, sample))
    }
}
// Resolve the actual generated shortcut through a private native menu. Its
// only target reads the named test board, never NSPasteboard.general.
struct Receiver {
    input: R<NSTextView>,
    board: R<NSPasteboard>,
}
define_class!(
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    #[ivars=Receiver]
    struct PasteReceiver;
    impl PasteReceiver {
        #[unsafe(method(paste:))]
        fn paste(&self, _item: &NSMenuItem) {
            let target = self.ivars();
            let files = board::files(&target.board);
            if files.is_empty() {
                assert!(target.input.readSelectionFromPasteboard(&target.board));
            } else {
                let text=files.iter().map(|p|p.to_string_lossy()).collect::<Vec<_>>().join("\n");
                target.input.setString(&ns(&format!("URLs\n{text}")));
            }
        }
    }
);
pub(super) fn local_paste(input: R<NSTextView>, board: &R<NSPasteboard>) {
    let this = PasteReceiver::alloc(mt()).set_ivars(Receiver {
        input,
        board: board.clone(),
    });
    let target: R<PasteReceiver> = unsafe { msg_send![super(this), init] };
    let menu = NSMenu::new(mt());
    menu.setAutoenablesItems(false);
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mt()),
            &ns("Paste"),
            Some(sel!(paste:)),
            &ns("v"),
        )
    };
    unsafe { item.setTarget(Some(&target)) };
    item.setEnabled(true);
    menu.addItem(&item);
    let [down, _up] = board::paste_events().unwrap();
    let event = NSEvent::eventWithCGEvent(&down).unwrap();
    assert!(menu.performKeyEquivalent(&event));
}

/// Exercise the view's real mouseDown/mouseUp callbacks, async database read,
/// named board write and run-loop handoff. Only the final receiver is local.
fn check_history_paste(a: &mut App, sample: &'static str) {
    assert!(a.prefs.isolated);
    let input = NSTextView::initWithFrame(NSTextView::alloc(mt()), nr(rect(0., 0., 360., 80.)));
    input.setRichText(false);
    input.setString(&ns("甲乙"));
    input.setSelectedRange(NSRange::new(1, 0));
    a.test_input = Some(input.clone());
    let own = std::process::id() as i32;
    a.focus.observe(own + 1, own);
    a.history.pinned = false;
    a.history.search.setStringValue(&ns("事件"));
    a.history.check_query();
    a.history.render(&a.prefs, &a.snap, &a.thumbs, "");
    let key = a.history.first.clone().expect("matching history row");
    let win = &a.history.win;
    assert!(
        win.panel
            .styleMask()
            .contains(NSWindowStyleMask::NonactivatingPanel)
    );
    assert!(win.panel.becomesKeyOnlyIfNeeded());
    assert!(!win.view.needsPanelToBecomeKey());
    assert!(a.history.search.needsPanelToBecomeKey());
    let p = win.view.rect(&Cmd::Paste(key.clone())).unwrap().center();
    win.view
        .mouseDown(&mouse_event(win, NSEventType::LeftMouseDown, p));
    win.view
        .mouseUp(&mouse_event(win, NSEventType::LeftMouseUp, p));
    a.after(180, move |a| {
        assert_eq!(input.string().to_string(), format!("甲{sample}乙"));
        assert_eq!(input.selectedRange(), NSRange::new(1 + sample.encode_utf16().count(), 0));
        assert!(!a.history.win.visible());
        a.history.pinned = true;
        input.setString(&ns("左替换右"));
        input.setSelectedRange(NSRange::new(1, 2));
        dispatch(Event::Key(Id::History, Binding { code: 36, mods: 0 }));
        a.after(180, move |a| {
            assert_eq!(input.string().to_string(), format!("左{sample}右"));
            input.setString(&ns("只复制"));
            a.command(Id::History, Cmd::CopyHistory(key.clone())).unwrap();
            a.after(160, move |a| {
                assert_eq!(input.string().to_string(), "只复制");
                let generation = a.board.raw.changeCount();
                a.command(Id::History, Cmd::Paste(key)).unwrap();
                // An outside click in the same process invalidates an in-flight read,
                // even while the panel is pinned and the PID hasn't changed.
                a.event(Event::Outside(false)).unwrap();
                a.after(160, move |a| {
                    assert_eq!(a.pending, 0);
                    assert_eq!(a.board.raw.changeCount(), generation);
                    assert_eq!(input.string().to_string(), "只复制");
                    println!("History click at caret, Return replacing selection, copy-only and outside-click cancellation passed");
                    check_paste_choices(a);
                });
            });
        });
    });
}
fn check_paste_choices(a: &mut App) {
    use pastes::formats::{Flavor, HTML, Packet, TEXT};
    let packet = Packet {
        text: "A".into(),
        items: vec![vec![
            Flavor::new(HTML, b"<b>A</b>".to_vec()),
            Flavor::new(TEXT, b"A".to_vec()),
        ]],
        partial: false,
    };
    a.queue(true,move|s|{
        let x=s.history.remember(&Payload::Rich(packet),0)?;
        let y=s.history.remember(&Payload::Text("  B\n".into(),None),0)?;
        let z=s.history.remember(&Payload::Text("C".into(),None),0)?;
        Ok((x,y,z))
    },move|a,result|{
        let (x,y,z)=result.unwrap();
        let input=a.test_input.clone().unwrap();
        a.history.search.setStringValue(&ns(""));a.history.check_query();
        a.history.render(&a.prefs,&a.snap,&a.thumbs,"");
        let own=std::process::id() as i32;a.focus.observe(own+1,own);
        input.setString(&ns(""));input.setSelectedRange(NSRange::new(0,0));
        let n=a.snap.history.len();
        for k in [&z,&x,&y]{a.command(Id::History,Cmd::Pick(k.clone(),false)).unwrap();}
        assert_eq!(a.history.picks.ids(),[z,x.clone(),y]);
        assert!(matches!(a.history.picks.action(&a.snap.history),pastes::selection::Action::Text{plain:true}));
        dispatch(Event::Key(Id::History,Binding{code:36,mods:0}));
        a.after(180,move|a|{
            assert_eq!(input.string().to_string(),"C\nA\n  B\n");
            assert!(a.board.raw.dataForType(&ns(HTML)).is_none());
            assert_eq!(a.snap.history.len(),n);assert!(!a.history.picks.active);
            let rich=Payload::Rich(Packet{text:"A".into(),items:vec![vec![Flavor::new(HTML,b"<b>A</b>".to_vec()),Flavor::new(TEXT,b"A".to_vec())]],partial:false});
            let original=a.board.write(&rich).unwrap();a.board.live=Some((x.clone(),original));
            input.setString(&ns(""));input.setSelectedRange(NSRange::new(0,0));
            a.command(Id::History,Cmd::Paste(x.clone())).unwrap();
            a.after(160,move|a|{
                assert_eq!(input.string().to_string(),"A");assert_eq!(a.board.raw.changeCount(),original);
                assert_eq!(a.board.raw.dataForType(&ns(HTML)).unwrap().to_vec(),b"<b>A</b>");
                input.setString(&ns(""));input.setSelectedRange(NSRange::new(0,0));
                a.command(Id::History,Cmd::PastePlain(x)).unwrap();
                a.after(160,move|a|{
                    assert_eq!(input.string().to_string(),"A");assert!(a.board.raw.dataForType(&ns(HTML)).is_none());
                    assert_ne!(a.board.raw.changeCount(),original);
                    println!("One C-A-B paste, whitespace, live native formats and plain-text override passed");
                    dispatch(Event::Space);check_text_keys(a).unwrap()
                });
            });
        });
    });
}
/// No global events. Drive the actual AppKit field editor in a synthetic
/// capture window, with the main run loop processing delegate callbacks.
fn check_text_keys(a: &mut App) -> Result<()> {
    assert!(a.prefs.isolated && !a.capturing);
    let before = a.board.raw.changeCount();
    let image = make_image(800., 500., BLUE, "Edit")?;
    a.frozen(vec![capture::Frame {
        rect: rect(0., 0., 800., 500.),
        bitmap: board::decode(&image)?,
    }])?;
    let n = *a.editors.keys().next().unwrap();
    let e = a.editors.get_mut(&n).unwrap();
    e.selection = Some(rect(100., 135., 600., 330.));
    e.render(&a.prefs);
    let point = pt(236., 352.);
    annotation_button(a, n, Cmd::Tool(5))?;
    annotation_click(a, n, point, 1)?;
    let field = annotation_field(a, n);
    let text = field.clone();
    assert!(
        a.editors[&n]
            .win
            .panel
            .firstResponder()
            .is_some_and(|v| v.downcast_ref::<NSTextView>() == Some(&*text))
    );
    assert!(
        NSApplication::sharedApplication(mt())
            .modalWindow()
            .is_none()
    );
    for (code, c) in [(8, "c"), (9, "v"), (7, "x"), (0, "a"), (6, "z")] {
        let win = &a.editors[&n].win;
        let event=NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,NSPoint::ZERO,NSEventModifierFlags::Command,0.,win.panel.windowNumber(),None,&ns(c),&ns(c),false,code).unwrap();
        assert!(
            !win.view.performKeyEquivalent(&event),
            "Canvas stole Command-{c}"
        );
    }
    // Use the same UTF-16 ranges an input method would send to the field.
    unsafe {
        text.setMarkedText_selectedRange_replacementRange(
            &ns("zhong"),
            NSRange::new(5, 0),
            NSRange::new(0, 0),
        );
        assert!(text.hasMarkedText());
        let delegate = field.delegate().unwrap();
        for command in [sel!(insertNewline:), sel!(cancelOperation:)] {
            let handled: bool = msg_send![&*delegate,textView:&*text,doCommandBySelector:command];
            assert!(
                !handled,
                "An active composition belongs to the input method"
            );
        }
        text.insertText_replacementRange(&ns("中文输入"), NSRange::new(0, 5));
        assert!(!text.hasMarkedText());
        // Dispatch on another run-loop turn, outside App::tick's mutable
        // borrow. This also exercises immediate delegate teardown on Return.
        let send = block2::RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| {
            NSTextInputClient::doCommandBySelector(&*text, sel!(insertNewline:));
        });
        let _ = NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.001, false, &send);
    }
    a.after(80, move |a| {
        assert!(a.capturing);
        let e = &a.editors[&n];
        assert_eq!(e.doc.marks.len(), 1);
        assert_eq!(e.doc.marks[0].text, "中文输入");
        assert!(
            e.win
                .panel
                .firstResponder()
                .is_some_and(|v| v.downcast_ref::<ui::Canvas>().is_some())
        );
        annotation_button(a, n, Cmd::Tool(5)).unwrap();
        annotation_click(a, n, pt(450., 300.), 1).unwrap();
        let text = annotation_field(a, n);
        unsafe {
            text.insertText_replacementRange(&ns("Discard"), NSRange::new(0, 0));
            NSTextInputClient::doCommandBySelector(&*text, sel!(cancelOperation:));
        }
        a.after(80, move |a| {
            let e = &a.editors[&n];
            assert!(a.capturing && e.doc.tool == Tool::Select);
            assert_eq!(e.doc.marks.len(), 1);
            assert_eq!(a.board.raw.changeCount(), before);
            assert!(e.win.view.rect(&Cmd::Tool(5)).is_some());
            println!(
                "Native field focus, marked input, editing shortcuts, Return and Escape passed"
            );
            a.close_editors();
            test_ocr_responder(a).unwrap();
        });
    });
    Ok(())
}
/// Drive the actual responder methods on a hidden 2x canvas. No global
/// event or interaction with another application is involved.
fn test_ocr_responder(a: &mut App) -> Result<()> {
    let before = a.board.raw.changeCount();
    let mut s = Scene::default();
    s.fill(rect(0., 0., 2880., 1800.), 0., WHITE);
    for (i, line) in [
        "Project notes",
        "Review the release on Monday",
        "Pastes 2026",
        "Confirm the next build",
    ]
    .iter()
    .enumerate()
    {
        s.text(
            rect(310., 1280. - i as f64 * 61., 1240., 50.),
            *line,
            32.,
            0.12,
            NAVY,
        );
    }
    let image = editor::raster(pt(2880., 1800.), &s)?;
    a.reading.screen_request = true;
    a.frozen(vec![capture::Frame {
        rect: rect(0., 0., 1440., 900.),
        bitmap: board::decode(&image)?,
    }])?;
    let id = *a.editors.keys().next().unwrap();
    a.after(12, move |app| check_ocr_responder(app, id, before));
    Ok(())
}
fn check_ocr_responder(a: &mut App, n: u64, before: isize) {
    if a.pending != 0 {
        a.after(40, move |a| check_ocr_responder(a, n, before));
        return;
    }
    assert!(a.reading.panel.is_none() && a.capturing);
    let win = &a.editors[&n].win;
    check_action(win, &Cmd::SelectTextAll);
    let pos = pt(185., (1280. - 122. + 25.) / 2.);
    win.view
        .mouseDown(&mouse_event(win, NSEventType::LeftMouseDown, pos));
    win.view
        .mouseUp(&mouse_event(win, NSEventType::LeftMouseUp, pos));
    // Exercise the same path used by AppKit desktop notifications in the gap
    // between selection and Command-C. This fixture belongs to no real screen.
    runtime::desktop_notification(Event::Rescreen);
    runtime::desktop_notification(Event::Space);
    a.after(36,move|a|{
        let win=&a.editors.get(&n).expect("desktop notification interrupted isolated OCR").win;
        check_action(win,&Cmd::CopyScreenText);
        assert_eq!(a.board.raw.changeCount(),before);
        let cmd_c=NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,NSPoint::ZERO,NSEventModifierFlags::Command,0.,win.panel.windowNumber(),None,&ns("c"),&ns("c"),false,8).unwrap();
        assert!(win.view.performKeyEquivalent(&cmd_c));
        a.after(80,move|a|{
            let copy=a.board.raw.stringForType(&ns(pastes::formats::TEXT)).unwrap().to_string();
            assert!(!a.capturing&&a.editors.is_empty()&&a.reading.panel.is_none());
            assert!(copy.contains("2026")&&!copy.contains('\n'),"2x text selection: {copy}");
            assert!(a.board.raw.dataForType(&ns("public.png")).is_none());
            println!("Isolated screen text selection survived desktop notifications");
            println!("Retina 2x 16pt text, native mouse and Command-C callbacks copied only: {copy}");
            a.command(Id::History,Cmd::Quit).unwrap();
        });
    });
}
fn test_copy_service(a: &App) -> Result<()> {
    let base = a.folder.canonicalize()?;
    let folder = base.join("Service folder");
    let movie = base.join("Service video.mov");
    std::fs::create_dir(&folder)?;
    std::fs::write(&movie, include_bytes!("../../tests/fixtures/fade.mov"))?;
    let pb = board::Board::new(true);
    let selection = FileSelection::capture(vec![folder, movie])?;
    let urls = board::urls(&selection);
    let writers = urls
        .iter()
        .map(|u| ProtocolObject::from_ref(&**u))
        .collect::<Vec<_>>();
    pb.raw.clearContents();
    assert!(pb.raw.writeObjects(&NSArray::from_slice(&writers)));
    unsafe {
        let mut error: *mut NSString = std::ptr::null_mut();
        let _: () = msg_send![&*a.hub,copySelectionToPastes:&*pb.raw,userData:None::<&NSString>,error:&raw mut error];
        assert!(error.is_null());
    }
    Ok(())
}
fn verify_copy_service(a: &mut App, sample: &'static str) {
    if a.pending != 0 {
        a.after(50, move |a| verify_copy_service(a, sample));
        return;
    }
    let base = a.folder.canonicalize().unwrap();
    let paths = [base.join("Service folder"), base.join("Service video.mov")];
    assert_eq!(board::files(&a.board.raw), paths);
    assert!(a.board.poll().is_none());
    assert_eq!(a.snap.history.len(), 3);
    assert_eq!(
        a.snap.history[0].files.as_ref().unwrap(),
        &FileSelection::capture(paths.to_vec()).unwrap()
    );
    assert_eq!(a.snap.shelf.len(), 1);
    println!(
        "Copy-to-clipboard service preserved the folder and movie URLs as one selection, without shelf import"
    );
    check_history_paste(a, sample);
}
fn test_services(a: &App) -> Result<()> {
    let file = a.folder.join("Service.png");
    std::fs::write(
        &file,
        include_bytes!("../../assets/AppIcon.iconset/icon_32x32.png"),
    )?;
    let pb = board::Board::new(true);
    pb.raw.clearContents();
    let paths = NSArray::from_retained_slice(&[ns(&file.to_string_lossy())]);
    // The Services API accepts the legacy filenames property list. Dispatch
    // it twice, exercising the actual exported selector on the delegate.
    unsafe {
        assert!(
            pb.raw
                .setPropertyList_forType(&paths, &ns("NSFilenamesPboardType"))
        );
        for _ in 0..2 {
            let mut error: *mut NSString = std::ptr::null_mut();
            let _: () = msg_send![&*a.hub,addToCaptureShelf:&*pb.raw,userData:None::<&NSString>,error:&raw mut error];
            assert!(error.is_null());
        }
    }
    Ok(())
}
