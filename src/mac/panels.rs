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
}
fn base(s: &mut Scene, r: Rect, t: Theme) {
    let bg = if ui::reduce_transparency() {
        t.bg.a(1.)
    } else {
        t.bg
    };
    s.tile(r.inset(0.6), 25., bg, t.line, 1.);
    s.line(
        &[pt(26., r.h - 1.), pt(r.w - 26., r.h - 1.)],
        WHITE.a(0.35),
        0.8,
    );
}
fn circle(s: &mut Scene, r: Rect, icon: &'static str, c: Color) {
    s.shadow(BLACK.a(0.13), 6., -2.);
    s.oval(r, WHITE.a(0.92), 0.);
    s.pop();
    s.oval(r, WHITE.a(0.92), 1.);
    s.icon(r.inset(r.w * 0.22), icon, c)
}
fn title(s: &mut Scene, t: Theme, r: Rect, icon: &'static str, text: &str, sub: &str) {
    let y = r.h - 60.;
    circle(s, rect(20., y, 40., 40.), icon, BLUE);
    s.text(rect(73., y + 17., 300., 26.), text, 20., 0.50, t.ink);
    s.text(rect(74., y - 2., 300., 20.), sub, 12., 0.18, t.sub);
}
fn round_button(
    s: &mut Scene,
    t: Theme,
    r: Rect,
    icon: &'static str,
    active: bool,
    cmd: Cmd,
    tip: &str,
) {
    s.tile(
        r,
        r.h / 2.,
        if active { BLUE.a(0.18) } else { t.card },
        t.line,
        0.8,
    );
    s.icon(
        r.inset(r.w * 0.26),
        icon,
        if active { t.accent } else { t.sub },
    );
    s.hit(r, cmd, tip)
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
            t.sub.a(0.45),
        )
    }
}
impl HistoryPanel {
    pub fn new() -> Self {
        let h = 540_f64
            .min(ui::active_screen().visibleFrame().size.height - 30.)
            .max(300.);
        let win = Window::new(Id::History, rect(0., 0., 520., h));
        let search = NSTextField::initWithFrame(
            NSTextField::alloc(mt()),
            nr(rect(48., h - 103., 420., 23.)),
        );
        search.setEditable(true);
        search.setSelectable(true);
        search.setBezeled(false);
        search.setDrawsBackground(false);
        search.setBordered(false);
        search.setFocusRingType(NSFocusRingType::None);
        search.setFont(Some(&NSFont::systemFontOfSize(15.)));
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
        let t = Theme::current();
        let mut s = Scene::default();
        let bounds = self.win.bounds();
        let w = bounds.w;
        let h = bounds.h;
        base(&mut s, bounds, t);
        title(
            &mut s,
            t,
            bounds,
            "doc.on.clipboard.fill",
            "Pastes",
            p.l("剪贴板历史", "Clipboard history"),
        );
        if p.dev {
            s.tile(
                rect(186., h - 49., 44., 20.),
                10.,
                GOLD.a(0.12),
                GOLD.a(0.5),
                0.6,
            );
            s.center(
                rect(186., h - 49., 44., 20.),
                "DEV",
                10.,
                0.45,
                Color(0xf38e0b, 1.),
            )
        }
        round_button(
            &mut s,
            t,
            rect(w - 91., h - 52., 31., 31.),
            if self.pinned { "pin.fill" } else { "pin" },
            self.pinned,
            Cmd::KeepPanel,
            p.l("固定历史面板", "Keep panel open"),
        );
        round_button(
            &mut s,
            t,
            rect(w - 48., h - 52., 31., 31.),
            "slider.horizontal.3",
            false,
            Cmd::Settings,
            p.l("设置", "Settings"),
        );
        s.tile(rect(17., h - 112., w - 34., 40.), 20., t.card, t.line, 1.);
        s.icon(rect(29., h - 100., 15., 16.), "magnifyingglass", t.sub);
        self.search.setPlaceholderString(Some(&ns(
            p.l("搜索剪贴板历史…", "Search clipboard history…")
        )));
        self.search.setTextColor(Some(&t.ink.native()));
        if !self.query.is_empty() {
            let r = rect(w - 48., h - 104., 24., 24.);
            s.icon(r.inset(4.), "xmark.circle.fill", t.sub);
            s.hit(r, Cmd::ClearSearch, p.l("清除搜索", "Clear search"));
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
        let list = rect(6., 57., w - 12., h - 177.);
        let full =
            records.iter().filter(|r| !r.is_empty()).count() as f64 * 35. + count as f64 * 80.;
        self.maximum = (full - list.h).max(0.);
        self.scroll = self.scroll.clamp(0., self.maximum);
        let mut y = list.top() + self.scroll;
        let mouse = self.win.local();
        s.clip(list, 0.);
        for (section, group) in records.iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let pinned = section == 0;
            let heading = if pinned {
                p.l("已固定", "Pinned")
            } else {
                p.l("最近", "Recent")
            };
            y -= 35.;
            s.text(
                rect(24., y, 180., 35.),
                format!("{heading}   {}", group.len()),
                12.,
                0.36,
                t.sub,
            );
            let skip = (((y - list.top()) / 80.).max(0.) as usize).min(group.len());
            y -= 80. * skip as f64;
            let remaining = group.len() - skip;
            let visible = ((list.h / 80.).ceil() as usize + 2).min(remaining);
            for &index in &group[skip..skip + visible] {
                let i = &snap.history[index];
                y -= 80.;
                let row = rect(15., y + 5., w - 30., 73.);
                let clip = row.clip(list);
                if clip.h <= 0. {
                    continue;
                }
                let hover = self.win.visible() && clip.contains(mouse);
                let color = if hover {
                    BLUE.a(0.15)
                } else if pinned {
                    BLUE.a(0.08)
                } else {
                    t.card
                };
                s.tile(
                    row,
                    21.,
                    color,
                    if hover { t.accent.a(0.5) } else { t.line },
                    0.8,
                );
                s.hit(
                    clip,
                    Cmd::Paste(i.id.clone()),
                    format!(
                        "{} · {}",
                        p.l("粘贴到原输入框", "Paste at cursor"),
                        if i.image {
                            p.l("图片", "Image").to_owned()
                        } else {
                            i.content.chars().take(80).collect()
                        }
                    ),
                );
                let badge = rect(28., row.y + 15., 43., 43.);
                if i.image
                    && let Some(im) = thumbs.get(&i.id)
                {
                    let z = im.size();
                    s.image(badge.fit(pt(z.width, z.height), true), im, 6.);
                } else {
                    if i.image {
                        self.missing.push(i.id.clone())
                    }
                    circle(
                        &mut s,
                        badge,
                        if i.image {
                            "photo.fill"
                        } else if i.rich {
                            "doc.richtext.fill"
                        } else {
                            "doc.text.fill"
                        },
                        BLUE,
                    )
                }
                let head = if i.image {
                    p.l("图片", "Image")
                } else if i.rich {
                    p.l("富文本", "Rich text")
                } else {
                    p.l("文本", "Text")
                };
                let text = if i.image {
                    head.to_string()
                } else {
                    i.content.chars().take(340).collect()
                };
                let mut lines = text.lines().filter(|x| !x.trim().is_empty());
                let first = lines.next().unwrap_or("");
                let second = lines.next();
                let tw = w - 193.;
                s.text(
                    rect(
                        83.,
                        row.y + if second.is_some() { 45. } else { 35. },
                        tw,
                        21.,
                    ),
                    first,
                    14.,
                    0.29,
                    t.ink,
                );
                if let Some(second) = second {
                    s.text(rect(83., row.y + 26., tw, 20.), second, 13.5, 0.15, t.ink)
                }
                let time = NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
                    &NSDate::dateWithTimeIntervalSince1970(i.timestamp),
                    NSDateFormatterStyle::NoStyle,
                    NSDateFormatterStyle::ShortStyle,
                );
                s.text(
                    rect(
                        83.,
                        row.y + if second.is_some() { 6. } else { 13. },
                        tw,
                        18.,
                    ),
                    format!("{head}   ·   {time}"),
                    11.5,
                    0.05,
                    t.sub,
                );
                for (index, icon, cmd, tip) in [
                    (
                        0,
                        if pinned { "pin.slash" } else { "pin" },
                        Cmd::PinHistory(i.id.clone()),
                        if pinned {
                            p.l("取消固定", "Unpin")
                        } else {
                            p.l("固定", "Pin")
                        },
                    ),
                    (
                        1,
                        "xmark",
                        Cmd::DeleteHistory(i.id.clone()),
                        p.l("删除", "Delete"),
                    ),
                ] {
                    let r = rect(w - 96. + 37. * index as f64, row.center().y - 15., 30., 30.);
                    round_button(&mut s, t, r, icon, pinned && index == 0, cmd, tip);
                    s.hits.last_mut().unwrap().0 = r.clip(list);
                }
            }
            y -= 80. * (remaining - visible) as f64;
        }
        if count == 0 {
            let y = list.center().y;
            s.icon(
                rect(w / 2. - 26., y + 14., 52., 52.),
                if self.query.is_empty() {
                    "doc.on.clipboard"
                } else {
                    "magnifyingglass"
                },
                t.accent,
            );
            s.center(
                rect(30., y - 30., w - 60., 28.),
                if self.query.is_empty() {
                    p.l("暂无剪贴板历史", "No clipboard history")
                } else {
                    p.l("没有匹配的记录", "No results")
                },
                18.,
                0.36,
                t.ink,
            );
            s.center(
                rect(30., y - 58., w - 60., 22.),
                if self.query.is_empty() {
                    p.l(
                        "复制文字或图片后，记录就会出现在这里",
                        "Copy some text or an image to get started",
                    )
                } else {
                    p.l("试试其他关键词", "Try a different keyword")
                },
                13.,
                0.05,
                t.sub,
            );
        }
        s.pop();
        scrollbar(&mut s, list, self.maximum, self.scroll, t);
        s.tile(rect(14., 12., w - 28., 40.), 19., t.card, t.line, 0.9);
        s.text(
            rect(26., 12., 84., 40.),
            format!("{} {}", count, p.l("项", "items")),
            12.,
            0.22,
            t.sub,
        );
        round_button(
            &mut s,
            t,
            rect(99., 18., 28., 28.),
            "trash",
            false,
            Cmd::Clear,
            p.l("清除未固定记录", "Clear unpinned history"),
        );
        if self.needs_paste_access {
            let button = rect(w - 174., 17., 152., 30.);
            let label = p.l("启用自动粘贴", "Enable auto-paste");
            s.tile(button, 15., BLUE.a(0.13), BLUE.a(0.25), 0.8);
            s.center(button, label, 12.5, 0.34, t.accent);
            s.hit(button, Cmd::AutoPaste, label);
            s.right(
                rect(134., 12., w - 320., 40.),
                if notice.is_empty() {
                    p.l("需要辅助功能权限", "Accessibility required")
                } else {
                    notice
                },
                12.,
                0.2,
                t.sub,
            );
        } else if notice.is_empty() {
            s.right(
                rect(142., 12., w - 171., 40.),
                format!(
                    "{}     {}",
                    p.l("单击粘贴到光标处", "Click to paste at cursor"),
                    p.bindings[0].label()
                ),
                12.,
                0.2,
                t.sub,
            )
        } else {
            s.right(rect(136., 12., w - 163., 40.), notice, 12., 0.24, t.accent)
        }
        self.win.view.set(s)
    }
}
pub struct Settings {
    pub win: Window,
    pub scroll: f64,
    pub maximum: f64,
    pub recording: Option<usize>,
    pub access: access::Status,
}
impl Settings {
    pub fn new() -> Self {
        let f = rr(ui::active_screen().visibleFrame());
        let r = rect(0., 0., 536., (f.h - 48.).clamp(380., 758.)).at(f.center());
        Self {
            win: Window::new(Id::Settings, r),
            scroll: 0.,
            maximum: 0.,
            recording: None,
            access: access::Status::default(),
        }
    }
    pub fn refresh_permissions(&mut self, p: &Prefs) {
        self.access = access::Status::read(p.isolated);
    }
    pub fn render(&mut self, p: &Prefs, updater: Option<&system::Updater>, notice: &str) {
        let mut s = Scene::default();
        let t = Theme::current();
        let frame = self.win.bounds();
        let h = frame.h;
        let w = frame.w;
        base(&mut s, frame, t);
        title(
            &mut s,
            t,
            frame,
            "slider.horizontal.3",
            p.l("设置", "Settings"),
            p.display_name(),
        );
        s.tile(rect(w - 169., h - 54., 100., 28.), 14., t.card, t.line, 0.8);
        s.center(
            rect(w - 169., h - 54., 100., 28.),
            format!("{} {}", p.l("版本", "Version"), env!("CARGO_PKG_VERSION")),
            12.,
            0.2,
            t.sub,
        );
        round_button(
            &mut s,
            t,
            rect(w - 55., h - 55., 30., 30.),
            "xmark",
            false,
            Cmd::Close,
            p.l("关闭", "Close"),
        );
        let list = rect(8., 12., w - 16., h - 91.);
        let content = [222., 276., 438., 268., 164.].iter().sum::<f64>() + 4. * 14. + 16.;
        self.maximum = (content - list.h).max(0.);
        self.scroll = self.scroll.clamp(0., self.maximum);
        s.clip(list, 0.);
        let mut top = list.top() + self.scroll;
        let group =
            |s: &mut Scene, top: f64, height: f64, icon: &'static str, name: &str, c: Color| {
                s.tile(
                    rect(18., top - height, w - 36., height),
                    23.,
                    t.card,
                    t.line,
                    0.9,
                );
                circle(s, rect(34., top - 47., 30., 30.), icon, c);
                s.text(rect(76., top - 47., w - 122., 30.), name, 15., 0.43, t.ink);
            };
        let row = |s: &mut Scene,
                   y: f64,
                   name: &str,
                   sub: &str,
                   cmd: Cmd,
                   value: &str,
                   flag: Option<bool>| {
            let r = rect(30., y - 52., w - 60., 51.);
            let hover = self.win.visible() && r.contains(self.win.local());
            if hover {
                s.fill(r, 12., BLUE.a(0.07))
            }
            s.text(
                rect(
                    37.,
                    y - if sub.is_empty() { 36. } else { 25. },
                    w - 213.,
                    21.,
                ),
                name,
                13.7,
                0.18,
                t.ink,
            );
            if !sub.is_empty() {
                s.text(rect(37., y - 44., w - 210., 18.), sub, 11.5, 0., t.sub)
            }
            if let Some(on) = flag {
                let b = rect(w - 81., y - 37., 41., 23.);
                s.fill(b, 11.5, if on { BLUE } else { t.sub.a(0.32) });
                s.shadow(BLACK.a(0.25), 2., -1.);
                s.oval(
                    rect(b.x + if on { 20. } else { 2. }, b.y + 2., 19., 19.),
                    WHITE,
                    0.,
                );
                s.pop();
            } else {
                let b = rect(w - 160., y - 40., 122., 30.);
                let focus = matches!(cmd,Cmd::Record(n) if self.recording==Some(n));
                s.tile(b, 15., if focus { BLUE } else { t.card }, t.line, 0.7);
                s.center(b, value, 12.5, 0.27, if focus { WHITE } else { t.accent });
            }
            let hit = r.clip(list);
            if hit.h > 0. {
                let current = match flag {
                    Some(true) => p.l("已开启", "On"),
                    Some(false) => p.l("已关闭", "Off"),
                    None => value,
                };
                s.hit(hit, cmd, format!("{name} · {current}"))
            }
        };
        group(
            &mut s,
            top,
            222.,
            "gearshape.fill",
            p.l("通用", "General"),
            BLUE,
        );
        row(
            &mut s,
            top - 55.,
            p.l("历史记录上限", "History limit"),
            p.l("0 表示不限制数量", "0 means unlimited"),
            Cmd::SetHistory,
            &format!("{} {}", p.history, p.l("条", "items")),
            None,
        );
        row(
            &mut s,
            top - 108.,
            p.l("语言", "Language"),
            "",
            Cmd::Language,
            p.l("简体中文  ⌄", "English  ⌄"),
            None,
        );
        let (login, pending) = if p.isolated {
            (false, false)
        } else {
            system::login_status()
        };
        row(
            &mut s,
            top - 161.,
            p.l("登录时启动", "Launch at login"),
            if pending {
                p.l("需要在系统设置中批准", "Approval needed in System Settings")
            } else {
                ""
            },
            Cmd::Login,
            "",
            Some(login || pending),
        );
        top -= 236.;
        group(
            &mut s,
            top,
            276.,
            "viewfinder",
            p.l("截图与自动粘贴", "Screenshots & paste"),
            Color(0xc143ef, 1.),
        );
        row(
            &mut s,
            top - 54.,
            p.l("框选截图", "Take a screenshot"),
            p.l(
                "空格全屏，回车复制并挂上，Esc 取消",
                "Space selects a screen. Esc cancels.",
            ),
            Cmd::Shot,
            p.l("开始截图", "Capture"),
            None,
        );
        row(
            &mut s,
            top - 107.,
            p.l("自动粘贴权限", "Automatic paste"),
            p.l(
                "辅助功能 · 单击历史记录，粘贴到原光标处",
                "Accessibility · Click a result to paste at cursor",
            ),
            Cmd::AutoPaste,
            if self.access.paste {
                p.l("已允许", "Allowed")
            } else {
                p.l("请求授权", "Allow…")
            },
            None,
        );
        row(
            &mut s,
            top - 160.,
            p.l("截图权限", "Screen capture"),
            p.l(
                "录屏与系统录音 · 更改后请重新打开应用",
                "Screen recording · Reopen after changes",
            ),
            Cmd::CapturePermission,
            if self.access.capture {
                p.l("已允许", "Allowed")
            } else {
                p.l("请求授权", "Allow…")
            },
            None,
        );
        row(
            &mut s,
            top - 213.,
            p.l("当前运行的应用", "Running application"),
            &format!("{}.app", p.display_name()),
            Cmd::RevealApp,
            p.l("在访达中显示", "Show in Finder"),
            None,
        );
        top -= 290.;
        group(
            &mut s,
            top,
            438.,
            "photo.stack.fill",
            p.l("顶部图片架", "Capture shelf"),
            BLUE,
        );
        let mut y = top - 54.;
        for (name, key, on) in [
            (
                p.l("启用顶部截图架", "Enable capture shelf"),
                system::ENABLED,
                p.enabled,
            ),
            (
                p.l("收集复制的图片", "Collect copied images"),
                system::COPIED,
                p.copied,
            ),
            (
                p.l("在剪贴板列表中隐藏图片", "Hide images in history"),
                system::HIDE,
                p.hide,
            ),
            (
                p.l("监听系统截图目录", "Watch system screenshot folder"),
                system::WATCH,
                p.watch,
            ),
            (
                p.l("自适应当前屏幕宽度", "Fit current screen width"),
                system::ADAPT,
                p.adaptive,
            ),
        ] {
            row(&mut s, y, name, "", Cmd::Toggle(key), "", Some(on));
            y -= 48.;
        }
        row(
            &mut s,
            y,
            p.l("图片架最多保留", "Retention limit"),
            p.l(
                "指定数量时固定项不占名额",
                "Custom limits exclude pinned items",
            ),
            Cmd::SetShelf,
            &if p.adaptive {
                p.l("自适应", "Fit screen").to_owned()
            } else {
                format!("{} {}", p.shelf, p.l("项", "items"))
            },
            None,
        );
        for (i, (cmd, title)) in [
            (Cmd::Shelf, p.l("显示图片架", "Show shelf")),
            (Cmd::Import, p.l("导入文件…", "Import files…")),
            (Cmd::Purge, p.l("清理已移除文件…", "Purge removed…")),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(36. + i as f64 * 157., top - 405., 147., 35.);
            s.tile(r, 16., t.card, t.line, 0.7);
            s.center(r, title, 12.5, 0.25, if i == 2 { RED } else { t.accent });
            if r.clip(list).h > 0. {
                s.hit(r.clip(list), cmd, title)
            }
        }
        top -= 452.;
        group(
            &mut s,
            top,
            268.,
            "keyboard.fill",
            p.l("全局快捷键", "Global shortcuts"),
            Color(0x5953dd, 1.),
        );
        for (i, name) in [
            p.l("剪贴板历史", "Clipboard history"),
            p.l("顶部图片架", "Capture shelf"),
            p.l("框选截图", "Screenshot"),
        ]
        .into_iter()
        .enumerate()
        {
            let text = if self.recording == Some(i) {
                p.l("请按快捷键…", "Press keys…").to_owned()
            } else {
                p.bindings[i].label()
            };
            row(
                &mut s,
                top - 52. - i as f64 * 50.,
                name,
                "",
                Cmd::Record(i),
                &text,
                None,
            )
        }
        row(
            &mut s,
            top - 201.,
            p.l("恢复默认快捷键", "Default shortcuts"),
            p.l(
                "支持组合键或 F1–F20，Esc 取消录入",
                "Use modifiers or F1–F20. Esc cancels.",
            ),
            Cmd::ResetKeys,
            p.l("恢复默认", "Reset"),
            None,
        );
        top -= 282.;
        group(
            &mut s,
            top,
            164.,
            "arrow.triangle.2.circlepath",
            p.l("软件更新", "Software update"),
            Color(0x22996a, 1.),
        );
        row(
            &mut s,
            top - 50.,
            p.l("自动检查更新", "Automatically check for updates"),
            if p.dev {
                p.l(
                    "开发版不访问正式更新源",
                    "Updates are disabled in development builds",
                )
            } else {
                ""
            },
            Cmd::AutoUpdate,
            "",
            Some(updater.is_some_and(|u| u.auto())),
        );
        row(
            &mut s,
            top - 100.,
            "Pastes",
            p.l(
                "本机保存 · 开源软件 · MIT 许可",
                "Local storage · Open source · MIT",
            ),
            Cmd::Update,
            if p.dev {
                p.l("项目主页", "Project page")
            } else {
                p.l("检查更新…", "Check now…")
            },
            None,
        );
        s.pop();
        scrollbar(&mut s, list, self.maximum, self.scroll, t);
        if !notice.is_empty() {
            s.fill(rect(27., 17., w - 54., 40.), 18., Color(0x1a2538, 0.96));
            s.center(rect(37., 17., w - 74., 40.), notice, 12., 0.25, WHITE)
        }
        self.win.view.set(s);
    }
}
