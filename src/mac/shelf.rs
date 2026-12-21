//! The shelf occupies the top of the pointer's display. Floating items own
//! their files but do not participate in layout until returned successfully.
use super::*;
use pastes::{
    library::{Item, Kind, Remove, Target},
    watcher::{self, Stamp, Tracker},
};
use std::{
    fs,
    time::{Duration, Instant, SystemTime},
};

fn file_card(s: &mut Scene, r: Rect, radius: f64, item: &Item, p: &Prefs, t: Theme) {
    let kind = item.source.as_ref().map_or(FileKind::File, |f| f.kind);
    let (symbol, accent) = match kind {
        FileKind::Folder => ("folder.fill", BLUE),
        FileKind::Video => ("film", draw::INDIGO),
        FileKind::Pdf => ("doc.richtext", RED),
        FileKind::Audio => ("waveform", draw::TEAL),
        FileKind::Image => ("photo", draw::TEAL),
        FileKind::Archive => ("archivebox.fill", duck::AMBER),
        FileKind::Symlink => ("link", draw::INDIGO),
        _ => ("doc.fill", BLUE),
    };
    let (top, bottom, ink, sub) = if t.dark {
        (
            Color(0x233755, 1.),
            Color(0x142644, 1.),
            WHITE,
            Color(0xc3d9ff, 1.),
        )
    } else {
        (WHITE, Color(0xe1efff, 1.), NAVY, Color(0x405e85, 1.))
    };
    s.gradient(r, radius, top, bottom, 60.);
    let cy = r.top() - 28.;
    s.oval(rect(0., 0., 36., 36.).at(pt(r.center().x, cy)), WHITE, 0.);
    s.icon(
        rect(0., 0., 22., 22.).at(pt(r.center().x, cy)),
        symbol,
        accent,
    );
    s.icon(rect(r.x + 9., r.top() - 23., 13., 13.), "link", sub);
    let title = item.title.replace(['\r', '\n', '\t'], " ");
    s.center(
        rect(r.x + 6., r.y + 23., r.w - 12., 20.),
        title,
        12.,
        0.35,
        ink,
    );
    let (zh, en) = panels::file_labels(kind);
    s.center(
        rect(r.x + 17., r.y + 5., r.w - 34., 17.),
        p.l(zh, en),
        10.5,
        0.22,
        sub,
    );
}

