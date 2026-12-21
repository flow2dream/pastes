//! History and settings, rendered in AppKit visual-effect panels. A real text
//! field handles selection, marked text, VoiceOver and input method composition.
use super::*;
use pastes::{
    selection::{Action, Picks},
    storage::Snapshot,
};
use std::collections::HashMap;
use std::{
    cell::Cell,
    collections::HashSet,
    time::{Duration, Instant},
};

/// Bounded image cache shared by the shelf and the history view. Access time
/// matters here because the newest history entry need not be the visible one.
#[derive(Default)]
pub struct Thumbs {
    items: HashMap<String, (R<NSImage>, Cell<Instant>)>,
    pending: HashSet<String>,
    retry: HashMap<String, Instant>,
}
impl Thumbs {
    const CAPACITY: usize = 128;
    pub fn get(&self, key: &str) -> Option<&R<NSImage>> {
        let (image, time) = self.items.get(key)?;
        time.set(Instant::now());
        Some(image)
    }
    pub fn request(&mut self, key: &str) -> bool {
        let now = Instant::now();
        self.retry.retain(|_, t| *t > now);
        !self.items.contains_key(key)
            && !self.retry.contains_key(key)
            && self.pending.len() < 16
            && self.pending.insert(key.to_owned())
    }
    pub fn finish(&mut self, key: String, image: Option<R<NSImage>>) {
        self.pending.remove(&key);
        let Some(image) = image else {
            self.retry
                .insert(key, Instant::now() + Duration::from_secs(10));
            return;
        };
        if self.items.len() >= Self::CAPACITY
            && let Some(old) = self
                .items
                .iter()
                .min_by_key(|(_, (_, time))| time.get())
                .map(|(id, _)| id.clone())
        {
            self.items.remove(&old);
        }
        self.items.insert(key, (image, Cell::new(Instant::now())));
    }
}
pub struct HistoryPanel {
    pub win: Window,
    pub search: R<NSTextField>,
    pub query: String,
    pub pinned: bool,
    pub needs_paste_access: bool,
    pub scroll: f64,
    pub maximum: f64,
    pub first: Option<String>,
    pub picks: Picks,
    pub missing: Vec<String>,
    rows: [Vec<Record>; 2],
    image_filter: Option<system::ImageVisibility>,
    search_style: Option<(bool, bool, bool)>,
}
fn scrollbar(s: &mut Scene, r: Rect, max: f64, scroll: f64, t: Theme) {
    if max > 1. {
        let h = (r.h * r.h / (r.h + max)).max(24.);
        s.fill(
            rect(
                r.right() - 4.,
                r.top() - h - scroll / max * (r.h - h),
                3.,
                h,
            ),
            1.5,
            t.scroll,
        );
    }
}
fn hovered(win: &Window, r: Rect) -> bool {
    win.visible() && r.contains(win.local())
}
mod style;
pub(super) use style::{Palette, RADIUS as PANEL_RADIUS, RIM as PANEL_RIM};

fn section(
    s: &mut Scene,
    palette: Palette,
    r: Rect,
    title: &str,
    icon: &'static str,
    count: usize,
) {
    let pin = icon == "pin.fill";
    let c = if pin { palette.gold } else { palette.accent };
    s.icon(rect(r.x, r.center().y - 7., 14., 14.), icon, c);
    let w = draw::text_width(title, 13., 0.32) + 2.;
    s.text(rect(r.x + 20., r.y, w, r.h), title, 13., 0.32, palette.ink);
    let count = count.to_string();
    let pill = rect(
        r.x + 27. + w,
        r.center().y - 9.,
        (draw::text_width(&count, 11., 0.33) + 12.).max(20.),
        18.,
    );
    s.fill(
        pill,
        9.,
        if pin {
            SUN.a(if palette.theme.dark { 0.16 } else { 0.46 })
        } else {
            palette.hover
        },
    );
    s.center(pill, count, 11., 0.33, c);
}
fn search_appearance(field: &NSTextField, text: &str, palette: Palette) {
    field.setTextColor(Some(&palette.ink.native()));
    field.setAccessibilityLabel(Some(&ns(text)));
    let font = NSFont::systemFontOfSize_weight(15., 0.08);
    let color = palette.secondary.native();
    // Keep selection, IME composition and key handling in NSTextField.
    unsafe {
        let attrs = NSDictionary::from_slices(
            &[NSFontAttributeName, NSForegroundColorAttributeName],
            &[&*font as &AnyObject, &*color as &AnyObject],
        );
        let label = NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &ns(text),
            Some(&attrs),
        );
        field.setPlaceholderAttributedString(Some(&label));
    }
}
const HISTORY_WIDTH: f64 = 440.;
const MAX_HEIGHT: f64 = 636.;
const EDGE: f64 = 14.;
const BAR_BOTTOM: f64 = 103.;
const TOP: f64 = BAR_BOTTOM + 6.;
const BOTTOM: f64 = 51.;
pub(super) const ROW: f64 = 60.;
const SECTION: f64 = 32.;
const GROUP_GAP: f64 = 4.;
const PAD: f64 = 4.;
const EMPTY: f64 = 154.;

fn search_bar(w: f64, h: f64) -> Rect {
    rect(EDGE, h - BAR_BOTTOM, w - 2. * EDGE, 40.)
}
fn search_frame(w: f64, h: f64) -> Rect {
    let bar = search_bar(w, h);
    rect(bar.x + 37., bar.y + 8., bar.w - 76., 23.)
}

