//! History and settings, rendered in AppKit visual-effect panels. A real text
//! field handles selection, marked text, VoiceOver and input method composition.
use super::*;
use pastes::storage::Snapshot;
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
    pub missing: Vec<String>,
    rows: [Vec<Record>; 2],
    hide_images: Option<bool>,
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
pub(super) use style::Palette;
pub(super) use style::RADIUS as PANEL_RADIUS;

fn section(s: &mut Scene, palette: Palette, r: Rect, title: &str, icon: &'static str) {
    let c = palette.secondary;
    s.icon(rect(r.x, r.center().y - 7., 14., 14.), icon, c);
    s.text(rect(r.x + 20., r.y, r.w - 20., r.h), title, 13., 0.30, c);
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
const MAX_HEIGHT: f64 = 602.;
const EDGE: f64 = 14.;
const BAR_BOTTOM: f64 = 59.;
const TOP: f64 = BAR_BOTTOM + 8.;
const BOTTOM: f64 = 56.;
pub(super) const ROW: f64 = 64.;
const SECTION: f64 = 30.;
const GROUP_GAP: f64 = 8.;
const PAD: f64 = 4.;
const EMPTY: f64 = SECTION + 2. * PAD + ROW;

/// A cumulative bottom offset supports binary search while keeping the
/// summaries in the original snapshot. There is no view per history item.
struct Record {
    index: usize,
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
    if !item.image && preview_lines(&item.content).nth(1).is_some() {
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
            nr(rect(56., h - 49., HISTORY_WIDTH - 214., 23.)),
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
            missing: vec![],
            rows: Default::default(),
            hide_images: None,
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
        self.hide_images = None;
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
            let header = rect(EDGE + 8., y + 2., w - 2. * (EDGE + 8.), SECTION);
            if header.clip(list).h > 0. {
                section(
                    &mut s,
                    palette,
                    header,
                    &format!("{title}  ·  {}", group.len()),
                    icon,
                );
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
            palette.surface(&mut s, card, 19.);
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
                rows.draw(&mut s, row, i, &snap.history[record.index]);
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
        self.footer(&mut s, p, notice, palette, w);
        self.win.set_panel(s, palette.theme.solid);
    }
    fn filter(&mut self, p: &Prefs, snap: &Snapshot) {
        let hide_images = p.hide && p.enabled && snap.library_error.is_none();
        if self.hide_images != Some(hide_images) {
            self.rows.iter_mut().for_each(Vec::clear);
            let q = ns(&self.query);
            for (index, i) in snap.history.iter().enumerate() {
                if hide_images && i.image {
                    continue;
                }
                if !self.query.is_empty()
                    && !ns(&i.content).localizedCaseInsensitiveContainsString(&q)
                {
                    continue;
                }
                let group = &mut self.rows[(!i.pinned) as usize];
                group.push(Record {
                    index,
                    end: rows_height(group) + record_height(i),
                });
            }
            self.hide_images = Some(hide_images);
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
        let bar = rect(EDGE, h - BAR_BOTTOM, w - 132., 44.);
        palette.surface(s, bar, 22.);
        s.icon(
            rect(bar.x + 15., bar.y + 13., 18., 18.),
            "magnifyingglass",
            palette.secondary,
        );
        let search_label = p.l("搜索剪贴板", "Search clipboard");
        let style = (p.en, palette.theme.contrast, palette.theme.dark);
        if self.search_style != Some(style) {
            search_appearance(&self.search, search_label, palette);
            self.search_style = Some(style);
        }
        s.hit(bar, Cmd::FocusSearch, search_label);
        if !self.query.is_empty() {
            let clear = rect(bar.right() - 35., bar.y + 8., 28., 28.);
            s.oval(clear.inset(5.), palette.secondary.a(0.15), 0.);
            s.icon(clear.inset(9.), "xmark", palette.secondary);
            s.hit(clear, Cmd::ClearSearch, p.l("清除搜索", "Clear search"));
        }
        for (offset, icon, active, cmd, title) in [
            (
                110.,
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
                58.,
                "slider.horizontal.3",
                false,
                Cmd::Settings,
                p.l("设置", "Settings"),
            ),
        ] {
            let r = rect(w - offset, bar.y, 44., 44.);
            if active {
                s.oval(r, BLUE, 0.);
            } else {
                palette.button(s, r, hovered(&self.win, r));
            }
            s.icon(
                r.inset(12.5),
                icon,
                if active { WHITE } else { palette.ink },
            );
            s.hit(r, cmd, title);
        }
    }
    fn empty(&self, s: &mut Scene, p: &Prefs, palette: Palette, w: f64, list: Rect) {
        let blank = self.query.is_empty();
        let c = list.center();
        palette.symbol(
            s,
            rect(0., 0., 35., 35.).at(pt(c.x, c.y + 29.)),
            if blank {
                "doc.on.clipboard"
            } else {
                "magnifyingglass"
            },
            BLUE,
        );
        s.center(
            rect(22., c.y - 18., w - 44., 24.),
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
            rect(22., c.y - 43., w - 44., 22.),
            if blank {
                p.l(
                    "复制文字或图片后，记录就会出现在这里",
                    "Copy some text or an image to get started",
                )
            } else {
                p.l("试试其他关键词", "Try a different keyword")
            },
            13.,
            0.12,
            palette.secondary,
        );
    }
    fn footer(&self, s: &mut Scene, p: &Prefs, notice: &str, palette: Palette, w: f64) {
        let clear = rect(EDGE, 11., 34., 34.);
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
            let button = rect(w - EDGE - 148., 11., 148., 34.);
            let title = p.l("启用自动粘贴", "Enable auto-paste");
            s.fill(
                button,
                17.,
                if hovered(&self.win, button) {
                    Color(0x004da8, 1.)
                } else {
                    Color(0x0064d5, 1.)
                },
            );
            s.center(button, title, 13., 0.30, WHITE);
            s.hit(button, Cmd::AutoPaste, title);
            let help = if notice.is_empty() {
                p.l("需要辅助功能权限", "Accessibility required")
            } else {
                notice
            };
            s.text(
                rect(left, 11., button.x - left - 10., 34.),
                help,
                12.5,
                0.17,
                palette.secondary,
            );
        } else if notice.is_empty() {
            let key = p.bindings[0].label();
            let width = (draw::text_width(&key, 13., 0.25) + 22.).clamp(62., 116.);
            let chip = rect(w - EDGE - width, 15., width, 26.);
            s.fill(chip, 9., palette.card);
            s.center(chip, key, 13., 0.25, palette.secondary);
            s.text(
                rect(left, 11., chip.x - left - 10., 34.),
                p.l("单击粘贴到光标处", "Click to paste at cursor"),
                12.5,
                0.16,
                palette.secondary,
            );
        } else {
            s.text(
                rect(left, 11., w - left - EDGE, 34.),
                notice,
                12.5,
                0.20,
                palette.secondary,
            );
        }
    }
}

struct RecordRows<'a> {
    palette: Palette,
    viewport: Rect,
    mouse: Option<Point>,
    p: &'a Prefs,
    thumbs: &'a Thumbs,
    missing: &'a mut Vec<String>,
}
impl RecordRows<'_> {
    fn draw(&mut self, s: &mut Scene, row: Rect, i: usize, entry: &pastes::history::Summary) {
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
        if hover {
            s.fill(
                rect(row.x, row.y + 1., row.w, row.h - 2.),
                15.,
                palette.hover,
            );
        }
        let link = !entry.image
            && (entry.content.starts_with("https://") || entry.content.starts_with("http://"));
        let (kind, glyph, tint) = if entry.image {
            (p.l("图片", "Image"), "photo", draw::TEAL)
        } else if link {
            (p.l("链接", "Link"), "link", BLUE)
        } else if entry.rich {
            (p.l("富文本", "Rich text"), "textformat", draw::INDIGO)
        } else {
            (p.l("文本", "Text"), "doc.text", BLUE)
        };
        let mut lines = preview_lines(&entry.content);
        let title = if entry.image {
            kind
        } else {
            lines.next().unwrap_or(kind)
        };
        let detail = if entry.image { None } else { lines.next() };
        let preview = title.chars().take(340).collect::<String>();
        let tip = if !entry.image {
            entry.content.chars().take(100).collect::<String>()
        } else {
            kind.to_owned()
        };
        if actionable {
            s.hit(
                hit,
                Cmd::Paste(entry.id.clone()),
                format!("{} · {}", p.l("粘贴到原输入框", "Paste at cursor"), tip),
            );
        }
        let badge = rect(row.x + 10., row.center().y - 19., 38., 38.);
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
            palette.symbol(s, badge, glyph, tint);
        }
        let x = row.x + 60.;
        let width = row.w - 136.;
        let time = NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
            &NSDate::dateWithTimeIntervalSince1970(entry.timestamp),
            NSDateFormatterStyle::NoStyle,
            NSDateFormatterStyle::ShortStyle,
        );
        let meta = if entry.image {
            time.to_string()
        } else {
            format!("{kind}  ·  {time}")
        };
        s.text(
            rect(x, row.top() - 32., width, 22.),
            preview,
            15.,
            0.26,
            palette.ink,
        );
        if let Some(text) = detail {
            s.text(
                rect(x, row.y + 30., width, 20.),
                text.chars().take(340).collect::<String>(),
                13.5,
                0.08,
                palette.secondary,
            );
        }
        s.text(
            rect(x, row.y + 10., width, 20.),
            meta,
            12.5,
            0.12,
            palette.secondary,
        );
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
                p.l("删除", "Delete"),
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
            } else if hot || selected {
                palette.accent
            } else {
                palette.action
            };
            if hot {
                s.oval(r, color.a(0.14), 0.);
            }
            s.icon(r.inset(if delete { 9. } else { 7. }), name, color);
            s.hit(area, cmd, tip);
        }
    }
}
mod settings;
pub use settings::Settings;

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
                end: (i + 1) as f64 * ROW,
            })
            .collect();
        let short = fitted_frame(old, available, content_height(&[vec![], rows]));
        assert_eq!(short.h, 417.);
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
        groups[0].push(Record { index: 3, end: ROW });
        let first = content_height(&groups);
        assert_eq!(first, SECTION + 2. * PAD + ROW);
        groups[1].push(Record {
            index: 0,
            end: ROW + 19.,
        });
        groups[1].push(Record {
            index: 2,
            end: ROW * 2. + 19.,
        });
        assert_eq!(content_height(&groups), first * 2. + ROW + 19. + GROUP_GAP);
    }
}