pub struct Shelf {
    pub win: Window,
    pub preview: Window,
    pub focus: Option<String>,
    pub dropping: bool,
    scroll: f64,
    hover: Option<(String, Instant)>,
    preview_key: Option<String>,
    pressed: Option<(Cmd, Point, Instant)>,
    click: Option<(String, Instant)>,
    reveal: Option<Instant>,
    arrived: Option<(String, Instant)>,
    copied: Option<(String, Instant)>,
    dragged: Option<ShelfDrag>,
    page_width: f64,
    region: ShelfRegion,
    top: f64,
    flights: Vec<Flight>,
    generation: u64,
}
// Only the managed variant owns a disposable staging directory. A drag of a
// reference cannot reach temporary-file cleanup or Finder's trash operation.
enum ShelfDrag {
    Reference,
    Managed { key: String, file: PathBuf },
}
struct Flight {
    win: Window,
    im: R<NSImage>,
    from: Rect,
    to: Rect,
    start: Instant,
    fade: bool,
    finish: Option<u64>,
}
impl Shelf {
    pub(super) fn pause_for_capture(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.click = None;
        self.pressed = None;
    }
    pub(super) fn defer_auto_hide(&mut self) {
        if self.win.visible() {
            self.reveal = Some(Instant::now() + Duration::from_millis(1600));
        }
    }
    pub fn new() -> Self {
        Self {
            win: Window::new(Id::Shelf, rect(0., 0., 720., 210.)),
            preview: Window::new(Id::Preview, rect(0., 0., 100., 100.)),
            focus: None,
            dropping: false,
            scroll: 0.,
            hover: None,
            preview_key: None,
            pressed: None,
            click: None,
            reveal: None,
            arrived: None,
            copied: None,
            dragged: None,
            page_width: 0.,
            region: Default::default(),
            top: 210.,
            flights: vec![],
            generation: 0,
        }
    }
    pub fn animating(&self) -> bool {
        !self.flights.is_empty() || self.arrived.is_some()
    }
    fn dismiss_preview(&mut self) {
        self.hover = None;
        self.preview_key = None;
        self.preview.hide()
    }
    fn layout(&self, n: usize, adaptive: bool) -> ShelfLayout {
        ShelfLayout {
            width: self.win.bounds().w,
            count: n,
            adaptive,
            scroll: self.scroll,
        }
    }
    pub fn card(&self, key: &str) -> Option<Rect> {
        self.win
            .view
            .rect(&Cmd::Media(key.to_string()))
            .map(|r| r.shift(self.win.frame().origin()))
    }
    pub fn position(&mut self, screen: Rect) {
        self.win
            .resize(rect(screen.x, screen.top() - 210., screen.w, 210.));
    }
}
impl App {
    pub fn item(&self, key: &str) -> Option<Item> {
        self.snap.shelf.iter().find(|i| i.id == key).cloned()
    }
    pub fn media_path(&self, item: &Item) -> Result<PathBuf> {
        item.path(&self.folder.join("CaptureLibrary")).map_err(|e| {
            if item.source.is_some() {
                self.file_unavailable().into()
            } else {
                e
            }
        })
    }
    pub fn show_shelf(&mut self, brief: bool) {
        if !self.prefs.enabled || self.capturing {
            return;
        }
        let monitor = ui::active_screen();
        let screen = rr(monitor.visibleFrame());
        self.shelf.position(screen);
        self.shelf.top = 210. + rr(monitor.frame()).top() - screen.top();
        self.shelf.win.panel.setIgnoresMouseEvents(false);
        if self.prefs.adaptive && self.shelf.page_width != screen.w {
            self.shelf.page_width = screen.w;
            self.resize_shelf_limit()
        }
        if !self.shelf.win.visible() {
            self.shelf.scroll = 0.;
        }
        self.shelf.reveal =
            Some(Instant::now() + Duration::from_millis(if brief { 1600 } else { 3200 }));
        self.render_shelf();
        if !self.prefs.isolated {
            self.shelf.win.show(false)
        }
    }
    pub fn hide_shelf(&mut self) {
        let s = &mut self.shelf;
        s.generation = s.generation.wrapping_add(1);
        s.dismiss_preview();
        s.win.hide();
        s.pressed = None;
        s.click = None;
        s.dropping = false;
        s.reveal = None;
        s.arrived = None;
        s.focus = None;
        for f in s.flights.drain(..) {
            if let Some(n) = f.finish
                && let Some(v) = self.floats.get(&n)
                && !self.prefs.isolated
            {
                v.win.show(false)
            }
        }
    }
    pub fn render_shelf(&mut self) {
        let p = self.prefs.clone();
        let mut s = Scene::default();
        let t = Theme::current();
        let r = self.shelf.win.bounds();
        let w = r.w;
        let h = r.h;
        let layout = self.shelf.layout(self.snap.shelf.len(), p.adaptive);
        self.shelf.scroll = self.shelf.scroll.clamp(0., layout.overflow());
        let mut load = vec![];
        let rope: Vec<_> = (0..=120)
            .map(|i| {
                let x = w * i as f64 / 120.;
                pt(x, h - layout.rope(x))
            })
            .collect();
        s.shadow(BLACK.a(0.27), 3., -1.);
        s.line(&rope, NAVY.a(0.76), 3.1);
        s.pop();
        s.line(&rope, SUN, 1.6);
        if self.snap.shelf.is_empty() {
            let b = rect(0., 0., 396_f64.min(w - 22.), 82.).at(pt(w / 2., h - 89.));
            let hot = self.shelf.win.visible() && b.contains(self.shelf.win.local());
            s.glass(b, 22., t.control(hot));
            s.duck(rect(b.x + 10., b.y + 7., 67., 68.), Duck::Wink);
            s.text(
                rect(b.x + 87., b.y + 40., b.w - 148., 26.),
                p.l("点此框选截图", "Click to take a screenshot"),
                15.,
                0.34,
                WHITE,
            );
            s.text(
                rect(b.x + 87., b.y + 16., b.w - 148., 22.),
                p.l(
                    "也可拖入图片、视频、文件或文件夹",
                    "Drop files, videos or folders here",
                ),
                13.,
                0.18,
                t.secondary,
            );
            s.medallion(rect(b.right() - 53., b.y + 22., 38., 38.), "camera.fill");
            s.hit(b, Cmd::Shot, p.l("框选截图", "Take a screenshot"));
        }
        for (i, item) in self.snap.shelf.iter().enumerate() {
            let x = layout.center_x(i);
            if x < -85. || x > w + 85. {
                continue;
            }
            let im = self.thumbs.get(&item.digest);
            let size = im
                .map(|i| {
                    let z = i.size();
                    pt(z.width, z.height)
                })
                .unwrap_or(pt(136., 90.));
            let mut card = layout.card(i, h, size);
            let focus = self.shelf.focus.as_deref() == Some(&item.id);
            let hover = self
                .shelf
                .hover
                .as_ref()
                .is_some_and(|(k, _)| k == &item.id);
            let copied = self
                .shelf
                .copied
                .as_ref()
                .is_some_and(|(k, _)| k == &item.id);
            let arrival = self
                .shelf
                .arrived
                .as_ref()
                .filter(|(k, _)| k == &item.id)
                .map(|(_, t)| t.elapsed().as_secs_f64());
            let swing = arrival.map_or(0., |t| (t * 18.).sin() * 8. * (-t * 5.).exp());
            if hover && !ui::reduce_motion() {
                card = card.inset(-3.)
            }
            let tilt = (item.id.as_bytes()[0] % 7) as f64 - 3.;
            let hinge = pt(x, card.top());
            s.ops.push(draw::Paint::Rotate(
                hinge,
                if hover { 0. } else { tilt + swing },
            ));
            // These cards swing on the line. Keep the frame in the same
            // transform as the image so no stationary glass shows through.
            let radius = 16_f64.min(card.h.min(card.w) * 0.25);
            s.shadow(NAVY.a(0.35), 9., -4.);
            s.fill(
                card.inset(-3.5),
                radius + 3.5,
                if item.pinned { SUN } else { WHITE },
            );
            s.pop();
            s.gradient(
                card.inset(-3.5),
                radius + 3.5,
                Color(0xa6d1ff, 0.30),
                WHITE.a(0.18),
                63.,
            );
            s.fill(card, radius, Color(0x203866, 1.));
            let file_placeholder = item.kind == Kind::File
                || (item.kind == Kind::Movie && item.source.is_some() && im.is_none());
            if file_placeholder {
                file_card(&mut s, card, radius, item, &p, t);
                if item.kind == Kind::Movie {
                    load.push(item.clone());
                }
            } else if let Some(im) = im {
                s.image(card, im, radius)
            } else {
                load.push(item.clone());
                s.icon(
                    rect(0., 0., 29., 29.).at(card.center()),
                    if item.kind == Kind::Movie {
                        "film"
                    } else {
                        "photo"
                    },
                    WHITE.a(0.7),
                )
            }
            s.border(
                card.inset(-3.),
                radius + 3.,
                if focus || hover {
                    BLUE
                } else if item.pinned {
                    duck::AMBER
                } else {
                    WHITE.a(0.96)
                },
                if focus || hover { 2.3 } else { 1. },
            );
            s.border(card.inset(-0.4), radius + 0.4, WHITE.a(0.72), 0.8);
            if item.kind == Kind::Movie && !file_placeholder && !copied {
                let d = card.w.min(card.h).clamp(18., 36.);
                s.disc(rect(0., 0., d, d).at(card.center()), "play.fill", BLUE);
            }
            if item.source.is_some()
                && item.kind == Kind::Movie
                && im.is_some()
                && card.w >= 50.
                && card.h >= 42.
            {
                let link = rect(card.x + 5., card.top() - 24., 19., 19.);
                s.oval(link, NAVY.a(0.82), 0.);
                s.icon(link.inset(4.), "link", WHITE);
                if card.h >= 84. && card.w >= 86. && !copied {
                    let name = rect(
                        card.x + 4.,
                        card.y + 4.,
                        card.w - if item.pinned { 35. } else { 8. },
                        20.,
                    );
                    s.fill(name, 9., NAVY.a(0.82));
                    s.center(
                        rect(name.x + 4., name.y, name.w - 8., name.h),
                        item.title.replace(['\n', '\t', '\r'], " "),
                        10.5,
                        0.24,
                        WHITE,
                    );
                }
            }
            if item.pinned && card.w >= 35. && card.h >= 28. {
                let pin = rect(card.right() - 28., card.y + 5., 23., 23.);
                s.medallion(pin, "pin.fill");
            }
            if copied {
                if card.w >= 94. && card.h >= 37. {
                    let b = rect(0., 0., 82., 30.).at(card.center());
                    s.tile(b, 12., t.hud, SUN.a(0.82), 0.85);
                    s.icon(rect(b.x + 10., b.y + 8., 14., 14.), "checkmark", SUN);
                    s.center(
                        rect(b.x + 25., b.y, b.w - 30., b.h),
                        p.l("已复制", "Copied"),
                        11.5,
                        0.33,
                        WHITE,
                    );
                } else {
                    let d = card.w.min(card.h).clamp(18., 30.);
                    s.medallion(rect(0., 0., d, d).at(card.center()), "checkmark");
                }
            }
            let clip = rect(x - 5., hinge.y - 10., 10., 23.);
            s.shadow(BLACK.a(0.36), 3., -1.);
            s.tile(
                clip,
                5.,
                if item.pinned { duck::AMBER } else { BLUE },
                WHITE.a(0.95),
                1.,
            );
            s.pop();
            s.gradient(clip.inset(1.), 4., WHITE.a(0.03), WHITE.a(0.32), 70.);
            s.oval(rect(clip.x + 3., clip.top() - 7., 4., 4.), WHITE, 0.);
            s.pop();
            s.hit(card.inset(-7.), Cmd::Media(item.id.clone()), &item.title);
        }
        let import_x = if self.snap.shelf.is_empty() {
            w - 52.
        } else {
            w - 99.
        };
        let buttons = [
            (
                w - 52.,
                "camera.fill",
                Cmd::Shot,
                p.l("框选截图", "Screenshot"),
                !self.snap.shelf.is_empty(),
            ),
            (
                import_x,
                "plus",
                Cmd::Import,
                p.l("导入文件", "Import"),
                true,
            ),
            (
                import_x - 47.,
                "arrow.uturn.backward",
                Cmd::Undo,
                p.l("撤销移除", "Undo removal"),
                self.snap.can_undo,
            ),
            (
                14.,
                "chevron.left",
                Cmd::Page(1),
                p.l("向左", "Left"),
                layout.overflow() - self.shelf.scroll > 0.5,
            ),
            (
                61.,
                "chevron.right",
                Cmd::Page(-1),
                p.l("向右", "Right"),
                self.shelf.scroll > 0.5,
            ),
        ];
        for (x, icon, cmd, tip, show) in buttons {
            if !show {
                continue;
            }
            let b = rect(x, 12., 38., 38.);
            if cmd == Cmd::Shot {
                s.medallion(b, icon);
            } else {
                s.capsule(
                    b,
                    if cmd == Cmd::Import {
                        t.primary()
                    } else {
                        t.badge()
                    },
                );
                s.icon(b.inset(10.), icon, WHITE);
            }
            s.hit(b, cmd, tip)
        }
        if self.shelf.dropping {
            s.tile(r.inset(5.), 26., BLUE.a(0.17), SUN, 2.0);
            let target = rect(0., 0., 235., 48.).at(pt(w / 2., 34.));
            s.glass(target, 16., t.hud);
            s.medallion(
                rect(target.x + 7., target.y + 7., 34., 34.),
                "arrow.down.to.line",
            );
            s.center(
                rect(target.x + 46., target.y, target.w - 57., target.h),
                p.l("松开以添加到图片架", "Drop to add to shelf"),
                14.,
                0.3,
                WHITE,
            );
        }
        let targets = s.hits.iter().map(|(bounds, cmd, _)| match cmd {
            Cmd::Media(_) => (bounds.inset(7.), true),
            _ => (*bounds, false),
        });
        self.shelf.region = ShelfRegion::new(r, targets, self.shelf.top, layout.overflow() > 0.);
        self.shelf.win.view.set(s);
        for item in load {
            self.load_thumbnail(item)
        }
    }
    fn load_thumbnail(&mut self, item: Item) {
        let digest = item.digest.clone();
        if !self.thumbs.request(&digest) {
            return;
        }
        self.queue(
            false,
            move |s| {
                let file = s.library.path(&item.id)?;
                match item.kind {
                    Kind::Image => board::thumbnail(&fs::read(file)?, 360),
                    Kind::Movie => movie::thumbnail(&file),
                    Kind::File => Err("File cards do not use thumbnails".into()),
                }
            },
            move |a, r| a.thumbnail_done(digest, r),
        );
    }
    pub fn arrive(&mut self, key: &str, from: Option<Rect>) {
        if !self.prefs.enabled || self.capturing {
            return;
        }
        let Some(i) = self.snap.shelf.iter().position(|x| x.id == key) else {
            return;
        };
        self.show_shelf(true);
        let l = self
            .shelf
            .layout(self.snap.shelf.len(), self.prefs.adaptive);
        let x = l.center_x(i);
        if x < 80. || x > l.width - 80. {
            self.shelf.scroll = (l.scroll + l.width / 2. - x).clamp(0., l.overflow())
        }
        if !ui::reduce_motion() {
            self.shelf.arrived = Some((key.into(), Instant::now()))
        }
        self.render_shelf();
        let key = key.to_owned();
        let generation = self.shelf.generation;
        if self.prefs.isolated || ui::reduce_motion() {
            return;
        }
        self.after(70, move |a| a.arrival_flight(key, from, generation, 10));
    }
    fn arrival_flight(&mut self, key: String, source: Option<Rect>, generation: u64, retries: u8) {
        if generation != self.shelf.generation || !self.shelf.win.visible() {
            return;
        }
        let Some(i) = self.item(&key) else { return };
        if i.kind == Kind::File {
            return;
        }
        let Some(to) = self.shelf.card(&key) else {
            return;
        };
        if let Some(im) = self.thumbs.get(&i.digest).cloned() {
            self.fly(im, source.unwrap_or(to), to, source.is_none(), None)
        } else if retries > 0 {
            self.after(60, move |a| {
                a.arrival_flight(key, source, generation, retries - 1)
            })
        }
    }
    pub fn fly(&mut self, im: R<NSImage>, from: Rect, to: Rect, fade: bool, finish: Option<u64>) {
        let n = self.next();
        let win = Window::new(Id::Flight(n), from);
        win.panel.setAlphaValue(0.);
        win.show(false);
        self.shelf.flights.push(Flight {
            win,
            im,
            from,
            to,
            fade,
            start: Instant::now(),
            finish,
        })
    }
    pub fn tick_shelf(&mut self) {
        self.shelf.flights.retain(|f| {
            let t = (f.start.elapsed().as_secs_f64() / 0.36).min(1.);
            let u = 1. - (1. - t).powi(3);
            let mix = |a: f64, b: f64| a + u * (b - a);
            let a = f.from;
            let b = f.to;
            let r = rect(mix(a.x, b.x), mix(a.y, b.y), mix(a.w, b.w), mix(a.h, b.h));
            f.win.resize(r);
            let mut s = Scene::default();
            let size = f.im.size();
            let image = rect(0., 0., r.w, r.h).fit(pt(size.width, size.height), true);
            s.image(image, &f.im, 16.);
            s.border(image.inset(0.8), 16., SUN, 1.6);
            f.win.view.set(s);
            f.win.panel.setAlphaValue(if f.fade {
                (std::f64::consts::PI * t).sin() * 0.86
            } else {
                1.
            });
            if t >= 1.
                && let Some(key) = f.finish
                && let Some(floater) = self.floats.get(&key)
            {
                floater.win.show(false)
            }
            t < 1.
        });
        // Moving across the selection overlay must not trigger shelf hover,
        // long-press or expiry while ScreenCaptureKit is still taking a frame.
        if self.capturing {
            return;
        }
        if self
            .shelf
            .click
            .as_ref()
            .is_some_and(|(_, t)| Instant::now() >= *t)
            && let Some((key, _)) = self.shelf.click.take()
            && let Err(e) = self.shelf_command(Cmd::MediaCopy(key))
        {
            self.error(e)
        }
        if !self.shelf.win.visible() {
            return;
        }
        if self.shelf.arrived.is_some() {
            if self
                .shelf
                .arrived
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed().as_secs_f64() > 0.9)
            {
                self.shelf.arrived = None
            }
            self.render_shelf()
        }
        if self
            .shelf
            .copied
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f64() > 1.3)
        {
            self.shelf.copied = None;
            self.render_shelf()
        }
        if let Some((Cmd::Media(k), _, time)) = &self.shelf.pressed
            && time.elapsed() > Duration::from_millis(560)
        {
            let key = k.clone();
            self.shelf.pressed = None;
            self.shelf.click = None;
            self.hide_shelf();
            let action = if self.item(&key).is_some_and(|i| i.kind == Kind::File) {
                Cmd::RevealMedia(key)
            } else {
                Cmd::Edit(key)
            };
            if let Err(e) = self.shelf_command(action) {
                self.error(e)
            }
            return;
        }
        if self.shelf.dragged.is_some() || self.shelf.dropping {
            return;
        }
        let local = self.shelf.win.local();
        let pointer = rp(NSEvent::mouseLocation());
        let hit = self.shelf.win.view.hit(local);
        let over = self.shelf.region.keeps_open(local);
        let receives = self.shelf.pressed.is_some()
            || self.shelf.region.receives(local)
            || (over && NSEvent::pressedMouseButtons() != 0);
        if self.shelf.win.panel.ignoresMouseEvents() == receives {
            self.shelf.win.panel.setIgnoresMouseEvents(!receives)
        }
        if over {
            self.shelf.reveal = Some(Instant::now() + Duration::from_millis(350))
        }
        if !over
            && self.shelf.click.is_none()
            && self.shelf.reveal.is_none_or(|t| Instant::now() > t)
            && self.shelf.pressed.is_none()
        {
            self.hide_shelf();
            return;
        }
        let candidate = if let Some(Cmd::Media(k)) = hit
            && over
            && self.shelf.pressed.is_none()
            && NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(np(pointer), 0, mt())
                == self.shelf.win.panel.windowNumber()
        {
            Some(k)
        } else {
            None
        };
        if candidate.as_deref() != self.shelf.hover.as_ref().map(|(k, _)| k.as_str()) {
            self.shelf.dismiss_preview();
            self.shelf.hover = candidate.map(|k| (k, Instant::now()));
            self.render_shelf();
        }
        if let Some((k, t)) = &self.shelf.hover
            && self.shelf.preview_key.is_none()
            && t.elapsed() >= Duration::from_millis(455)
        {
            let key = k.clone();
            self.shelf.preview_key = Some(key.clone());
            let Some(item) = self.item(&key) else { return };
            if item.kind != Kind::Image {
                return;
            }
            let digest = item.digest;
            let k = key.clone();
            self.queue(
                false,
                move |s| board::thumbnail(&fs::read(s.library.path(&k)?)?, 1600),
                move |a, r| {
                    if a.capturing
                        || a.shelf.preview_key.as_ref() != Some(&key)
                        || a.item(&key).is_none_or(|i| i.digest != digest)
                        || !a.shelf.win.visible()
                        || NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(
                            NSEvent::mouseLocation(),
                            0,
                            mt(),
                        ) != a.shelf.win.panel.windowNumber()
                    {
                        return;
                    }
                    if let Ok(data) = r
                        && let Some(im) = board::image(&data)
                        && let Some(anchor) = a.shelf.card(&key)
                    {
                        let size = im.size();
                        let screen = rr(ui::active_screen().visibleFrame());
                        if !anchor.contains(rp(NSEvent::mouseLocation())) {
                            return;
                        }
                        if let Some(frame) =
                            preview_rect(pt(size.width, size.height), anchor, screen)
                        {
                            let mut scene = Scene::default();
                            let image = rect(0., 0., frame.w, frame.h);
                            scene.image(image, &im, 19.);
                            scene.border(image.inset(1.), 19., SUN, 2.);
                            a.shelf.preview.resize(frame);
                            a.shelf.preview.view.set(scene);
                            a.shelf.preview.show(false)
                        }
                    }
                },
            );
        }
    }
}

