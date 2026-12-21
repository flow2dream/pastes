//! Text lives on the frozen image. Only an explicit Review action creates a
//! field editor. Pointer coordinates are local to this display, in points.
use super::*;
use pastes::{
    recognition::Page,
    text_selection::{Selection, TextMap},
};

#[derive(Clone, Copy)]
struct Stroke {
    start: Point,
    end: Point,
    box_mode: bool,
}
pub(super) struct Scan {
    pub token: u64,
    area: Rect,
    // Only stitched images need a new composite. Normal captures use the
    // existing editor's background with the committed annotations in place.
    composite: Option<R<NSImage>>,
    page: Option<Page>,
    map: TextMap,
    error: bool,
    direct: bool,
    selected: Selection,
    stroke: Option<Stroke>,
    down: bool,
    pressed: Option<Cmd>,
    hover: Option<Rect>,
    control: Option<Cmd>,
    bar: Rect,
    moving_bar: Option<(Point, Rect)>,
    placed: bool,
    all_when_ready: bool,
}
impl Scan {
    fn new(
        token: u64,
        area: Rect,
        composite: Option<R<NSImage>>,
        direct: bool,
        screen: Rect,
    ) -> Self {
        let mut s = Self {
            token,
            area,
            composite,
            direct,
            page: None,
            map: TextMap::default(),
            error: false,
            selected: Selection::default(),
            stroke: None,
            down: false,
            pressed: None,
            hover: None,
            control: None,
            bar: Rect::default(),
            moving_bar: None,
            placed: false,
            all_when_ready: false,
        };
        s.bar = s.place_bar(screen, None);
        s
    }
    fn ready(&self) -> bool {
        self.page.as_ref().is_some_and(|p| !p.lines.is_empty())
    }
    fn place_bar(&self, b: Rect, avoid: Option<Point>) -> Rect {
        if self.placed {
            return self.bar;
        }
        let safe = b.inset(14.);
        let w = safe.w.min(440.);
        let h = 46.;
        let x = self.area.center().x - w / 2.;
        let gap = 12.;
        let candidates = [
            rect(x, self.area.y - h - gap, w, h),
            rect(x, self.area.top() + gap, w, h),
            rect(x, safe.y + 2., w, h),
            rect(x, safe.top() - h - 14., w, h),
            rect(safe.x, safe.y + 2., w, h),
            rect(safe.right() - w, safe.y + 2., w, h),
        ];
        let score = |bar: Rect| {
            let mut cost = if bar.y < safe.y || bar.top() > safe.top() {
                2000.
            } else {
                0.
            };
            let r = bar.inside(safe).inset(-5.);
            if avoid.is_some_and(|p| r.contains(p)) {
                cost += 100_000.
            }
            for bounds in self.map.bounds() {
                let c = r.clip(bounds);
                if c.w > 0. && c.h > 0. {
                    cost += 1. + c.w * c.h / 100.
                }
            }
            for bounds in &self.selected.boxes {
                let c = r.clip(*bounds);
                if c.w > 0. && c.h > 0. {
                    cost += 1000.
                }
            }
            cost
        };
        candidates
            .into_iter()
            .min_by(|a, b| score(*a).total_cmp(&score(*b)))
            .unwrap()
            .inside(safe)
    }
    fn update_cursors(&self, win: &Window) {
        let cursors = self
            .map
            .bounds()
            .filter(|r| {
                let c = self.bar.clip(*r);
                c.h <= 0. || c.w <= 0.
            })
            .map(|r| r.inset(-2.))
            .collect();
        win.view.text_regions(cursors);
    }
    fn finish(&mut self, result: Result<Page>, win: &Window) {
        match result {
            Ok(page) => {
                self.map = TextMap::from_page(&page, self.area);
                self.page = Some(page);
            }
            Err(_) => {
                self.error = true;
                self.page = Some(Page::default());
            }
        }
        if self.all_when_ready {
            self.selected = self.map.all()
        } else if let Some(stroke) = self.stroke {
            self.selected = self.map.select(stroke.start, stroke.end, stroke.box_mode)
        }
        self.bar = self.place_bar(win.bounds(), self.stroke.map(|s| s.end));
        self.update_cursors(win);
    }
    fn all(&mut self, win: &Window) {
        self.all_when_ready = true;
        self.down = false;
        self.stroke = None;
        self.hover = None;
        self.selected = self.map.all();
        self.bar = self.place_bar(win.bounds(), None);
        self.update_cursors(win)
    }
    fn input(&mut self, win: &Window, k: Mouse, pos: Point, alt: bool) -> (bool, Option<Cmd>) {
        if k == Mouse::Right {
            return (false, Some(Cmd::EndText));
        }
        if let Some((anchor, original)) = self.moving_bar
            && matches!(k, Mouse::Drag | Mouse::Up)
        {
            if anchor.distance(pos) > 2. || self.placed {
                self.placed = true;
                self.bar = original.shift(pos - anchor).inside(win.bounds().inset(6.));
            }
            if k == Mouse::Up {
                self.moving_bar = None;
                self.update_cursors(win)
            }
            return (true, None);
        }
        let target = win.view.hit(pos);
        match k {
            Mouse::Move if !self.down => {
                let hover = if self.bar.contains(pos) {
                    None
                } else {
                    self.map.hover(pos)
                };
                if hover == self.hover && target == self.control {
                    return (false, None);
                }
                self.hover = hover;
                self.control = target;
            }
            Mouse::Down => {
                self.moving_bar = None;
                if target == Some(Cmd::Noop) && self.bar.contains(pos) {
                    self.moving_bar = Some((pos, self.bar));
                    self.pressed = None;
                    return (false, None);
                }
                self.pressed = target;
                self.hover = None;
                self.control = None;
                if self.bar.contains(pos) {
                    return (true, None);
                }
                self.selected = Selection::default();
                self.stroke = None;
                self.all_when_ready = false;
                if !self.area.inset(-2.).contains(pos) {
                    return (true, None);
                }
                self.down = true;
                self.stroke = Some(Stroke {
                    start: pos,
                    end: pos,
                    box_mode: alt,
                });
            }
            Mouse::Drag | Mouse::Up if self.down => {
                let Some(stroke) = self.stroke.as_mut() else {
                    return (false, None);
                };
                stroke.end = pt(
                    pos.x.clamp(self.area.x, self.area.right()),
                    pos.y.clamp(self.area.y, self.area.top()),
                );
                self.selected = self.map.select(stroke.start, stroke.end, stroke.box_mode);
                if k == Mouse::Up {
                    self.down = false;
                    self.bar = self.place_bar(win.bounds(), Some(pos));
                    self.update_cursors(win);
                }
            }
            Mouse::Up => {
                let clicked = self.pressed.take();
                return (false, if clicked == target { clicked } else { None });
            }
            _ => return (false, None),
        }
        (true, None)
    }
    fn draw(&self, s: &mut Scene, p: &Prefs, t: Theme) {
        let area = self.area;
        s.clip(area, 0.);
        if let Some(r) = self.hover {
            s.fill(r.inset(-1.5), 3., Color(0x458df5, 0.15));
            s.fill(rect(r.x, r.y - 1., r.w, 1.5), 0.7, Color(0x2380fa, 0.9))
        }
        for &r in &self.selected.boxes {
            let r = r.inset(-1.);
            s.fill(r, 2.5, Color(0x4a99ff, 0.38));
        }
        if let Some(first) = self.selected.boxes.first()
            && let Some(last) = self.selected.boxes.last()
        {
            for (x, y, h) in [
                (first.x - 1., first.y, first.h),
                (last.right(), last.y, last.h),
            ] {
                s.fill(rect(x, y - 1., 1.6, h + 2.), 0.8, Color(0x0877fc, 0.94));
            }
        }
        if self.down
            && let Some(stroke) = self.stroke
            && stroke.start.distance(stroke.end) > 3.
            && (stroke.box_mode || self.map.hover(stroke.start).is_none())
        {
            let r = Rect::between(stroke.start, stroke.end);
            s.fill(r, 3., Color(0x3377ed, 0.075));
            s.border(r, 3., Color(0x3889fe, 1.), 1.2);
        }
        s.pop();
        if self.down {
            return;
        }
        let bar = self.bar;
        s.glass(bar, 16., t.badge());
        s.hit(
            bar,
            Cmd::Noop,
            p.l("拖动可移动工具栏", "Drag to move toolbar"),
        );
        let close = rect(bar.right() - 40., bar.y + 6., 34., 34.);
        let label = p.l("退出取字 · Esc", "Exit text selection · Esc");
        if self.control == Some(Cmd::EndText) {
            s.fill(close, 10., WHITE.a(0.15))
        }
        s.icon(close.inset(10.), "xmark", WHITE);
        s.hit(close, Cmd::EndText, label);
        let mut edge = close.x - 4.;
        if self.ready() {
            let active = self.selected.active();
            let cmd = if active {
                Cmd::CopyScreenText
            } else {
                Cmd::SelectTextAll
            };
            let name = if active {
                p.l("复制  ⌘C", "Copy  ⌘C")
            } else {
                p.l("全选  ⌘A", "All  ⌘A")
            };
            let primary = rect(edge - 94., bar.y + 6., 94., 34.);
            edge = primary.x - 5.;
            s.sunny(primary, 11., self.control.as_ref() == Some(&cmd));
            s.center(primary, name, 13., 0.36, NAVY);
            s.hit(primary, cmd, name);
            let review = rect(edge - 61., bar.y + 6., 61., 34.);
            edge = review.x - 6.;
            if self.control == Some(Cmd::ReviewText) {
                s.fill(review, 10., WHITE.a(0.15))
            }
            s.center(review, p.l("校对…", "Review"), 12.5, 0.28, WHITE);
            s.hit(
                review,
                Cmd::ReviewText,
                p.l("打开校对和表格工具", "Open review and table tools"),
            );
        }
        s.icon(
            rect(bar.x + 15., bar.y + 14., 18., 18.),
            "text.viewfinder",
            SUN,
        );
        let count = self.selected.text.chars().count();
        let hint = if self.error {
            p.l(
                "无法识别，请重新取景",
                "Recognition failed. Try another area.",
            )
            .into()
        } else if self.page.is_none() {
            p.l("正在识别，可以直接拖选…", "Recognizing… Drag over text now")
                .into()
        } else if !self.ready() {
            p.l("未找到清晰文字 · Esc 退出", "No text found · Esc to exit")
                .into()
        } else if count > 0 {
            if p.english() {
                format!("{count} characters selected")
            } else {
                format!("已选 {count} 个字符")
            }
        } else {
            p.l("拖动选字  ·  点按选行", "Drag text · Click a line")
                .into()
        };
        s.text(
            rect(bar.x + 43., bar.y, (edge - bar.x - 44.).max(1.), bar.h),
            hint,
            13.,
            0.22,
            WHITE,
        );
    }
}