/// A cumulative bottom offset supports binary search while keeping the
/// summaries in the original snapshot. There is no view per history item.
struct Record {
    index: usize,
    matched_file: Option<usize>,
    end: f64,
}
fn preview_lines(text: &str) -> impl Iterator<Item = &str> {
    // Cap the look-ahead even for large clipboard payloads. A record's
    // search and paste still use the original, unmodified string.
    let end = text
        .char_indices()
        .nth(680)
        .map_or(text.len(), |(byte, _)| byte);
    text[..end]
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(2)
}
fn record_height(item: &pastes::history::Summary) -> f64 {
    if !item.image && item.files.is_none() && preview_lines(&item.content).nth(1).is_some() {
        ROW + 19.
    } else {
        ROW
    }
}
fn rows_height(group: &[Record]) -> f64 {
    group.last().map_or(0., |record| record.end)
}
/// Both scrolling and sizing use the same measured heights. Keep the top
/// edge fixed while filtering so the insertion point doesn't move on screen.
fn content_height(groups: &[Vec<Record>; 2]) -> f64 {
    let gap = if groups.iter().all(|group| !group.is_empty()) {
        GROUP_GAP
    } else {
        0.
    };
    gap + groups
        .iter()
        .filter(|g| !g.is_empty())
        .map(|g| SECTION + 2. * PAD + rows_height(g))
        .sum::<f64>()
}
fn fitted_frame(frame: Rect, available: Rect, content: f64) -> Rect {
    let height = TOP + BOTTOM + if content == 0. { EMPTY } else { content };
    let height = height.min(MAX_HEIGHT).min(available.h).floor();
    let y = (frame.top() - height).clamp(available.y, (available.top() - height).max(available.y));
    let x = frame
        .x
        .clamp(available.x, (available.right() - frame.w).max(available.x));
    rect(x, y, frame.w, height)
}
impl HistoryPanel {
    pub fn new() -> Self {
        let h = MAX_HEIGHT
            .min(ui::active_screen().visibleFrame().size.height - 30.)
            .max(300.);
        let win = Window::new(Id::History, rect(0., 0., HISTORY_WIDTH, h));
        let search = NSTextField::initWithFrame(
            NSTextField::alloc(mt()),
            nr(search_frame(HISTORY_WIDTH, h)),
        );
        search.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinYMargin | NSAutoresizingMaskOptions::ViewWidthSizable,
        );
        search.setEditable(true);
        search.setSelectable(true);
        search.setBezeled(false);
        search.setDrawsBackground(false);
        search.setBordered(false);
        search.setFocusRingType(NSFocusRingType::None);
        search.setFont(Some(&NSFont::systemFontOfSize_weight(15., 0.08)));
        search.setUsesSingleLineMode(true);
        win.view.addSubview(&search);
        win.panel.setInitialFirstResponder(Some(&search));
        Self {
            win,
            search,
            query: String::new(),
            pinned: false,
            needs_paste_access: false,
            scroll: 0.,
            maximum: 0.,
            first: None,
            picks: Default::default(),
            missing: vec![],
            rows: Default::default(),
            image_filter: None,
            search_style: None,
        }
    }
    pub fn show(&mut self, mouse: bool, anchor: Point) {
        let v = rr(ui::active_screen().visibleFrame());
        let r = self.win.frame();
        let p = if mouse {
            rp(NSEvent::mouseLocation())
        } else {
            anchor
        };
        self.win
            .panel
            .setFrameOrigin(np(rect(p.x - r.w * 0.5, p.y - r.h - 6., r.w, r.h)
                .inside(v.inset(6.))
                .origin()));
        // A nonactivating panel can edit a query without activating Pastes.
        // Menu bar clicks leave the destination's insertion point untouched.
        self.win.show(mouse);
        if mouse {
            self.focus_search();
        }
    }
    pub fn focus_search(&self) {
        self.win.panel.makeKeyWindow();
        self.win.panel.makeFirstResponder(Some(&self.search));
        unsafe { self.search.selectText(None) };
    }
    pub fn choose(&mut self, snap: &Snapshot, key: &str, extend: bool) -> Result<()> {
        let entries = self
            .rows
            .iter()
            .flatten()
            .filter_map(|r| snap.history.get(r.index).map(|s| s.id.as_str()))
            .collect::<Vec<_>>();
        if entries.contains(&key) {
            self.picks.select(key, extend, &entries)?;
        }
        Ok(())
    }
    pub fn release_for_paste(&self) {
        if !self.pinned {
            self.win.hide();
        } else if self.win.panel.isKeyWindow() {
            // An active field editor in a nonactivating panel can hold keyboard
            // focus even though NSWorkspace still reports the external app.
            self.win.hide();
            self.win.show(false);
        }
    }
    /// Discard row indices when the owning snapshot or search term changes.
    pub fn invalidate(&mut self) {
        self.image_filter = None;
    }
    pub fn check_query(&mut self) -> bool {
        let q = self.search.stringValue().to_string();
        if q == self.query {
            return false;
        }
        self.query = q;
        self.invalidate();
        self.scroll = 0.;
        true
    }
    pub fn render(&mut self, p: &Prefs, snap: &Snapshot, thumbs: &Thumbs, notice: &str) {
        self.render_with_theme(p, snap, thumbs, notice, Theme::current());
    }
    pub(super) fn render_with_theme(
        &mut self,
        p: &Prefs,
        snap: &Snapshot,
        thumbs: &Thumbs,
        notice: &str,
        t: Theme,
    ) {
        let palette = Palette::for_panels(t, p.solid_panels);
        self.filter(p, snap);
        let full = content_height(&self.rows);
        self.fit_content(full);
        let bounds = self.win.bounds();
        let w = bounds.w;
        let h = bounds.h;
        let mut s = Scene::default();
        palette.base(&mut s, bounds);
        self.header(&mut s, p, palette, bounds);
        self.missing.clear();
        let list = rect(5., BOTTOM, w - 10., h - TOP - BOTTOM);
        self.maximum = (full - list.h).max(0.);
        self.scroll = self.scroll.clamp(0., self.maximum);
        let mut y = list.top() + self.scroll;
        let mut rows = RecordRows {
            palette,
            viewport: list,
            mouse: self.win.visible().then(|| self.win.local()),
            p,
            thumbs,
            missing: &mut self.missing,
            picks: &self.picks,
        };
        s.clip(rect(EDGE - 1., list.y, w - 2. * EDGE + 2., list.h), 20.);
        for (index, group) in self.rows.iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let pinned = index == 0;
            if !pinned && !self.rows[0].is_empty() {
                y -= GROUP_GAP;
            }
            let (title, icon) = if pinned {
                (p.l("已固定", "Pinned"), "pin.fill")
            } else if !self.query.is_empty() {
                (p.l("搜索结果", "Results"), "magnifyingglass")
            } else {
                (p.l("最近复制", "Recent"), "clock")
            };
            y -= SECTION;
            let header = rect(EDGE + 6., y + 1., w - 2. * (EDGE + 8.), SECTION);
            if header.clip(list).h > 0. {
                section(&mut s, palette, header, title, icon, group.len());
            }
            let height = 2. * PAD + rows_height(group);
            let top = y;
            y -= height;
            if top <= list.y || y >= list.top() {
                continue;
            }
            // Bound the actual shape, including its shadow, even for 10,000 rows.
            let bottom = y.max(list.y - 28.);
            let card = rect(
                EDGE,
                bottom,
                w - 2. * EDGE,
                top.min(list.top() + 28.) - bottom,
            );
            palette.surface(&mut s, card, 17.);
            if pinned {
                s.tile(
                    card.inset(0.5),
                    16.5,
                    palette.pinned,
                    duck::AMBER.a(0.48),
                    1.,
                );
            }
            let skip = group.partition_point(|record| top - PAD - record.end >= list.top());
            for (i, record) in group.iter().enumerate().skip(skip) {
                let start = if i == 0 { 0. } else { group[i - 1].end };
                if top - PAD - start <= list.y {
                    break;
                }
                let row = rect(
                    EDGE + PAD,
                    top - PAD - record.end,
                    w - 2. * (EDGE + PAD),
                    record.end - start,
                );
                rows.draw(
                    &mut s,
                    row,
                    i,
                    &snap.history[record.index],
                    record.matched_file,
                );
            }
        }
        if full == 0. {
            self.empty(&mut s, p, palette, w, list);
        }
        if self.scroll > 0. {
            s.gradient(
                rect(EDGE, list.top() - 14., w - 2. * EDGE, 14.),
                0.,
                palette.card.a(0.),
                palette.card,
                90.,
            );
        }
        if self.scroll < self.maximum {
            s.gradient(
                rect(EDGE, list.y, w - 2. * EDGE, 14.),
                0.,
                palette.card,
                palette.card.a(0.),
                90.,
            );
        }
        s.pop();
        scrollbar(&mut s, list, self.maximum, self.scroll, t);
        let first_is_file = self
            .rows
            .iter()
            .flatten()
            .next()
            .is_some_and(|r| snap.history[r.index].files.is_some());
        if self.picks.active {
            self.selection_bar(&mut s, p, palette, snap, notice, w)
        } else {
            self.footer(&mut s, p, notice, palette, w, first_is_file)
        }
        self.win.set_panel(s, palette.theme.solid);
    }
    fn filter(&mut self, p: &Prefs, snap: &Snapshot) {
        use system::ImageVisibility::{HideAll, HideShelved, ShowAll};
        let mode = if p.enabled && snap.library_error.is_none() {
            p.images
        } else {
            ShowAll
        };
        if self.image_filter != Some(mode) {
            let shelved = (mode == HideShelved).then(|| snap.shelved_images());
            self.rows.iter_mut().for_each(Vec::clear);
            let q = ns(&self.query);
            let lower = self.query.to_ascii_lowercase();
            for (index, i) in snap.history.iter().enumerate() {
                let ocr_match = p.index_text
                    && !self.query.is_empty()
                    && i.image
                    && i.ocr
                        .as_ref()
                        .is_some_and(|t| ns(t).localizedCaseInsensitiveContainsString(&q));
                // Hidden shelf images stay out of recents, but a deliberate
                // search can find text in them when the user opted in.
                if i.image
                    && !ocr_match
                    && (mode == HideAll
                        || shelved
                            .as_ref()
                            .is_some_and(|ids| ids.contains(i.id.as_str())))
                {
                    continue;
                }
                let mut matched_file = None;
                if !self.query.is_empty() {
                    if let Some(files) = &i.files {
                        matched_file = matching_file(files, &q, &lower);
                        if matched_file.is_none() {
                            continue;
                        }
                    } else if !ocr_match
                        && !ns(&i.content).localizedCaseInsensitiveContainsString(&q)
                    {
                        continue;
                    }
                }
                let group = &mut self.rows[(!i.pinned) as usize];
                group.push(Record {
                    index,
                    matched_file,
                    end: rows_height(group) + record_height(i),
                });
            }
            self.image_filter = Some(mode);
            self.first = self
                .rows
                .iter()
                .flatten()
                .next()
                .map(|row| snap.history[row.index].id.clone());
        }
    }
    fn fit_content(&self, full: f64) {
        let screen = if self.win.visible() {
            self.win.panel.screen().unwrap_or_else(ui::active_screen)
        } else {
            ui::active_screen()
        };
        let frame = self.win.frame();
        let next = fitted_frame(frame, rr(screen.visibleFrame()).inset(6.), full);
        if (next.h - frame.h).abs() >= 0.5
            || self.win.visible() && frame.clip(rr(screen.visibleFrame())).w < frame.w.min(48.)
        {
            self.win.resize(next);
        }
    }
    fn header(&mut self, s: &mut Scene, p: &Prefs, palette: Palette, bounds: Rect) {
        let (w, h) = (bounds.w, bounds.h);
        palette.masthead(s, bounds, "Pastes");
        let shot_label = p.l("截图", "Capture");
        let shot_width = draw::text_width(shot_label, 13., 0.34) + 47.;
        let shot = rect(w - EDGE - 88. - shot_width, h - 50., shot_width, 36.);
        s.sunny(shot, 14., hovered(&self.win, shot));
        s.icon(rect(shot.x + 13., shot.y + 9., 18., 18.), "camera", NAVY);
        s.text(
            rect(shot.x + 36., shot.y, shot.w - 43., 36.),
            shot_label,
            13.,
            0.34,
            NAVY,
        );
        s.hit(
            shot,
            Cmd::Shot,
            format!(
                "{} · {}",
                p.l("框选截图", "Take a screenshot"),
                p.bindings[2].label()
            ),
        );
        let multi = rect(shot.x - 63., shot.y, 55., 36.);
        palette.button(s, multi, hovered(&self.win, multi));
        let label = if self.picks.active {
            p.l("取消多选 · Esc", "Cancel selection · Esc")
        } else {
            p.l("多选 · ⌘ 点击", "Select multiple · ⌘ click")
        };
        s.center(
            multi,
            if self.picks.active {
                p.l("取消", "Cancel")
            } else {
                p.l("多选", "Select")
            },
            12.5,
            0.30,
            palette.accent,
        );
        s.hit(multi, Cmd::TogglePicks, label);
        let bar = search_bar(w, h);
        palette.surface(s, bar, 14.);
        if !self.query.is_empty() || self.win.panel.isKeyWindow() {
            s.border(bar.inset(0.65), 13.35, palette.accent.a(0.72), 1.3);
        }
        s.icon(
            rect(bar.x + 13., bar.y + 11.5, 17., 17.),
            "magnifyingglass",
            palette.accent,
        );
        let search_label = p.l("搜索文字、文件名或类型", "Search text, filenames or types");
        let style = (p.english(), palette.theme.contrast, palette.theme.dark);
        if self.search_style != Some(style) {
            search_appearance(&self.search, search_label, palette);
            self.search_style = Some(style);
        }
        s.hit(bar, Cmd::FocusSearch, search_label);
        if !self.query.is_empty() {
            let clear = rect(bar.right() - 35., bar.y + 6., 28., 28.);
            s.oval(clear.inset(5.), palette.secondary.a(0.15), 0.);
            s.icon(clear.inset(9.), "xmark", palette.secondary);
            s.hit(clear, Cmd::ClearSearch, p.l("清除搜索", "Clear search"));
        }
        for (offset, icon, active, cmd, title) in [
            (
                94.,
                if self.pinned { "pin.fill" } else { "pin" },
                self.pinned,
                Cmd::KeepPanel,
                if self.pinned {
                    p.l("取消固定面板", "Unpin panel")
                } else {
                    p.l("固定历史面板", "Keep panel open")
                },
            ),
            (
                50.,
                "gearshape",
                false,
                Cmd::Settings,
                p.l("设置", "Settings"),
            ),
        ] {
            let r = rect(w - offset, shot.y, 36., 36.);
            if active {
                s.sunny(r, 14., hovered(&self.win, r));
            } else {
                palette.button(s, r, hovered(&self.win, r));
            }
            s.icon(r.inset(9.), icon, if active { NAVY } else { palette.ink });
            s.hit(r, cmd, title);
        }
    }
    fn empty(&self, s: &mut Scene, p: &Prefs, palette: Palette, w: f64, list: Rect) {
        let blank = self.query.is_empty();
        let c = list.center();
        let picture = rect(0., 0., 80., 80.).at(pt(c.x, c.y + 28.));
        s.oval(
            rect(c.x - 36., picture.y - 3., 72., 9.),
            palette.accent.a(0.09),
            0.,
        );
        s.duck(picture, if blank { Duck::Wave } else { Duck::Look });
        if blank {
            s.icon(
                rect(c.x + 36., c.y + 42., 20., 20.),
                "sparkles",
                duck::AMBER,
            );
        } else {
            s.medallion(rect(c.x + 22., c.y - 9., 29., 29.), "magnifyingglass");
        }
        s.center(
            rect(22., c.y - 42., w - 44., 25.),
            if blank {
                p.l("暂无剪贴板历史", "No clipboard history")
            } else {
                p.l("没有匹配的记录", "No results")
            },
            16.,
            0.32,
            palette.ink,
        );
        s.center(
            rect(22., c.y - 66., w - 44., 22.),
            if blank {
                p.l(
                    "复制文字、图片或访达中的文件和文件夹",
                    "Copy text, images, files or folders to get started",
                )
            } else {
                p.l("试试其他关键词", "Try a different keyword")
            },
            13.,
            0.12,
            palette.secondary,
        );
    }
    fn selection_bar(
        &self,
        s: &mut Scene,
        p: &Prefs,
        palette: Palette,
        snap: &Snapshot,
        notice: &str,
        w: f64,
    ) {
        let n = self.picks.ids().len();
        let action = self.picks.action(&snap.history);
        let mut help = if n > 1 {
            p.l("按选择顺序合并", "In selection order")
        } else {
            p.l("点选记录 · ⇧ 连选", "Select rows · Shift for range")
        };
        let mut ready = true;
        let label = match action {
            Action::Empty => {
                ready = false;
                p.l("粘贴", "Paste").to_owned()
            }
            Action::Missing => {
                help = p.l(
                    "有记录已移除，请重新选择",
                    "Selection changed. Select again.",
                );
                ready = false;
                p.l("已失效", "Unavailable").into()
            }
            Action::Mixed => {
                help = p.l("文字、图片、文件请分开选择", "Select one kind at a time");
                ready = false;
                p.l("混合类型", "Mixed types").into()
            }
            Action::Files(count) => {
                help = p.l("保留原件 · 不自动粘贴", "References only · Copy only");
                if p.english() {
                    format!("Copy {count} files")
                } else {
                    format!("拷贝 {count} 项")
                }
            }
            Action::Images => {
                help = p.l("按选择顺序纵向拼图", "Join images vertically");
                if p.english() {
                    format!("Join {n} images")
                } else {
                    format!("拼接 {n} 张")
                }
            }
            Action::Text { plain } => {
                if plain {
                    help = p.l("按顺序换行 · 仅文字", "In order · Plain text");
                }
                if plain {
                    if p.english() {
                        format!("Paste {n} as text")
                    } else {
                        format!("粘贴 {n} 条纯文本")
                    }
                } else if p.english() {
                    format!("Paste {n}")
                } else {
                    format!("粘贴 {n} 条")
                }
            }
            Action::Single => p.l("粘贴 1 条", "Paste 1").into(),
        };
        let copy = self.needs_paste_access && ready && !matches!(action, Action::Files(_));
        let label = if copy {
            if p.english() {
                format!("Copy {n}")
            } else {
                format!("复制 {n} 条")
            }
        } else {
            label
        };
        let width = (draw::text_width(&label, 13., 0.34) + 52.).clamp(96., 186.);
        let b = rect(w - EDGE - width, 8., width, 34.);
        if ready {
            s.sunny(b, 13., hovered(&self.win, b));
            s.hit(b, Cmd::SubmitPicks, label.clone());
            s.icon(rect(b.right() - 28., b.y + 10., 14., 14.), "return", NAVY)
        } else {
            s.fill(b, 13., palette.hover)
        }
        s.center(
            rect(b.x, b.y, b.w - if ready { 17. } else { 0. }, b.h),
            label,
            13.,
            0.34,
            if ready { NAVY } else { palette.secondary },
        );
        let hidden = if self.query.is_empty() {
            0
        } else {
            n.saturating_sub(
                self.rows
                    .iter()
                    .flatten()
                    .filter(|r| {
                        snap.history
                            .get(r.index)
                            .is_some_and(|v| self.picks.index(&v.id).is_some())
                    })
                    .count(),
            )
        };
        let outside = if p.english() {
            format!("{hidden} outside search")
        } else {
            format!("含搜索外 {hidden} 条")
        };
        let helper = if !notice.is_empty() {
            notice
        } else if !ready {
            help
        } else if hidden > 0 {
            &outside
        } else if copy {
            p.l("未授权自动粘贴 · 仅复制", "No paste access · Copy only")
        } else {
            help
        };
        s.icon(rect(EDGE + 5., 17., 16., 16.), "checklist", palette.accent);
        s.text(
            rect(EDGE + 29., 8., b.x - EDGE - 32., 34.),
            helper,
            12.5,
            0.16,
            palette.secondary,
        );
    }
    fn footer(
        &self,
        s: &mut Scene,
        p: &Prefs,
        notice: &str,
        palette: Palette,
        w: f64,
        first_is_file: bool,
    ) {
        let clear = rect(EDGE, 8., 34., 34.);
        let hot = hovered(&self.win, clear);
        if hot {
            s.oval(clear, palette.danger.a(0.12), 0.);
        }
        s.icon(
            clear.inset(9.),
            "trash",
            if hot {
                palette.danger
            } else {
                palette.secondary
            },
        );
        s.hit(
            clear,
            Cmd::Clear,
            p.l("清除未固定记录", "Clear unpinned history"),
        );
        let left = clear.right() + 8.;
        if self.needs_paste_access {
            let button = rect(w - EDGE - 148., 8., 148., 34.);
            let title = p.l("启用自动粘贴", "Enable auto-paste");
            s.primary_button(button, hovered(&self.win, button));
            s.center(button, title, 13., 0.30, WHITE);
            s.hit(button, Cmd::AutoPaste, title);
            let help = if notice.is_empty() {
                p.l("需要辅助功能权限", "Accessibility required")
            } else {
                notice
            };
            s.text(
                rect(left, 8., button.x - left - 10., 34.),
                help,
                12.5,
                0.17,
                palette.secondary,
            );
        } else if notice.is_empty() {
            let key = p.bindings[0].label();
            let width = (draw::text_width(&key, 12.5, 0.28) + 22.).clamp(62., 176.);
            let chip = rect(w - EDGE - width, 13., width, 25.);
            palette.keycap(s, chip, &key);
            s.text(
                rect(left, 8., chip.x - left - 10., 34.),
                if self.first.is_none() {
                    p.l("剪贴板快捷键", "Clipboard shortcut")
                } else if first_is_file {
                    p.l(
                        "单击仅复制 · 右键可加入图片架",
                        "Click to copy · Right-click to add to shelf",
                    )
                } else {
                    p.l("单击粘贴到光标处", "Click to paste at cursor")
                },
                12.5,
                0.16,
                palette.secondary,
            );
        } else {
            s.text(
                rect(left, 8., w - left - EDGE, 34.),
                notice,
                12.5,
                0.20,
                palette.secondary,
            );
        }
    }
}