impl App {
    pub(super) fn shelf_menu(&self, item: &Item) -> Vec<(&'static str, Cmd)> {
        let l = |zh: &'static str, en: &'static str| self.prefs.l(zh, en);
        let key = &item.id;
        let copy = if item.kind == Kind::Image {
            l("复制", "Copy")
        } else {
            l("拷贝到剪贴板", "Copy to Clipboard")
        };
        let mut entries = vec![(copy, Cmd::MediaCopy(key.clone()))];
        if item.kind == Kind::Image {
            entries.push((
                l("提取图片文字…", "Extract text…"),
                Cmd::ReadShelf(key.clone()),
            ));
        }
        if item.source.is_some() {
            entries.push((
                l("在访达中显示", "Show in Finder"),
                Cmd::RevealMedia(key.clone()),
            ));
        }
        if item.kind != Kind::File {
            entries.push((
                l("悬浮参考", "Float above windows"),
                Cmd::Float(key.clone()),
            ));
            entries.push((
                if item.kind == Kind::Image {
                    l("编辑…", "Edit…")
                } else {
                    l("播放与裁剪…", "Play and trim…")
                },
                Cmd::Edit(key.clone()),
            ));
        }
        entries.push((l("打开", "Open"), Cmd::Open(key.clone())));
        if item.source.is_none() {
            entries.push((l("另存为…", "Save as…"), Cmd::Export(key.clone())));
        }
        entries.extend([
            (
                if item.pinned {
                    l("取消固定", "Unpin")
                } else {
                    l("固定", "Pin")
                },
                Cmd::MediaPin(key.clone()),
            ),
            ("", Cmd::Noop),
            (
                l("移除此项", "Remove this item"),
                Cmd::Remove(key.clone(), Remove::One),
            ),
        ]);
        if let Some(index) = self.snap.shelf.iter().position(|v| &v.id == key) {
            if index > 0 {
                entries.push((
                    l("移除左侧所有项目", "Remove all to the left"),
                    Cmd::Remove(key.clone(), Remove::Left),
                ));
            }
            if index + 1 < self.snap.shelf.len() {
                entries.push((
                    l("移除右侧所有项目", "Remove all to the right"),
                    Cmd::Remove(key.clone(), Remove::Right),
                ));
            }
        }
        if self.snap.can_undo {
            entries.push((l("撤销移除", "Undo removal"), Cmd::Undo));
        }
        entries
    }
    pub fn shelf_input(&mut self, k: Mouse, p: Point, e: &NSEvent) -> Result<()> {
        let hit = self.shelf.win.view.hit(p);
        match k {
            Mouse::Down => {
                self.shelf.dismiss_preview();
                self.shelf.win.panel.makeKeyWindow();
                self.shelf
                    .win
                    .panel
                    .makeFirstResponder(Some(&self.shelf.win.view));
                if let Some(Cmd::Media(ref key)) = hit {
                    self.shelf.focus = Some(key.clone());
                    if e.clickCount() >= 2 {
                        self.shelf.click = None
                    }
                }
                self.shelf.pressed = hit.map(|cmd| (cmd, p, Instant::now()));
                self.render_shelf();
            }
            Mouse::Up => {
                if let Some((cmd, _, _)) = self.shelf.pressed.take()
                    && hit.as_ref() == Some(&cmd)
                {
                    match cmd {
                        Cmd::Media(key) => {
                            if e.clickCount() > 1 {
                                self.shelf.click = None;
                                self.shelf_command(Cmd::Open(key))?
                            } else {
                                self.shelf.click = Some((
                                    key,
                                    Instant::now()
                                        + Duration::from_secs_f64(
                                            NSEvent::doubleClickInterval().min(0.44),
                                        ),
                                ))
                            }
                        }
                        _ => self.command(Id::Shelf, cmd)?,
                    }
                }
            }
            Mouse::Right => {
                if let Some(Cmd::Media(key)) = hit
                    && let Some(item) = self.item(&key)
                {
                    self.shelf.dismiss_preview();
                    self.shelf.pressed = None;
                    self.shelf.click = None;
                    self.shelf.focus = Some(key.clone());
                    self.render_shelf();
                    let entries = self.shelf_menu(&item);
                    self.menu(Id::Shelf, entries, Some(rp(NSEvent::mouseLocation())));
                }
            }
            Mouse::Scroll => {
                let x = e.scrollingDeltaX();
                let y = e.scrollingDeltaY();
                let d = if x.abs() > y.abs() { x } else { y };
                self.shelf.dismiss_preview();
                self.shelf.scroll += d * if e.hasPreciseScrollingDeltas() {
                    1.0
                } else {
                    34.
                };
                self.render_shelf()
            }
            Mouse::Drag => {
                if let Some((Cmd::Media(key), start, _)) = &self.shelf.pressed
                    && start.distance(p) > 4.
                {
                    let key = key.clone();
                    self.shelf.pressed = None;
                    self.shelf.click = None;
                    let item = self.item(&key).ok_or("Unknown item")?;
                    let source = self.media_path(&item)?;
                    let managed = item.source.is_none();
                    let (copy, drag) = if managed {
                        let dir =
                            std::env::temp_dir().join(format!("Pastes-Drag-{}", pastes::id()));
                        pastes::ensure_private_folder(&dir)?;
                        let copy = dir.join(item.export_name());
                        fs::copy(&source, &copy)?;
                        (
                            copy.clone(),
                            ShelfDrag::Managed {
                                key: key.clone(),
                                file: copy,
                            },
                        )
                    } else {
                        (source, ShelfDrag::Reference)
                    };
                    let image = self.thumbs.get(&item.digest).cloned().unwrap_or_else(|| {
                        NSWorkspace::sharedWorkspace().iconForFile(&ns(&copy.to_string_lossy()))
                    });
                    let frame = self
                        .shelf
                        .win
                        .view
                        .rect(&Cmd::Media(key.clone()))
                        .unwrap_or(rect(p.x - 40., p.y - 40., 80., 80.));
                    self.shelf.dragged = Some(drag);
                    self.shelf
                        .win
                        .view
                        .drag_copy(&copy, frame, &image, e, managed);
                }
            }
            Mouse::Move => {}
        }
        Ok(())
    }
    pub fn dragged(&mut self, op: NSDragOperation) {
        let Some(ShelfDrag::Managed { key, file }) = self.shelf.dragged.take() else {
            return;
        };
        if let Some(temp) = file.parent().map(Path::to_owned) {
            self.after(600000, move |_| {
                let _ = fs::remove_dir_all(temp);
            })
        }
        if op.contains(NSDragOperation::Delete) {
            match NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url(&file), None)
            {
                Ok(()) => self.edit_data(move |s| s.library.remove(&key, Remove::One)),
                Err(e) => self.note(e.localizedDescription().to_string()),
            }
        } else if op.contains(NSDragOperation::Move) {
            self.confirm_move(file, key, 10)
        }
    }
    fn confirm_move(&mut self, file: PathBuf, key: String, n: u8) {
        if matches!(file.try_exists(), Ok(false)) {
            self.edit_data(move |s| s.library.remove(&key, Remove::One))
        } else if n > 0 {
            self.after(300, move |a| a.confirm_move(file, key, n - 1))
        }
    }
    pub fn shelf_command(&mut self, cmd: Cmd) -> Result<()> {
        self.shelf.dismiss_preview();
        match cmd {
            Cmd::MediaCopy(key) => {
                self.shelf.click = None;
                self.focus.cancel();
                let request = self.board.request();
                let id = key.clone();
                let missing = self.file_unavailable();
                self.queue(
                    false,
                    move |s| {
                        let path = s.library.path(&id).map_err(|_| missing)?;
                        match s.library.get(&id)?.kind {
                            Kind::Image => board::Prepared::new(Payload::Image(fs::read(path)?)),
                            Kind::Movie | Kind::File => {
                                Ok(board::Prepared::Files(FileSelection::capture(vec![path])?))
                            }
                        }
                    },
                    move |a, r| {
                        // A shelf copy is already represented by its card.
                        // Board::commit marks it as ours, avoiding a new row.
                        match a.board.commit(request, r) {
                            Ok(Some(_)) => {
                                a.shelf.copied = Some((key, Instant::now()));
                                a.render_shelf()
                            }
                            Ok(None) => (),
                            Err(e) => a.error(e),
                        }
                    },
                );
            }
            Cmd::Page(direction) => {
                self.shelf.scroll += direction as f64 * (self.shelf.win.frame().w - 200.).max(174.);
                self.render_shelf()
            }
            Cmd::MediaPin(key) => self.edit_data(move |s| s.library.pin(&key)),
            Cmd::Remove(key, side) => {
                self.shelf.focus = None;
                self.edit_data(move |s| s.library.remove(&key, side))
            }
            Cmd::Undo => self.edit_data(|s| s.library.undo()),
            Cmd::RevealMedia(key) => {
                let item = self.item(&key).ok_or("Unknown item")?;
                let file = self.media_path(&item)?;
                self.hide_shelf();
                if !self.prefs.isolated {
                    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(
                        &NSArray::from_retained_slice(&[url(&file)]),
                    );
                }
            }
            Cmd::Open(key) => {
                let item = self.item(&key).ok_or("Unknown item")?;
                let file = self.media_path(&item)?;
                if !self.prefs.isolated && !NSWorkspace::sharedWorkspace().openURL(&url(&file)) {
                    return Err("Unable to open item".into());
                }
                self.hide_shelf()
            }
            Cmd::Export(key) => {
                let item = self.item(&key).ok_or("Unknown item")?;
                if item.source.is_some() {
                    return Ok(());
                }
                self.hide_shelf();
                if let Some(dest) = system::destination(&item.export_name()) {
                    if !self.external_destination(&dest) {
                        return Err("Choose a folder outside the managed library".into());
                    }
                    self.queue(
                        false,
                        move |s| {
                            let source = s.library.path(&key)?;
                            pastes::atomic_replace(&dest, |f| {
                                std::io::copy(&mut fs::File::open(source)?, f)?;
                                Ok(())
                            })
                        },
                        |a, r| {
                            if let Err(e) = r {
                                a.error(e)
                            }
                        },
                    )
                }
            }
            Cmd::Float(key) => self.float_shelf(&key)?,
            Cmd::Edit(key) => {
                let item = self.item(&key).ok_or("Unknown item")?;
                if item.kind == Kind::File {
                    return Ok(());
                }
                let file = self.media_path(&item)?;
                self.hide_shelf();
                if !file.symlink_metadata()?.is_file() {
                    return Err("Invalid file".into());
                }
                if item.kind == Kind::Movie {
                    self.open_movie(&file, false)?
                } else {
                    self.edit_image(fs::read(&file)?, editor::Source::Shelf(item))?
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn add_shelf_files(&mut self, files: FileSelection) {
        self.link_selection(move || Ok(files), false);
    }
    fn link_selection(
        &mut self,
        selection: impl FnOnce() -> Result<FileSelection> + Send + 'static,
        pin: bool,
    ) {
        let epoch = self.presentation_epoch;
        self.queue(
            true,
            move |s| {
                let files = selection()?;
                s.library
                    .link_files(files.items(), pin)?
                    .ok_or_else(|| "Empty selection".into())
            },
            move |a, r| match r {
                Ok(key) => {
                    a.enable_shelf();
                    a.note(a.prefs.l("已加入图片架 · 引用原件", "Linked to shelf"));
                    if epoch == a.presentation_epoch {
                        a.arrive(&key, None)
                    }
                }
                Err(e) => a.error(e),
            },
        );
    }
    pub fn import_files(&mut self, paths: Vec<PathBuf>, pin: bool) {
        if paths.is_empty() {
            return;
        }
        // Keep the image editor path for imported pictures. Link the rest in
        // one transaction even when a large selection arrives via Finder.
        let (images, files): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|path| image_path(path));
        if !images.is_empty() {
            self.enable_shelf();
            for image in images {
                self.import_file(image, pin, None, false);
            }
        }
        if !files.is_empty() {
            self.link_selection(move || FileSelection::capture(files), pin);
        }
    }
    pub fn import_file(
        &mut self,
        file: PathBuf,
        pin: bool,
        watched: Option<(SystemTime, Stamp)>,
        temporary: bool,
    ) {
        let limit = self.prefs.history;
        let src = file.clone();
        let presentation_epoch = self.presentation_epoch;
        self.queue(
            true,
            move |s| {
                let files = FileSelection::capture(vec![file.clone()])?;
                let source = &files.items()[0];
                if temporary {
                    if source.kind != FileKind::Video || !movie::playable(&file) {
                        return Err("Invalid video export".into());
                    }
                    s.library.store_rendered_movie(&file, pin)
                } else if source.kind == FileKind::Image {
                    let bytes = board::png(&fs::read(&file)?)?;
                    s.save_image(&bytes, source.name(), Target::Copy, pin, limit)
                } else {
                    s.library
                        .link_files(files.items(), pin)?
                        .ok_or_else(|| "Empty selection".into())
                }
            },
            move |a, r| {
                if temporary {
                    let _ = fs::remove_file(&src);
                }
                match r {
                    Ok(k) => {
                        if let Some((start, stamp)) = watched
                            && let Some((_, t, tracker)) = &mut a.watch
                            && *t == start
                        {
                            tracker.ack(src, stamp)
                        }
                        if presentation_epoch == a.presentation_epoch {
                            a.arrive(&k, None)
                        }
                    }
                    Err(e) => {
                        if watched.is_some() {
                            a.note(e.to_string())
                        } else {
                            a.error(e)
                        }
                    }
                }
            },
        );
    }
    pub fn scan(&mut self) {
        if !self.prefs.enabled
            || !self.prefs.watch
            || self.prefs.isolated
            || self.snap.library_error.is_some()
        {
            self.watch = None;
            return;
        }
        if self.watching {
            return;
        }
        let Some(dir) = system::screenshot_folder() else {
            return;
        };
        if self
            .watch
            .as_ref()
            .is_none_or(|(folder, _, _)| folder != &dir)
        {
            self.watch = Some((dir.clone(), SystemTime::now(), Tracker::default()))
        }
        let since = self.watch.as_ref().unwrap().1;
        self.watching = true;
        let legacy = self.folder.join("CaptureInbox");
        self.queue(
            false,
            move |_| watcher::scan(&dir, since, &legacy),
            move |a, r| {
                a.watching = false;
                if !a.prefs.enabled || !a.prefs.watch {
                    return;
                }
                let Some((_, start, tracker)) = &mut a.watch else {
                    return;
                };
                if *start != since {
                    return;
                }
                match r {
                    Ok(files) => {
                        for (file, stamp) in tracker.scan(files) {
                            a.import_file(file, false, Some((since, stamp)), false)
                        }
                    }
                    Err(e) => a.note(e.to_string()),
                }
            },
        );
    }
}
