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
    rows: [Vec<usize>; 2],
    hide_images: Option<bool>,
    search_style: Option<(bool, bool)>,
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
fn section(s: &mut Scene, t: Theme, r: Rect, text: &str, icon: &'static str) {
    let w = draw::text_width(text, 12.5, 0.34);
    let cap = rect(r.x, r.center().y - 13., (w + 43.).min(r.w), 26.);
    s.capsule(cap, t.badge());
    s.icon(rect(cap.x + 10., cap.y + 6., 14., 14.), icon, WHITE);
    s.text(
        rect(cap.x + 30., cap.y, cap.w - 40., cap.h),
        text,
        12.5,
        0.34,
        WHITE,
    );
}
fn search_appearance(field: &NSTextField, text: &str, t: Theme) {
    field.setTextColor(Some(&WHITE.native()));
    field.setAccessibilityLabel(Some(&ns(text)));
    let font = NSFont::systemFontOfSize_weight(15., 0.23);
    let color = t.secondary.native();
    // Only the placeholder receives custom attributes. Keep the native editor
    // for marked text, keyboard navigation and text selection.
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
const HISTORY_WIDTH: f64 = 458.;
const ROW: f64 = 80.;
const SECTION: f64 = 35.;
impl HistoryPanel {
    pub fn new() -> Self {
        let h = 602_f64
            .min(ui::active_screen().visibleFrame().size.height - 30.)
            .max(300.);
        let win = Window::new(Id::History, rect(0., 0., HISTORY_WIDTH, h));
        let search = NSTextField::initWithFrame(
            NSTextField::alloc(mt()),
            nr(rect(67., h - 53., HISTORY_WIDTH - 242., 23.)),
        );
        search.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinYMargin | NSAutoresizingMaskOptions::ViewWidthSizable,
        );
        search.setEditable(true);
        search.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        search.setSelectable(true);
        search.setBezeled(false);
        search.setDrawsBackground(false);
        search.setBordered(false);
        search.setFocusRingType(NSFocusRingType::None);
        search.setFont(Some(&NSFont::systemFontOfSize_weight(15., 0.23)));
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
        let mut s = Scene::default();
        let bounds = self.win.bounds();
        let w = bounds.w;
        let h = bounds.h;
        t.panel(&mut s, bounds);
        let top = h - 67.;
        let bar = rect(15., top, w - 152., 52.);
        s.capsule(bar, t.badge());
        s.disc(rect(24., top + 9., 34., 34.), "magnifyingglass", BLUE);
        let search_label = p.l("搜索剪贴板", "Search clipboard");
        let style = (p.en, t.contrast);
        if self.search_style != Some(style) {
            // Keep a native marked-text session intact on hovers and scrolling.
            search_appearance(&self.search, search_label, t);
            self.search_style = Some(style);
        }
        s.hit(bar, Cmd::FocusSearch, search_label);
        if !self.query.is_empty() {
            let r = rect(bar.right() - 38., top + 12., 28., 28.);
            s.disc(r.inset(5.), "xmark", Color(0x536477, 1.));
            s.hit(r, Cmd::ClearSearch, p.l("清除搜索", "Clear search"));
        }
        for (offset, icon, active, cmd, title) in [
            (
                128.,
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
                67.,
                "slider.horizontal.3",
                false,
                Cmd::Settings,
                p.l("设置", "Settings"),
            ),
        ] {
            let r = rect(w - offset, top, 52., 52.);
            if active {
                s.disc(r, icon, BLUE)
            } else {
                s.capsule(r, t.control(hovered(&self.win, r)));
                s.icon(r.inset(15.), icon, WHITE);
            }
            s.hit(r, cmd, title);
        }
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
                self.rows[(!i.pinned) as usize].push(index);
            }
            self.hide_images = Some(hide_images);
            self.first = self
                .rows
                .iter()
                .flatten()
                .next()
                .map(|&index| snap.history[index].id.clone());
        }
        let records = &self.rows;
        self.missing.clear();
        let count: usize = records.iter().map(Vec::len).sum();
        let list = rect(5., 60., w - 10., h - 132.);
        let full =
            records.iter().filter(|g| !g.is_empty()).count() as f64 * SECTION + count as f64 * ROW;
        self.maximum = (full - list.h).max(0.);
        self.scroll = self.scroll.clamp(0., self.maximum);
        let mut y = list.top() + self.scroll;
        let mouse = self.win.local();
        let visible = self.win.visible();
        s.clip(list, 0.);
        for (section_index, group) in records.iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let pinned = section_index == 0;
            let (heading, icon) = if pinned {
                (p.l("已固定", "Pinned"), "pin.fill")
            } else {
                (p.l("最近复制", "Recent"), "clock")
            };
            y -= SECTION;
            let header = rect(16., y + 1., w - 32., SECTION);
            if header.clip(list).h > 0. {
                section(
                    &mut s,
                    t,
                    header,
                    &format!("{heading}  ·  {}", group.len()),
                    icon,
                );
            }
            let skip = (((y - list.top()) / ROW).max(0.) as usize).min(group.len());
            y -= ROW * skip as f64;
            let remaining = group.len() - skip;
            let shown = ((list.h / ROW).ceil() as usize + 2).min(remaining);
            for &index in &group[skip..skip + shown] {
                let i = &snap.history[index];
                y -= ROW;
                let row = rect(15., y + 8., w - 30., 72.);
                let hit = row.clip(list);
                if hit.h <= 0. {
                    continue;
                }
                let hover = visible && hit.contains(mouse);
                s.capsule(row, t.control(hover));
                if hover {
                    s.border(row.inset(1.), 35., WHITE.a(0.66), 1.);
                }
                let link = !i.image
                    && (i.content.starts_with("https://") || i.content.starts_with("http://"));
                let (kind, glyph, tint) = if i.image {
                    (p.l("图片", "Image"), "photo", draw::TEAL)
                } else if link {
                    (p.l("链接", "Link"), "link", BLUE)
                } else if i.rich {
                    (p.l("富文本", "Rich text"), "textformat", draw::INDIGO)
                } else {
                    (p.l("文本", "Text"), "doc.text", BLUE)
                };
                let text = if i.image {
                    kind.to_owned()
                } else {
                    i.content.chars().take(340).collect()
                };
                s.hit(
                    hit,
                    Cmd::Paste(i.id.clone()),
                    format!(
                        "{} · {}",
                        p.l("粘贴到原输入框", "Paste at cursor"),
                        text.chars().take(80).collect::<String>()
                    ),
                );
                let badge = rect(28., row.y + 13., 46., 46.);
                if i.image
                    && let Some(im) = thumbs.get(&i.id)
                {
                    let z = im.size();
                    s.fill(badge, 15., WHITE.a(0.18));
                    s.clip(badge, 15.);
                    // Center crop only the thumbnail. Pasting still uses the original bytes.
                    let scale = (badge.w / z.width.max(1.)).max(badge.h / z.height.max(1.));
                    let image = rect(0., 0., z.width * scale, z.height * scale).at(badge.center());
                    s.image(image, im, 0.);
                    s.pop();
                    s.border(badge, 15., WHITE.a(0.52), 0.75);
                } else {
                    if i.image {
                        self.missing.push(i.id.clone())
                    }
                    s.disc(badge, glyph, tint);
                }
                let mut lines = text.lines().map(str::trim).filter(|v| !v.is_empty());
                let first = lines.next().unwrap_or("");
                let second = lines.next();
                let tw = w - 193.;
                let x = 87.;
                let time = NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
                    &NSDate::dateWithTimeIntervalSince1970(i.timestamp),
                    NSDateFormatterStyle::NoStyle,
                    NSDateFormatterStyle::ShortStyle,
                );
                let meta = if i.image {
                    time.to_string()
                } else {
                    format!("{kind}  ·  {time}")
                };
                let two = second.is_some();
                s.text(
                    rect(x, row.y + if two { 43. } else { 34. }, tw, 21.),
                    first,
                    15.,
                    0.33,
                    WHITE,
                );
                if let Some(detail) = second {
                    s.text(
                        rect(x, row.y + 25., tw, 19.),
                        detail,
                        13.,
                        0.21,
                        t.secondary,
                    );
                }
                s.text(
                    rect(x, row.y + if two { 7. } else { 14. }, tw, 18.),
                    meta,
                    12.5,
                    0.22,
                    t.secondary,
                );
                for (offset, name, cmd, label) in [
                    (
                        96.,
                        if pinned { "pin.fill" } else { "pin" },
                        Cmd::PinHistory(i.id.clone()),
                        if pinned {
                            p.l("取消固定", "Unpin")
                        } else {
                            p.l("固定", "Pin")
                        },
                    ),
                    (
                        60.,
                        "xmark",
                        Cmd::DeleteHistory(i.id.clone()),
                        p.l("删除", "Delete"),
                    ),
                ] {
                    let r = rect(w - offset, row.center().y - 16., 32., 32.);
                    let area = r.clip(list);
                    if area.h <= 0. {
                        continue;
                    }
                    let hot = visible && area.contains(mouse);
                    let delete = matches!(cmd, Cmd::DeleteHistory(_));
                    let selected = !delete && pinned;
                    if hot || selected {
                        s.oval(r.inset(1.), WHITE, 0.);
                    } else if hover {
                        s.oval(r.inset(1.), BLACK.a(0.15), 0.);
                    }
                    let c = if hot && delete {
                        RED
                    } else if selected || hot {
                        BLUE
                    } else {
                        t.secondary
                    };
                    s.icon(r.inset(if delete { 9. } else { 7. }), name, c);
                    s.hit(area, cmd, label);
                }
            }
            y -= ROW * (remaining - shown) as f64;
        }
        if count == 0 {
            let blank = self.query.is_empty();
            let c = list.center();
            let card = rect(0., 0., (w - 72.).min(366.), 168_f64.min(list.h - 2.)).at(c);
            s.glass(card, 38., t.badge());
            if list.h > 124. {
                s.disc(
                    rect(0., 0., 58., 58.).at(pt(c.x, c.y + 36.)),
                    if blank {
                        "doc.on.clipboard"
                    } else {
                        "magnifyingglass"
                    },
                    BLUE,
                );
            }
            s.center(
                rect(25., c.y - 29., w - 50., 27.),
                if blank {
                    p.l("暂无剪贴板历史", "No clipboard history")
                } else {
                    p.l("没有匹配的记录", "No results")
                },
                18.,
                0.42,
                WHITE,
            );
            s.center(
                rect(25., c.y - 53., w - 50., 22.),
                if blank {
                    p.l(
                        "复制文字或图片后，记录就会出现在这里",
                        "Copy some text or an image to get started",
                    )
                } else {
                    p.l("试试其他关键词", "Try a different keyword")
                },
                13.,
                0.20,
                t.secondary,
            );
        }
        s.pop();
        scrollbar(&mut s, list, self.maximum, self.scroll, t);
        let clear = rect(16., 13., 36., 36.);
        s.capsule(clear, t.control(hovered(&self.win, clear)));
        s.icon(clear.inset(10.), "trash", WHITE);
        s.hit(
            clear,
            Cmd::Clear,
            p.l("清除未固定记录", "Clear unpinned history"),
        );
        let footer = rect(
            60.,
            13.,
            w - if self.needs_paste_access { 241. } else { 76. },
            36.,
        );
        s.capsule(footer, t.badge());
        let text = rect(footer.x + 15., footer.y, footer.w - 30., footer.h);
        if self.needs_paste_access {
            let r = rect(w - 173., 13., 157., 36.);
            let label = p.l("启用自动粘贴", "Enable auto-paste");
            s.capsule(
                r,
                if hovered(&self.win, r) {
                    Color(0x005dbf, 1.)
                } else {
                    t.primary()
                },
            );
            s.center(r, label, 13., 0.36, WHITE);
            s.hit(r, Cmd::AutoPaste, label);
            s.center(
                text,
                if notice.is_empty() {
                    p.l("需要辅助功能权限", "Accessibility required")
                } else {
                    notice
                },
                12.5,
                0.23,
                WHITE,
            );
        } else if notice.is_empty() {
            s.icon(
                rect(text.x, text.y + 10., 16., 16.),
                "cursorarrow.click",
                WHITE,
            );
            s.text(
                rect(text.x + 23., text.y, text.w - 147., text.h),
                p.l("单击粘贴到光标处", "Click to paste at cursor"),
                12.5,
                0.22,
                WHITE,
            );
            s.right(
                rect(text.right() - 124., text.y, 124., text.h),
                p.bindings[0].label(),
                14.,
                0.29,
                WHITE,
            );
        } else {
            s.center(text, notice, 12.5, 0.24, WHITE);
        }
        self.win.view.set(s)
    }
}
mod settings;
pub use settings::Settings;