impl Editor {
    fn scan_data(&self) -> Result<(Rect, Vec<u8>)> {
        let area = self.selection.unwrap_or(self.area);
        if self.parts.is_empty() {
            // Align the normalized Vision boxes with the exact rounded crop.
            let (bytes, world) = self.render_area(area, &self.doc)?;
            let origin = self.win.frame().origin();
            Ok((world.shift(pt(-origin.x, -origin.y)), bytes))
        } else {
            let (bytes, _) = self.output()?;
            let image = board::decode(&bytes)?;
            let b = self.win.bounds();
            let visible = rect(22., 78., b.w - 44., b.h - 110.).fit(
                pt(image.pixelsWide() as f64, image.pixelsHigh() as f64),
                false,
            );
            Ok((visible, bytes))
        }
    }
    pub(super) fn draw_scan(&self, scan: &Scan, p: &Prefs) {
        let mut s = Scene::default();
        let b = self.win.bounds();
        let area = scan.area;
        if let Some(composite) = &scan.composite {
            s.fill(b, 0., Color(0x101b30, 1.));
            s.image(area, composite, 0.);
        } else {
            if self.shot() && self.selection.is_some() {
                for r in [
                    rect(0., 0., b.w, area.y),
                    rect(0., area.top(), b.w, b.h - area.top()),
                    rect(0., area.y, area.x, area.h),
                    rect(area.right(), area.y, b.w - area.right(), area.h),
                ] {
                    if r.w > 0. && r.h > 0. {
                        s.fill(r, 0., Color(0x06122d, 0.5))
                    }
                }
                s.border(area.inset(-0.75), 1., SUN, 1.5);
            }
            if !self.doc.marks.is_empty() {
                s.clip(area, 0.);
                mark_scene(
                    &mut s,
                    &self.doc,
                    self.pixels,
                    self.area,
                    false,
                    None,
                    &self.bitmap,
                );
                s.pop();
            }
        }
        scan.draw(&mut s, p, Theme::current());
        self.win.view.set(s)
    }
    pub(in crate::mac) fn direct_selection(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.direct)
    }
    pub(super) fn scan_key(&self, b: Binding) -> Cmd {
        match (b.code, b.mods) {
            (53, _) | (13, CMD) | (31, 0) => Cmd::EndText,
            (0, CMD) => Cmd::SelectTextAll,
            (8, CMD) | (36 | 76, 0) => Cmd::CopyScreenText,
            _ => Cmd::Noop,
        }
    }
    pub(super) fn reset_scan(&mut self, p: &Prefs) {
        self.win.view.text_regions(Vec::new());
        self.scan = None;
        self.render(p)
    }
}
impl App {
    pub(in crate::mac) fn begin_text_capture(&mut self) -> Result<()> {
        if self.capturing {
            return Ok(());
        }
        self.begin_shot()?;
        if self.capturing {
            self.reading.screen_request = true;
        }
        Ok(())
    }
    pub(in crate::mac) fn select_picture(
        &mut self,
        data: Vec<u8>,
        placement: Option<Rect>,
    ) -> Result<()> {
        if self.capturing {
            return Ok(());
        }
        self.hide_shelf();
        self.history.win.hide();
        let frame = placement
            .and_then(|place| {
                ui::screens()
                    .into_iter()
                    .map(|s| rr(s.frame()))
                    .find(|r| r.contains(place.center()))
            })
            .unwrap_or_else(|| rr(ui::active_screen().frame()));
        let bitmap = board::decode(&data)?;
        let id = self.next();
        let editor = Editor::new(id, frame, bitmap, Source::Picture(placement))?;
        self.editors.insert(id, editor);
        self.capturing = true;
        if let Err(err) = self.start_scan(id, true) {
            self.close_editors();
            return Err(err);
        }
        Ok(())
    }
    pub(super) fn start_scan(&mut self, n: u64, direct: bool) -> Result<()> {
        let Some(e) = self.editors.get(&n) else {
            return Ok(());
        };
        let (area, input, composite) = if e.doc.marks.is_empty() && e.parts.is_empty() {
            // Send an immutable pixel reference to Vision. Avoid compressing a
            // 4K screen to PNG on the AppKit thread and decoding it again.
            let image = e.bitmap.CGImage().ok_or("Missing pixels")?;
            let (area, image) = if e.shot()
                && let Some(area) = e.selection
            {
                let cut = crop(area, e.area, e.pixels.size()).ok_or("Empty region")?;
                let image =
                    CGImage::with_image_in_rect(Some(&image), nr(cut)).ok_or("Invalid crop")?;
                let exact = rect(cut.x, e.pixels.h - cut.top(), cut.w, cut.h);
                (e.pixels.map_rect(exact, e.area), image)
            } else {
                (e.area, objc2_core_foundation::Type::retain(&*image))
            };
            (area, vision::Input::Pixels(image), None)
        } else {
            // Marks, especially solid covers, MUST be rasterized before OCR.
            let (area, bytes) = e.scan_data()?;
            let composite = if e.parts.is_empty() {
                None
            } else {
                Some(board::image(&bytes).ok_or("Missing collage image")?)
            };
            (area, vision::Input::Encoded(bytes), composite)
        };
        self.board.cancel_pending();
        self.focus.cancel();
        let token = self.next();
        for (&other, editor) in &mut self.editors {
            if other != n && editor.scan.is_some() {
                editor.reset_scan(&self.prefs)
            }
        }
        let e = self.editors.get_mut(&n).unwrap();
        e.hover = None;
        e.hint = false;
        e.extras = false;
        e.drag = None;
        e.scan = Some(Scan::new(token, area, composite, direct, e.win.bounds()));
        e.render(&self.prefs);
        if !self.prefs.isolated {
            e.win.show(true);
        }
        self.run_selection_ocr(token, input);
        Ok(())
    }
    pub(in crate::mac) fn scan_result(&mut self, token: u64, result: Result<Page>) {
        for editor in self.editors.values_mut() {
            if let Some(s) = editor.scan.as_mut()
                && s.token == token
            {
                s.finish(result, &editor.win);
                editor.render(&self.prefs);
                return;
            }
        }
    }
    pub(super) fn scan_input(
        &mut self,
        n: u64,
        k: Mouse,
        pos: Point,
        event: &NSEvent,
    ) -> Result<()> {
        let Some(e) = self.editors.get_mut(&n) else {
            return Ok(());
        };
        let Some(scan) = e.scan.as_mut() else {
            return Ok(());
        };
        let alt = event.modifierFlags().contains(NSEventModifierFlags::Option);
        let (redraw, cmd) = scan.input(&e.win, k, pos, alt);
        if redraw {
            e.render(&self.prefs)
        }
        if let Some(cmd) = cmd {
            self.scan_command(n, cmd)?
        }
        Ok(())
    }
    pub(super) fn scan_command(&mut self, n: u64, cmd: Cmd) -> Result<()> {
        let Some(e) = self.editors.get_mut(&n) else {
            return Ok(());
        };
        let Some(s) = e.scan.as_mut() else {
            return Ok(());
        };
        match cmd {
            Cmd::SelectTextAll => {
                s.all(&e.win);
                e.render(&self.prefs)
            }
            Cmd::ReviewText if s.ready() => {
                let selection = s.selected.clone();
                let area = s.area;
                let page = s.page.as_ref().unwrap().clone();
                let bytes = e.scan_data()?.1;
                self.review_text(&bytes, page, area, selection)?;
            }
            Cmd::CopyScreenText if s.ready() && s.selected.active() => {
                let text = s.selected.text.clone();
                // Leaving a plain screenshot must not save an image or add a
                // shelf item. Preserve ongoing drawing and collage work.
                let dismiss =
                    s.direct || (e.shot() && e.parts.is_empty() && e.doc.marks.is_empty());
                self.store_read_text(text, false)?;
                if dismiss {
                    self.close_editors()
                } else if let Some(e) = self.editors.get_mut(&n) {
                    e.reset_scan(&self.prefs)
                }
            }
            Cmd::EndText | Cmd::Close | Cmd::ReadPicture => {
                if s.direct {
                    self.close_editors()
                } else {
                    e.reset_scan(&self.prefs);
                    self.cancel_selection_ocr()
                }
            }
            _ => {}
        }
        Ok(())
    }
}
