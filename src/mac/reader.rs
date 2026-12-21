//! Background recognition and optional review. The first interaction always
//! happens on the image, and Copy is the only path that writes the clipboard.
use super::*;
use panels::Palette;
use pastes::recognition::Page;
use std::{
    collections::HashSet,
    sync::Mutex,
    time::{Duration, Instant},
};
const UNIT: Rect = rect(0., 0., 1., 1.);
#[derive(Default)]
pub struct Reading {
    pub panel: Option<Reader>,
    pub screen_request: bool,
    serial: u64,
    index_epoch: u64,
    indexing: bool,
    busy: bool,
    next_request: Option<(u64, vision::Input)>,
    skipped: HashSet<String>,
    last: Option<Instant>,
}
impl Reading {
    pub(super) fn reset_worker(&mut self) {
        self.indexing = false;
        self.busy = false;
        self.next_request = None;
    }
}
pub struct Reader {
    pub win: Window,
    pub memo: memo::Memo,
    image: R<NSImage>,
    image_box: Rect,
    edit: Rect,
    pub page: Page,
    loading: bool,
    error: bool,
    table: bool,
    drag: Option<(Point, Point)>,
    highlight: Vec<Rect>,
    click: Option<Cmd>,
    message: String,
    saved: [Option<String>; 2],
    range_text: Option<String>,
    // Keep edits to a selected excerpt separate from the full-page draft.
    excerpts: Vec<(Vec<Rect>, String)>,
}
impl Reader {
    pub fn new(bytes: &[u8], p: &Prefs) -> Result<Self> {
        let screen = rr(ui::active_screen().visibleFrame()).inset(12.);
        let frame = rect(0., 0., screen.w.min(842.), screen.h.min(550.)).at(screen.center());
        let win = Window::new(Id::Reader, frame);
        let image = board::image(bytes).ok_or("Invalid image")?;
        let size = image.size();
        let (w, h) = (frame.w, frame.h);
        let left = rect(16., 70., (w * 0.54).floor() - 24., h - 162.);
        let edit = rect(left.right() + 12., left.y, w - left.right() - 28., left.h);
        let image_box = left.inset(8.).fit(pt(size.width, size.height), true);
        let memo = memo::Memo::new(
            edit.inset(9.),
            15.,
            p.l("识别结果，可编辑", "Editable recognized text"),
        );
        memo.field.setEditable(false);
        win.view.addSubview(&memo.scroll);
        let reader = Self {
            win,
            memo,
            image,
            image_box,
            edit,
            page: Page::default(),
            loading: true,
            error: false,
            table: false,
            drag: None,
            highlight: vec![],
            click: None,
            message: String::new(),
            saved: [None, None],
            range_text: None,
            excerpts: Vec::new(),
        };
        reader.render(p);
        Ok(reader)
    }
    pub fn finish(&mut self, p: &Prefs, result: Result<Page>) {
        self.loading = false;
        match result {
            Ok(page) => self.page = page,
            Err(_) => self.error = true,
        }
        self.memo.field.setEditable(true);
        self.set_text(&self.page.plain());
        self.render(p);
    }
    fn set_text(&self, s: &str) {
        self.memo.field.setString(&ns(s));
        self.memo.field.setSelectedRange(NSRange::new(0, 0));
        self.memo.field.scrollRangeToVisible(NSRange::new(0, 0));
    }
    fn current(&self) -> String {
        self.memo.field.string().to_string()
    }
    pub fn copy_text(&self) -> String {
        let text = self.memo.field.string();
        let r = self.memo.field.selectedRange();
        if r.length > 0 && r.location.saturating_add(r.length) <= text.length() {
            text.substringWithRange(r).to_string()
        } else {
            text.to_string()
        }
    }
    fn remember(&mut self) {
        let value = self.current();
        if let Some(original) = &self.range_text {
            self.excerpts.retain(|(boxes, _)| *boxes != self.highlight);
            if *original != value {
                if self.excerpts.len() == 24 {
                    self.excerpts.remove(0);
                }
                self.excerpts.push((self.highlight.clone(), value))
            }
        } else {
            self.saved[self.table as usize] = Some(value)
        }
    }
    pub fn all(&mut self, p: &Prefs) {
        self.mode(self.table, p)
    }
    fn set_excerpt(&mut self, text: String) {
        self.table = false;
        let edited = self
            .excerpts
            .iter()
            .find(|(boxes, _)| *boxes == self.highlight)
            .map(|(_, v)| v.as_str())
            .unwrap_or(&text);
        self.set_text(edited);
        self.range_text = Some(text);
    }
    pub fn mode(&mut self, table: bool, p: &Prefs) {
        if self.loading {
            return;
        }
        self.remember();
        self.highlight.clear();
        self.range_text = None;
        self.message.clear();
        self.table = table;
        let value = self.saved[table as usize].clone().unwrap_or_else(|| {
            if table {
                self.page.tsv()
            } else {
                self.page.plain()
            }
        });
        self.set_text(&value);
        self.render(p)
    }
    pub(super) fn check_selection(&mut self, p: &Prefs) {
        let corrected = format!("{}\n✓", self.current());
        self.set_text(&corrected);
        self.all(p);
        assert_eq!(self.current(), corrected);
        let pt = UNIT.map(self.page.lines[0].rect.center(), self.image_box);
        for k in [Mouse::Down, Mouse::Up] {
            self.pointer(k, pt, p);
        }
        assert!(self.range_text.is_some());
        self.set_text("修订选区");
        self.all(p);
        assert_eq!(self.current(), corrected);
        for k in [Mouse::Down, Mouse::Up] {
            self.pointer(k, pt, p);
        }
        assert_eq!(self.current(), "修订选区");
        self.mode(true, p);
        self.mode(false, p);
        assert_eq!(self.current(), corrected);
    }
    pub fn render(&self, p: &Prefs) {
        let t = Palette::for_panels(Theme::current(), p.solid_panels);
        let mut s = Scene::default();
        let b = self.win.bounds();
        let w = b.w;
        let h = b.h;
        t.base(&mut s, b);
        t.masthead(&mut s, b, p.l("图片取字", "Live Text"));
        let close = rect(w - 51., h - 49., 34., 34.);
        t.button(&mut s, close, false);
        s.icon(close.inset(10.), "xmark", t.ink);
        s.hit(close, Cmd::Close, p.l("关闭 · Esc", "Close · Esc"));
        let badge = rect(close.x - 105., close.y + 4., 96., 26.);
        s.fill(badge, 13., t.mint.a(0.10));
        s.icon(rect(badge.x + 10., badge.y + 6., 14., 14.), "lock", t.mint);
        s.center(
            rect(badge.x + 25., badge.y, 65., 26.),
            p.l("本机识别", "On device"),
            11.5,
            0.3,
            t.mint,
        );
        let left = rect(16., self.edit.y, self.edit.x - 28., self.edit.h);
        for (x, title, icon) in [
            (left.x, p.l("原图", "Original"), "photo"),
            (
                self.edit.x,
                p.l("可编辑文字", "Editable text"),
                "text.alignleft",
            ),
        ] {
            s.icon(rect(x + 3., left.top() + 10., 15., 15.), icon, t.accent);
            s.text(
                rect(x + 25., left.top() + 3., 128., 29.),
                title,
                13.,
                0.36,
                t.ink,
            )
        }
        for (idx, label) in [p.l("文本", "Text"), p.l("表格", "Table")]
            .into_iter()
            .enumerate()
        {
            let button = rect(
                self.edit.right() - 112. + idx as f64 * 56.,
                left.top() + 5.,
                55.,
                26.,
            );
            if idx == self.table as usize {
                s.fill(button, 10., t.accent.a(0.13))
            }
            s.center(
                button,
                label,
                12.,
                0.29,
                if idx == self.table as usize {
                    t.accent
                } else {
                    t.secondary
                },
            );
            if !self.loading {
                s.hit(button, Cmd::ReadMode(idx == 1), label)
            }
        }
        t.surface(&mut s, left, 16.);
        s.clip(left.inset(6.), 12.);
        s.image(self.image_box, &self.image, 6.);
        for area in &self.highlight {
            let r = UNIT.map_rect(*area, self.image_box);
            s.fill(r, 2., Color(0x5294fa, 0.44));
        }
        if let Some((a, z)) = self.drag {
            let r = UNIT.map_rect(Rect::between(a, z), self.image_box);
            s.border(r.inset(-1.), 2., BLUE, 1.5)
        }
        s.pop();
        t.surface(&mut s, self.edit, 16.);
        self.memo.field.setFont(Some(&*if self.table {
            NSFont::monospacedSystemFontOfSize_weight(14., 0.08)
        } else {
            NSFont::systemFontOfSize_weight(15., 0.08)
        }));
        self.memo.field.setAppearance(
            NSAppearance::appearanceNamed(unsafe {
                if t.theme.dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            })
            .as_deref(),
        );
        self.memo.field.setTextColor(Some(&t.ink.native()));
        self.memo
            .field
            .setInsertionPointColor(Some(&t.accent.native()));
        if self.loading || self.page.lines.is_empty() {
            let tip = if self.loading {
                p.l("正在识别文字…", "Reading the image…")
            } else if self.error {
                p.l("无法识别这张图片", "Recognition unavailable")
            } else {
                p.l("未找到清晰文字", "No legible text found")
            };
            self.memo.scroll.setHidden(true);
            s.duck(
                rect(0., 0., 92., 92.).at(self.edit.center() + pt(0., 24.)),
                Duck::Look,
            );
            s.center(
                rect(0., 0., self.edit.w - 16., 30.).at(self.edit.center() - pt(0., 45.)),
                tip,
                14.,
                0.23,
                t.secondary,
            );
        } else {
            self.memo.scroll.setHidden(false)
        }
        let action = rect(w - 142., 16., 126., 38.);
        let all = rect(action.x - 90., 16., 82., 38.);
        let ok = !self.page.lines.is_empty() && !self.loading;
        let hint = if !self.message.is_empty() {
            &self.message
        } else if self.table {
            p.l("按列对齐 · 请核对数据", "Tabular text · Check columns")
        } else {
            p.l(
                "点一行或框选文字，右侧可直接修改",
                "Click or drag over text, then edit",
            )
        };
        s.text(
            rect(22., 16., all.x - 28., 38.),
            hint,
            12.,
            0.12,
            t.secondary,
        );
        if ok {
            let name = p.l("全部", "Show all");
            t.button(&mut s, all, false);
            s.center(all, name, 13., 0.28, t.accent);
            s.hit(all, Cmd::ReadAll, name);
            let label = if self.table {
                p.l("复制表格", "Copy table")
            } else {
                p.l("复制文字", "Copy text")
            };
            s.sunny(action, 14., false);
            s.icon(
                rect(action.x + 14., action.y + 11., 16., 16.),
                "doc.on.doc",
                NAVY,
            );
            s.center(
                rect(action.x + 32., action.y, action.w - 38., action.h),
                label,
                13.,
                0.34,
                NAVY,
            );
            s.hit(action, Cmd::CopyRead, label);
        }
        self.win.set_panel(s, t.theme.solid);
    }
    pub fn pointer(&mut self, k: Mouse, pt: Point, p: &Prefs) -> Option<Cmd> {
        let hit = self.win.view.hit(pt);
        if k == Mouse::Down {
            self.click = hit;
            if !self.loading && self.image_box.contains(pt) {
                self.remember();
                self.range_text = None;
                let a = self.image_box.map(pt, UNIT);
                self.drag = Some((a, a));
                self.message.clear();
            }
        } else if matches!(k, Mouse::Drag | Mouse::Up)
            && let Some((start, _)) = self.drag
        {
            let b = self.image_box.map(pt, UNIT);
            let end = super::pt(b.x.clamp(0., 1.), b.y.clamp(0., 1.));
            let (h, text) = self.page.selection(start, end);
            self.highlight = h;
            self.drag = (k != Mouse::Up).then_some((start, end));
            if k == Mouse::Up {
                if text.is_empty() {
                    self.highlight.clear();
                    let t = self.table;
                    let full = self.saved[t as usize].clone().unwrap_or_else(|| {
                        if t {
                            self.page.tsv()
                        } else {
                            self.page.plain()
                        }
                    });
                    self.set_text(&full)
                } else {
                    self.set_excerpt(text);
                }
            }
            self.render(p);
        } else if k == Mouse::Up && self.click.take() == hit {
            return hit;
        }
        None
    }
}
// Single Vision operation at a time, even when an index and manual request overlap.
static RECOGNITION: Mutex<()> = Mutex::new(());
fn worker(data: vision::Input, details: bool) -> Result<Page> {
    let _guard = RECOGNITION
        .lock()
        .map_err(|_| "Recognition worker unavailable")?;
    vision::recognize(data, details)
}
impl App {
    /// Only opened from the user's explicit Review button. Reuse the exact
    /// observations and selection, so editing never waits for a second scan.
    pub fn review_text(
        &mut self,
        bytes: &[u8],
        page: Page,
        area: Rect,
        selected: pastes::text_selection::Selection,
    ) -> Result<()> {
        let mut reader = Reader::new(bytes, &self.prefs)?;
        reader.finish(&self.prefs, Ok(page));
        if selected.active() {
            reader.remember();
            reader.highlight = selected
                .boxes
                .iter()
                .map(|r| area.map_rect(*r, UNIT))
                .collect();
            reader.set_excerpt(selected.text);
            reader.render(&self.prefs);
        }
        if !self.prefs.isolated {
            self.pause_overlay(true);
            reader.win.show(true)
        }
        self.reading.panel = Some(reader);
        Ok(())
    }
    pub fn cancel_selection_ocr(&mut self) {
        self.reading.next_request = None;
        self.reading.serial = self.next();
    }
    pub fn run_selection_ocr(&mut self, serial: u64, bytes: vision::Input) {
        self.reading.serial = serial;
        self.recognize_latest(serial, bytes);
    }
    // Vision requests cannot be interrupted partway through a page. Retain
    // only the newest waiting image, even after rapid open / close cycles.
    fn recognize_latest(&mut self, serial: u64, bytes: vision::Input) {
        if self.reading.busy {
            self.reading.next_request = Some((serial, bytes));
            return;
        }
        self.reading.busy = true;
        self.compute(
            move || worker(bytes, true),
            move |a, result| {
                if a.reading.serial == serial {
                    a.scan_result(serial, result)
                }
                a.reading.busy = false;
                if let Some((token, bytes)) = a.reading.next_request.take()
                    && a.reading.serial == token
                {
                    a.recognize_latest(token, bytes)
                }
            },
        );
    }
    pub fn close_reader(&mut self) {
        self.reading.next_request = None;
        if self.reading.panel.take().is_some() {
            self.reading.serial = self.next();
            if self.capturing && !self.prefs.isolated {
                self.pause_overlay(false)
            }
        }
    }
    pub fn read_stored(&mut self, k: String, shelf: bool) {
        self.reading.serial = self.next();
        let v = self.reading.serial;
        self.queue(
            false,
            move |s| {
                if shelf {
                    if s.library.get(&k)?.kind != pastes::library::Kind::Image {
                        return Err("Expected an image".into());
                    }
                    Ok(std::fs::read(s.library.path(&k)?)?)
                } else {
                    match s.history.detail(&k)? {
                        Payload::Image(data) => Ok(data),
                        _ => Err("Expected an image".into()),
                    }
                }
            },
            move |a, r| {
                if a.reading.serial == v
                    && !a.capturing
                    && let Err(e) = r.and_then(|b| a.select_picture(b, None))
                {
                    a.error(e)
                }
            },
        );
    }
    pub fn copy_read(&mut self) -> Result<()> {
        let Some(reader) = self.reading.panel.as_mut() else {
            return Ok(());
        };
        let text = reader.copy_text();
        if text.is_empty() || reader.loading {
            return Ok(());
        }
        let table = reader.table;
        self.store_read_text(text, table)?;
        if let Some(r) = &mut self.reading.panel {
            r.message = self.prefs.l("已复制到剪贴板", "Copied to clipboard").into();
            r.render(&self.prefs);
        }
        Ok(())
    }
    pub fn store_read_text(&mut self, text: String, table: bool) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let content = if table {
            use pastes::formats::{self, Flavor, Packet};
            let fields = vec![
                Flavor::new(formats::TSV, text.as_bytes().to_vec()),
                Flavor::new(formats::TEXT, text.as_bytes().to_vec()),
            ];
            Payload::Rich(Packet {
                text,
                items: vec![fields],
                partial: false,
            })
        } else {
            Payload::Text(text, None)
        };
        self.board.write(&content)?;
        let limit = self.prefs.history;
        self.edit_data(move |s| s.history.remember(&content, limit).map(|_| ()));
        Ok(())
    }
    pub fn toggle_index(&mut self) {
        self.prefs.index_text = !self.prefs.index_text;
        self.prefs.save();
        self.reading.index_epoch += 1;
        self.reading.skipped.clear();
        self.history.invalidate();
        if !self.prefs.index_text {
            self.edit_data(|s| s.history.forget_recognition());
        }
        self.refresh();
    }
    pub fn index_next(&mut self) {
        if !self.prefs.index_text
            || self.reading.indexing
            || self.reading.panel.is_some()
            || self.capturing
            || self
                .reading
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_millis(900))
        {
            return;
        }
        self.reading.last = Some(Instant::now());
        let Some(key) = self
            .snap
            .history
            .iter()
            .find(|i| i.image && i.ocr.is_none() && !self.reading.skipped.contains(&i.id))
            .map(|v| v.id.clone())
        else {
            return;
        };
        let epoch = self.reading.index_epoch;
        self.reading.indexing = true;
        self.queue(
            false,
            {
                let key = key.clone();
                move |s| match s.history.detail(&key)? {
                    Payload::Image(b) => Ok(b),
                    _ => Err("Not an image".into()),
                }
            },
            move |a, data| {
                if epoch != a.reading.index_epoch || !a.prefs.index_text {
                    a.reading.indexing = false;
                    return;
                }
                a.compute(
                    move || worker(vision::Input::Encoded(data?), false).map(|page| page.plain()),
                    move |a, result| {
                        a.reading.indexing = false;
                        if !a.prefs.index_text || epoch != a.reading.index_epoch {
                            return;
                        }
                        match result {
                            Ok(text) => {
                                a.edit_data(move |s| s.history.set_recognition(&key, &text))
                            }
                            Err(_) => {
                                a.reading.skipped.insert(key);
                            }
                        }
                    },
                );
            },
        );
    }
}