pub(super) fn file_labels(kind: FileKind) -> (&'static str, &'static str) {
    match kind {
        FileKind::Folder => ("文件夹", "Folder"),
        FileKind::Video => ("视频", "Video"),
        FileKind::Audio => ("音频", "Audio"),
        FileKind::Pdf => ("PDF", "PDF"),
        FileKind::Archive => ("压缩包", "Archive"),
        FileKind::Image => ("图片", "Image"),
        FileKind::Symlink => ("符号链接", "Symlink"),
        FileKind::File => ("文件", "File"),
    }
}
// Cache the matching index during filtering, so even a match deep in a
// selection is visible without reordering the files or rescanning on hover.
fn matching_file(files: &FileSelection, query: &NSString, lower: &str) -> Option<usize> {
    let items = files.items();
    items
        .iter()
        .position(|f| ns(f.name()).localizedCaseInsensitiveContainsString(query))
        .or_else(|| {
            items.iter().position(|f| {
                let (zh, en) = file_labels(f.kind);
                zh.contains(lower)
                    || en.eq_ignore_ascii_case(lower)
                    || (f.kind != FileKind::Folder && matches!(lower, "文件" | "file" | "files"))
            })
        })
        .or_else(|| {
            items.iter().position(|f| {
                ns(&f.path.to_string_lossy()).localizedCaseInsensitiveContainsString(query)
            })
        })
}
fn file_size(bytes: u64) -> String {
    let mut size = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB", "PB"] {
        if size < 1000. || unit == "PB" {
            return if unit == "B" || size >= 100. {
                format!("{size:.0} {unit}")
            } else {
                format!("{size:.1} {unit}")
            };
        }
        size /= 1000.;
    }
    unreachable!()
}
struct FileRow {
    title: String,
    detail: String,
    symbol: &'static str,
    color: Color,
}
impl FileRow {
    fn new(
        files: &FileSelection,
        matched_file: Option<usize>,
        p: &Prefs,
        palette: Palette,
    ) -> Self {
        let items = files.items();
        let clean = |text: &str| {
            text.chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>()
        };
        if let [file] = items {
            let (zh, en) = file_labels(file.kind);
            let kind = p.l(zh, en);
            let (symbol, color) = match file.kind {
                FileKind::Folder => ("folder.fill", BLUE),
                FileKind::Video => ("film", draw::INDIGO),
                FileKind::Audio => ("waveform", draw::TEAL),
                FileKind::Pdf => ("doc.richtext", palette.danger),
                FileKind::Archive => ("archivebox", palette.gold),
                FileKind::Image => ("photo", draw::TEAL),
                FileKind::Symlink => ("link", draw::TEAL),
                FileKind::File => ("doc", BLUE),
            };
            Self {
                title: clean(file.name()),
                detail: file.bytes.map_or_else(
                    || kind.to_owned(),
                    |n| format!("{kind}  ·  {}", file_size(n)),
                ),
                symbol,
                color,
            }
        } else {
            let n = items.len();
            if let Some(index) = matched_file {
                return Self {
                    title: clean(items[index].name()),
                    detail: if p.english() {
                        format!("Copy all {n} items")
                    } else {
                        format!("整组复制 {n} 项")
                    },
                    symbol: "doc.on.doc",
                    color: BLUE,
                };
            }
            let mut title = items
                .iter()
                .take(2)
                .map(|f| clean(f.name()))
                .collect::<Vec<_>>()
                .join(p.l("、", ", "));
            if n > 2 {
                title.push('…');
            }
            Self {
                title,
                detail: if p.english() {
                    format!("{n} items")
                } else {
                    format!("共 {n} 项")
                },
                symbol: "doc.on.doc",
                color: BLUE,
            }
        }
    }
}
pub(super) fn history_action(entry: &pastes::history::Summary) -> Cmd {
    // A synthetic Cmd+V into the source Finder window creates a duplicate.
    // File rows only copy unless the user explicitly asks to paste.
    if entry.files.is_some() {
        Cmd::CopyHistory(entry.id.clone())
    } else {
        Cmd::Paste(entry.id.clone())
    }
}
struct RecordRows<'a> {
    palette: Palette,
    viewport: Rect,
    mouse: Option<Point>,
    p: &'a Prefs,
    thumbs: &'a Thumbs,
    missing: &'a mut Vec<String>,
    picks: &'a Picks,
}
impl RecordRows<'_> {
    fn draw(
        &mut self,
        s: &mut Scene,
        row: Rect,
        i: usize,
        entry: &pastes::history::Summary,
        matched_file: Option<usize>,
    ) {
        let list = self.viewport;
        let palette = self.palette;
        let p = self.p;
        let pinned = entry.pinned;
        let hit = row.clip(list);
        if hit.h <= 0. {
            return;
        }
        // Ignore a sliver at the clip edge. It cannot present a clear target.
        let actionable = hit.h >= 20.;
        let hover = actionable && self.mouse.is_some_and(|m| hit.contains(m));
        if i > 0 && row.top() < list.top() - 14. && row.top() > list.y + 14. {
            s.line(
                &[pt(row.x + 60., row.top()), pt(row.right() - 12., row.top())],
                palette.divider,
                0.65,
            );
        }
        let picked = self.picks.index(&entry.id);
        if picked.is_some() {
            s.fill(
                rect(row.x, row.y + 1., row.w, row.h - 2.),
                14.,
                if palette.theme.dark {
                    Color(0x564529, 1.)
                } else {
                    Color(0xfff4cc, 1.)
                },
            )
        } else if hover {
            s.fill(
                rect(row.x, row.y + 1., row.w, row.h - 2.),
                15.,
                palette.hover,
            );
        }
        let file = entry
            .files
            .as_ref()
            .map(|files| FileRow::new(files, matched_file, p, palette));
        let link = !entry.image
            && file.is_none()
            && (entry.content.starts_with("https://") || entry.content.starts_with("http://"));
        let (kind, glyph, tint) = if let Some(ref f) = file {
            (f.detail.as_str(), f.symbol, f.color)
        } else if entry.image {
            (p.l("图片", "Image"), "photo", draw::TEAL)
        } else if link {
            (p.l("链接", "Link"), "link", draw::TEAL)
        } else if entry.info.table {
            (p.l("表格", "Table"), "tablecells", draw::TEAL)
        } else if entry.rich {
            (p.l("富文本", "Rich text"), "textformat", draw::INDIGO)
        } else {
            (p.l("文本", "Text"), "doc.text", BLUE)
        };
        let mut lines = preview_lines(&entry.content);
        let title = if let Some(ref f) = file {
            f.title.as_str()
        } else if entry.image {
            entry
                .ocr
                .as_deref()
                .filter(|s| p.index_text && !s.is_empty())
                .and_then(|s| s.lines().next())
                .unwrap_or(kind)
        } else {
            lines.next().unwrap_or(kind)
        };
        let detail = if entry.image || file.is_some() {
            None
        } else {
            lines.next()
        };
        let preview = title.chars().take(340).collect::<String>();
        if actionable {
            let tip = if let Some(files) = &entry.files {
                let paths = entry.content.chars().take(620).collect::<String>();
                let action = if files.items().len() > 1 {
                    p.l("复制全部项目到剪贴板", "Copy all items to clipboard")
                } else {
                    p.l("复制项目到剪贴板", "Copy item to clipboard")
                };
                format!("{action} · {kind}\n{paths}")
            } else {
                let tip = if entry.image {
                    kind.to_owned()
                } else {
                    entry.content.chars().take(100).collect::<String>()
                };
                format!("{} · {tip}", p.l("粘贴到原输入框", "Paste at cursor"))
            };
            if self.picks.active {
                let action = if picked.is_some() {
                    p.l("取消选择", "Deselect")
                } else {
                    p.l("选择", "Select")
                };
                s.hit(
                    hit,
                    Cmd::Pick(entry.id.clone(), false),
                    format!("{action} · {preview}"),
                )
            } else {
                s.hit(hit, history_action(entry), tip)
            }
        }
        let badge = rect(row.x + 9., row.center().y - 19., 38., 38.);
        if entry.image
            && let Some(im) = self.thumbs.get(&entry.id)
        {
            let z = im.size();
            s.clip(badge, 11.);
            let scale = (badge.w / z.width.max(1.)).max(badge.h / z.height.max(1.));
            let image = rect(0., 0., z.width * scale, z.height * scale).at(badge.center());
            s.image(image, im, 0.);
            s.pop();
            s.border(badge, 11., palette.divider, 0.7);
        } else {
            if entry.image {
                self.missing.push(entry.id.clone());
            }
            palette.symbol(s, badge, glyph, if pinned { palette.gold } else { tint });
        }
        let x = row.x + 60.;
        let width = row.w - if self.picks.active { 108. } else { 136. };
        let time = NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
            &NSDate::dateWithTimeIntervalSince1970(entry.timestamp),
            NSDateFormatterStyle::NoStyle,
            NSDateFormatterStyle::ShortStyle,
        );
        let meta = if entry.info.partial {
            format!("{kind} · {} · {time}", p.l("部分格式", "Partial"))
        } else if entry.image {
            time.to_string()
        } else {
            format!("{kind}  ·  {time}")
        };
        let filename = entry
            .files
            .as_ref()
            .is_some_and(|files| files.items().len() == 1 || matched_file.is_some());
        s.label(
            rect(x, row.top() - 30., width, 22.),
            preview,
            if link { 14. } else { 15. },
            0.26,
            palette.ink,
            if filename {
                draw::Align::Filename
            } else {
                draw::Align::Left
            },
        );
        if let Some(text) = detail {
            s.text(
                rect(x, row.y + 28., width, 20.),
                text.chars().take(340).collect::<String>(),
                13.5,
                0.08,
                palette.secondary,
            );
        }
        s.text(
            rect(x, row.y + 8., width, 20.),
            meta,
            12.5,
            0.12,
            palette.secondary,
        );
        if self.picks.active {
            let bubble = rect(row.right() - 40., row.center().y - 11.5, 23., 23.);
            if let Some(pos) = picked {
                s.oval(bubble, SUN, 0.);
                s.center(
                    bubble,
                    pos.to_string(),
                    if pos < 100 { 12. } else { 10. },
                    0.44,
                    NAVY,
                )
            } else {
                s.oval(bubble.inset(1.5), palette.secondary.a(0.64), 1.4)
            }
            return;
        }
        for (offset, name, cmd, tip) in [
            (
                70.,
                if pinned { "pin.fill" } else { "pin" },
                Cmd::PinHistory(entry.id.clone()),
                if pinned {
                    p.l("取消固定", "Unpin")
                } else {
                    p.l("固定", "Pin")
                },
            ),
            (
                37.,
                "xmark",
                Cmd::DeleteHistory(entry.id.clone()),
                p.l("删除记录", "Delete record"),
            ),
        ] {
            let r = rect(row.right() - offset, row.center().y - 15., 30., 30.);
            let area = r.clip(list);
            if area.h < 18. {
                continue;
            }
            let hot = self.mouse.is_some_and(|m| area.contains(m));
            let delete = matches!(cmd, Cmd::DeleteHistory(_));
            let selected = !delete && pinned;
            let color = if hot && delete {
                palette.danger
            } else if selected {
                palette.gold
            } else if hot {
                palette.accent
            } else {
                palette.action
            };
            if selected {
                s.oval(r.inset(2.), SUN.a(if hot { 0.55 } else { 0.26 }), 0.);
            } else if hot {
                s.oval(r, color.a(0.14), 0.);
            }
            s.icon(r.inset(if delete { 9. } else { 7. }), name, color);
            s.hit(area, cmd, tip);
        }
    }
}
mod settings;
pub use settings::{Page, Settings};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_history_keeps_the_search_field_in_place() {
        let available = rect(-1440., 10., 1440., 775.);
        let old = rect(-910., 135., HISTORY_WIDTH, MAX_HEIGHT);
        let rows: Vec<_> = (0..4)
            .map(|i| Record {
                index: i,
                matched_file: None,
                end: (i + 1) as f64 * ROW,
            })
            .collect();
        let short = fitted_frame(old, available, content_height(&[vec![], rows]));
        assert_eq!(short.h, 440.);
        assert_eq!(short.top(), old.top());
        assert_eq!(short.x, old.x);
        let empty = fitted_frame(short, available, 0.);
        assert_eq!(empty.top(), old.top());
        assert!(empty.h < short.h);
        let long = fitted_frame(empty, available, 640_000.);
        assert_eq!(long, old);
    }
    #[test]
    fn expanding_history_stays_inside_a_short_display() {
        let available = rect(1000., -680., 812., 380.);
        let old = rect(1510., -674., HISTORY_WIDTH, 225.);
        let expanded = fitted_frame(old, available, 2048.);
        assert_eq!(expanded.clip(available), expanded);
        assert_eq!(expanded.h, available.h);
        assert_eq!(expanded.w, old.w);
    }
    #[test]
    fn mixed_rows_account_for_only_the_visible_groups() {
        let lines = "\r\n 第一行  \n\n 第二行\n第三行";
        assert_eq!(
            preview_lines(lines).collect::<Vec<_>>(),
            ["第一行", "第二行"]
        );
        assert_eq!(
            preview_lines(&"🍃".repeat(900))
                .next()
                .unwrap()
                .chars()
                .count(),
            680
        );
        let mut groups: [Vec<Record>; 2] = Default::default();
        assert_eq!(content_height(&groups), 0.);
        groups[0].push(Record {
            index: 3,
            end: ROW,
            matched_file: None,
        });
        let first = content_height(&groups);
        assert_eq!(first, SECTION + 2. * PAD + ROW);
        groups[1].push(Record {
            index: 0,
            matched_file: None,
            end: ROW + 19.,
        });
        groups[1].push(Record {
            index: 2,
            matched_file: None,
            end: ROW * 2. + 19.,
        });
        assert_eq!(content_height(&groups), first * 2. + ROW + 19. + GROUP_GAP);
    }
}
