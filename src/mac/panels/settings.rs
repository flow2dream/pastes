//! All controls and their hit regions share the same scroll coordinates.
use super::*;

pub struct Settings {
    pub win: Window,
    pub scroll: f64,
    pub maximum: f64,
    pub recording: Option<usize>,
    pub access: access::Status,
}
const GAP: f64 = 10.;
const HEIGHT: f64 = 66.;
const EDGE: f64 = 17.;
const GROUP: f64 = 38.;
const ROW_HEIGHT: f64 = 48.;
struct Layout<'a> {
    s: &'a mut Scene,
    palette: Palette,
    list: Rect,
    mouse: Option<Point>,
    top: f64,
    p: &'a Prefs,
    grants: access::Status,
}
impl Layout<'_> {
    fn take(&mut self, height: f64) -> Rect {
        let r = rect(
            EDGE,
            self.top - height,
            self.list.w - 2. * (EDGE - self.list.x),
            height,
        );
        self.top -= height + GAP;
        r
    }
    fn hover(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|point| r.contains(point))
    }
    fn hit(&mut self, r: Rect, cmd: Cmd, text: impl Into<String>) {
        let hit = r.clip(self.list);
        if hit.h > 0. && hit.w > 0. {
            self.s.hit(hit, cmd, text)
        }
    }
    fn heading(&mut self, title: &str, icon: &'static str) {
        self.top -= GROUP;
        let r = rect(EDGE + 8., self.top + 2., self.list.w - 50., GROUP);
        if r.clip(self.list).h > 0. {
            section(self.s, self.palette, r, title, icon);
        }
    }
    fn control(
        &mut self,
        r: Rect,
        cmd: Cmd,
        icon: &'static str,
        title: &str,
        detail: &str,
        color: Color,
    ) {
        if r.clip(self.list).h <= 0. {
            return;
        }
        let t = self.palette;
        let allowed = match cmd {
            Cmd::AutoPaste => self.grants.paste,
            Cmd::CapturePermission => self.grants.capture,
            _ => false,
        };
        let hover = self.hover(r);
        t.button(self.s, r, hover);
        t.symbol(self.s, rect(r.x + 12., r.y + 13., 40., 40.), icon, color);
        let w = r.w - 96.;
        self.s
            .text(rect(r.x + 63., r.y + 32., w, 22.), title, 14.5, 0.29, t.ink);
        self.s.text(
            rect(r.x + 63., r.y + 13., w, 20.),
            detail,
            13.,
            0.22,
            t.secondary,
        );
        let mark = rect(r.right() - 32., r.center().y - 8., 16., 16.);
        if allowed {
            t.symbol(self.s, mark.inset(-3.), "checkmark", draw::TEAL);
        } else {
            self.s.icon(
                mark.inset(2.),
                if cmd == Cmd::Language {
                    "chevron.up.chevron.down"
                } else {
                    "chevron.right"
                },
                t.secondary,
            );
        }
        let help = match cmd {
            Cmd::AutoPaste => self.p.l(
                "辅助功能 · 单击记录粘贴到光标处",
                "Accessibility · Click a record to paste at the cursor",
            ),
            Cmd::CapturePermission => self.p.l(
                "录屏与系统录音 · 授权后重新打开应用",
                "Screen recording · Reopen the app after granting access",
            ),
            Cmd::SetHistory => self
                .p
                .l("填 0 表示不限数量", "Enter 0 for unlimited history"),
            _ => "",
        };
        let mut label = format!("{title} · {detail}");
        if !help.is_empty() {
            label.push_str(" · ");
            label.push_str(help);
        }
        self.hit(r, cmd, label);
    }
    fn access(&mut self) {
        let grants = self.grants;
        let p = self.p;
        let pair = self.take(HEIGHT * 2. + GAP);
        let col = (pair.w - GAP) / 2.;
        let state = |granted| {
            if granted {
                p.l("已允许", "Allowed")
            } else {
                p.l("请求授权", "Allow…")
            }
        };
        self.control(
            rect(pair.x, pair.y + HEIGHT + GAP, col, HEIGHT),
            Cmd::AutoPaste,
            "doc.on.clipboard",
            p.l("自动粘贴", "Auto-paste"),
            state(grants.paste),
            BLUE,
        );
        self.control(
            rect(pair.x, pair.y, col, HEIGHT),
            Cmd::CapturePermission,
            "display",
            p.l("截图权限", "Screen capture"),
            state(grants.capture),
            draw::INDIGO,
        );
        let shot = rect(pair.right() - col, pair.y, col, pair.h);
        if shot.clip(self.list).h > 0. {
            let active = self.hover(shot);
            self.s.gradient(
                shot,
                22.,
                if active {
                    Color(0x003ca3, 1.)
                } else {
                    Color(0x0752bf, 1.)
                },
                if active {
                    Color(0x0067c7, 1.)
                } else {
                    Color(0x0775dc, 1.)
                },
                55.,
            );
            self.s.border(shot.inset(0.5), 21.5, WHITE.a(0.35), 1.);
            let lens = rect(shot.x + 18., shot.top() - 65., 48., 48.);
            self.s.disc(lens, "viewfinder", BLUE);
            self.s
                .oval(rect(0., 0., 6., 6.).at(lens.center()), BLUE, 0.);
            self.s.icon(
                rect(shot.right() - 42., shot.top() - 39., 17., 17.),
                "arrow.up.right",
                WHITE,
            );
            let title = p.l("框选截图", "Take a screenshot");
            self.s.text(
                rect(shot.x + 22., shot.y + 39., shot.w - 38., 26.),
                title,
                17.,
                0.41,
                WHITE,
            );
            self.s.text(
                rect(shot.x + 22., shot.y + 16., shot.w - 38., 23.),
                p.bindings[2].label(),
                14.,
                0.22,
                WHITE,
            );
            self.hit(
                shot,
                Cmd::Shot,
                format!("{title} · {}", p.bindings[2].label()),
            );
        }
        let reveal = self.take(48.);
        if reveal.clip(self.list).h > 0. {
            let text = p.l("在访达中显示", "Show in Finder");
            let name = format!("{}.app", p.display_name());
            self.palette.button(self.s, reveal, self.hover(reveal));
            self.s.icon(
                rect(reveal.x + 18., reveal.y + 14., 20., 20.),
                "folder",
                self.palette.accent,
            );
            self.s.text(
                rect(reveal.x + 49., reveal.y, reveal.w - 205., reveal.h),
                &name,
                13.,
                0.24,
                self.palette.ink,
            );
            self.s.right(
                rect(reveal.right() - 151., reveal.y, 110., reveal.h),
                text,
                12.,
                0.22,
                self.palette.secondary,
            );
            self.s.icon(
                rect(reveal.right() - 30., reveal.y + 18., 12., 12.),
                "chevron.right",
                self.palette.secondary,
            );
            self.hit(reveal, Cmd::RevealApp, format!("{text} · {name}"));
        }
    }
    fn group(&mut self, rows: usize) -> Rect {
        let b = self.take(rows as f64 * ROW_HEIGHT + 12.);
        if b.clip(self.list).h > 0. {
            self.palette.surface(self.s, b, 20.);
        }
        b
    }
    fn row(
        &mut self,
        b: Rect,
        index: usize,
        icon: &'static str,
        title: &str,
        cmd: Cmd,
        accessory: Accessory<'_>,
    ) {
        let row = rect(
            b.x + 6.,
            b.top() - 6. - (index + 1) as f64 * ROW_HEIGHT,
            b.w - 12.,
            ROW_HEIGHT,
        );
        if row.clip(self.list).h <= 0. {
            return;
        }
        let cy = row.center().y;
        let t = self.palette;
        let p = self.p;
        if index > 0 {
            self.s.line(
                &[pt(row.x + 50., row.top()), pt(row.right() - 15., row.top())],
                t.divider,
                0.65,
            );
        }
        if self.hover(row) && !matches!(accessory, Accessory::Disabled) {
            self.s.fill(row.inset(2.), 13., t.hover);
        }
        self.s
            .icon(rect(row.x + 14., cy - 10., 20., 20.), icon, t.secondary);
        let mut space = 82.;
        let detail = match accessory {
            Accessory::Switch(on) => {
                let track = rect(row.right() - 60., cy - 13., 45., 26.);
                t.toggle(self.s, track, on);
                if on {
                    p.l("已开启", "On")
                } else {
                    p.l("已关闭", "Off")
                }
            }
            Accessory::Value(value, recording) => {
                space = 144.;
                let cap = rect(row.right() - 131., cy - 15., 118., 30.);
                self.s.fill(
                    cap,
                    15.,
                    if recording {
                        t.theme.primary()
                    } else {
                        t.accent.a(0.10)
                    },
                );
                self.s.center(
                    cap,
                    value,
                    13.,
                    0.33,
                    if recording { WHITE } else { t.accent },
                );
                value
            }
            Accessory::Disabled => {
                let text = p.l("试用版停用", "Off in trial");
                space = 106.;
                self.s.right(
                    rect(row.right() - 101., row.y, 86., row.h),
                    text,
                    12.,
                    0.22,
                    t.secondary,
                );
                text
            }
        };
        self.s.text(
            rect(row.x + 49., row.y, row.w - space - 49., row.h),
            title,
            14.,
            0.23,
            t.ink,
        );
        if !matches!(accessory, Accessory::Disabled) {
            self.hit(row, cmd, format!("{title} · {detail}"));
        }
    }
    fn layout(&mut self, login: (bool, bool), recording: Option<usize>, updates: bool) {
        use Accessory::*;
        let p = self.p;
        self.access();
        self.heading(p.l("通用", "General"), "gearshape");
        let both = self.take(HEIGHT);
        let col = (both.w - GAP) / 2.;
        let limit = if p.history == 0 {
            p.l("不限", "Unlimited").to_string()
        } else {
            format!("{} {}", p.history, p.l("条", "items"))
        };
        self.control(
            rect(both.x, both.y, col, HEIGHT),
            Cmd::SetHistory,
            "clock.arrow.circlepath",
            p.l("历史记录上限", "History limit"),
            &limit,
            BLUE,
        );
        self.control(
            rect(both.right() - col, both.y, col, HEIGHT),
            Cmd::Language,
            "globe",
            p.l("语言", "Language"),
            p.l("简体中文", "English"),
            draw::TEAL,
        );
        let start = self.group(1);
        self.row(
            start,
            0,
            "power",
            if login.1 {
                p.l("登录时启动 · 等待批准", "Launch at login · Pending")
            } else {
                p.l("登录时启动", "Launch at login")
            },
            Cmd::Login,
            Switch(login.0 || login.1),
        );
        self.heading(p.l("图片架", "Capture shelf"), "photo.stack");
        let media = self.group(4);
        for (i, (symbol, name, key, on)) in [
            (
                "rectangle.topthird.inset.filled",
                p.l("启用顶部图片架", "Enable capture shelf"),
                system::ENABLED,
                p.enabled,
            ),
            (
                "photo.on.rectangle",
                p.l("收集复制的图片", "Collect copied images"),
                system::COPIED,
                p.copied,
            ),
            (
                "eye.slash",
                p.l("在历史中隐藏图片", "Hide images in history"),
                system::HIDE,
                p.hide,
            ),
            (
                "folder",
                p.l("监听系统截图目录", "Watch screenshot folder"),
                system::WATCH,
                p.watch,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.row(media, i, symbol, name, Cmd::Toggle(key), Switch(on));
        }
        let limits = self.group(2);
        self.row(
            limits,
            0,
            "arrow.left.and.right",
            p.l("自适应屏幕宽度", "Fit to screen width"),
            Cmd::Toggle(system::ADAPT),
            Switch(p.adaptive),
        );
        let limit = if p.adaptive {
            p.l("自适应", "Fit screen").to_string()
        } else {
            format!("{} {}", p.shelf, p.l("项", "items"))
        };
        self.row(
            limits,
            1,
            "square.stack",
            p.l("图片架保留上限", "Shelf limit"),
            Cmd::SetShelf,
            Value(&limit, false),
        );
        let actions = self.take(46.);
        let width = (actions.w - 2. * GAP) / 3.;
        for (i, (cmd, icon, label)) in [
            (Cmd::Shelf, "photo.stack", p.l("显示图片架", "Show shelf")),
            (Cmd::Import, "plus", p.l("导入文件", "Import files")),
            (Cmd::Purge, "trash", p.l("清理已移除项", "Purge removed")),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(
                actions.x + i as f64 * (width + GAP),
                actions.y,
                width,
                actions.h,
            );
            if r.clip(self.list).h > 0. {
                let hover = self.hover(r);
                self.palette.button(self.s, r, hover);
                let color = if i == 2 {
                    self.palette.danger
                } else {
                    self.palette.accent
                };
                self.s
                    .icon(rect(r.x + 15., r.y + 15., 16., 16.), icon, color);
                self.s.center(
                    rect(r.x + 32., r.y, r.w - 42., r.h),
                    label,
                    12.5,
                    0.29,
                    color,
                );
                self.hit(r, cmd, label);
            }
        }
        self.heading(p.l("全局快捷键", "Global shortcuts"), "keyboard");
        let keys = self.group(4);
        for (i, (glyph, label)) in [
            ("doc.on.clipboard", p.l("剪贴板历史", "Clipboard history")),
            ("photo.stack", p.l("顶部图片架", "Capture shelf")),
            ("viewfinder", p.l("框选截图", "Screenshot")),
        ]
        .into_iter()
        .enumerate()
        {
            let active = recording == Some(i);
            let key = if active {
                p.l("请按快捷键…", "Press keys…").to_string()
            } else {
                p.bindings[i].label()
            };
            self.row(keys, i, glyph, label, Cmd::Record(i), Value(&key, active));
        }
        self.row(
            keys,
            3,
            "arrow.counterclockwise",
            p.l("恢复默认快捷键", "Default shortcuts"),
            Cmd::ResetKeys,
            Value(p.l("恢复默认", "Reset"), false),
        );
        self.heading(
            p.l("软件更新", "Software update"),
            "arrow.triangle.2.circlepath",
        );
        let info = self.group(2);
        self.row(
            info,
            0,
            "arrow.clockwise",
            p.l("自动检查更新", "Check for updates automatically"),
            Cmd::AutoUpdate,
            if p.dev { Disabled } else { Switch(updates) },
        );
        self.row(
            info,
            1,
            "info.circle",
            &format!("Pastes  {}", env!("CARGO_PKG_VERSION")),
            Cmd::Update,
            Value(
                if p.dev {
                    p.l("项目主页", "Project page")
                } else {
                    p.l("检查更新", "Check now")
                },
                false,
            ),
        );
    }
}
#[derive(Clone, Copy)]
enum Accessory<'a> {
    Switch(bool),
    Value(&'a str, bool),
    Disabled,
}
impl Settings {
    pub fn new() -> Self {
        let f = rr(ui::active_screen().visibleFrame());
        let r = rect(0., 0., 488., (f.h - 48.).clamp(390., 732.)).at(f.center());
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
        self.render_with_theme(p, updater, notice, Theme::current());
    }
    pub(in crate::mac) fn render_with_theme(
        &mut self,
        p: &Prefs,
        updater: Option<&system::Updater>,
        notice: &str,
        t: Theme,
    ) {
        let frame = self.win.bounds();
        let h = frame.h;
        let w = frame.w;
        // A temporary notice must never sit on top of an actionable row.
        let bottom = if notice.is_empty() { 16. } else { 68. };
        let list = rect(5., bottom, w - 10., h - bottom - 73.);
        let login = if p.isolated {
            (false, false)
        } else {
            system::login_status()
        };
        let mouse = (self.win.visible())
            .then(|| self.win.local())
            .filter(|m| list.contains(*m));
        let mut s = Scene::default();
        let palette = Palette::for_panels(t, p.solid_panels);
        palette.base(&mut s, frame);
        let close = rect(w - EDGE - 36., h - 52., 36., 36.);
        s.text(
            rect(EDGE + 5., h - 56., w - 256., 44.),
            p.l("设置", "Settings"),
            21.,
            0.38,
            palette.ink,
        );
        // A local preference can strengthen the backdrop. Never override a
        // system request to reduce transparency or increase contrast.
        if t.solid {
            s.right(
                rect(close.x - 238., close.y, 222., close.h),
                p.l("实色面板 · 跟随系统", "Solid panels · System setting"),
                12.5,
                0.17,
                palette.secondary,
            );
        } else {
            let label = p.l("实色面板", "Solid panels");
            let width = draw::text_width(label, 13., 0.18) + 72.;
            let button = rect(close.x - width - 12., close.y, width, close.h);
            if hovered(&self.win, button) {
                s.fill(button, 18., palette.hover);
            }
            s.text(
                rect(button.x + 9., button.y, width - 64., button.h),
                label,
                13.,
                0.18,
                palette.ink,
            );
            palette.toggle(
                &mut s,
                rect(button.right() - 49., button.y + 6., 40., 24.),
                p.solid_panels,
            );
            let help = if p.solid_panels {
                p.l(
                    "已开启 · 关闭后恢复磨砂背景",
                    "On · Turn off to restore frosted backgrounds",
                )
            } else {
                p.l(
                    "已关闭 · 完全遮住历史和设置后方的内容",
                    "Off · Hide content behind history and settings",
                )
            };
            s.hit(button, Cmd::SolidPanels, format!("{label} · {help}"));
        }
        palette.button(&mut s, close, hovered(&self.win, close));
        s.icon(close.inset(11.), "xmark", palette.secondary);
        s.hit(close, Cmd::Close, p.l("关闭", "Close"));
        s.clip(rect(EDGE - 1., list.y, w - 2. * EDGE + 2., list.h), 19.);
        // Measure using the same module sizes as rendering. Re-layout only
        // on a scroll past the bottom or a change of the viewport height.
        self.scroll = self.scroll.max(0.);
        let keep = (s.ops.len(), s.hits.len());
        loop {
            let start = list.top() + self.scroll - 1.;
            let mut grid = Layout {
                s: &mut s,
                palette,
                list,
                mouse,
                top: start,
                p,
                grants: self.access,
            };
            grid.layout(login, self.recording, updater.is_some_and(|u| u.auto()));
            self.maximum = (start - grid.top - list.h - GAP + 2.).max(0.);
            if self.scroll <= self.maximum {
                break;
            }
            self.scroll = self.maximum;
            s.ops.truncate(keep.0);
            s.hits.truncate(keep.1);
        }
        s.pop();
        scrollbar(&mut s, list, self.maximum, self.scroll, t);
        if !notice.is_empty() {
            let r = rect(24., 16., w - 48., 42.);
            palette.surface(&mut s, r, 16.);
            s.center(
                rect(r.x + 18., r.y, r.w - 36., r.h),
                notice,
                13.,
                0.25,
                palette.ink,
            );
        }
        self.win.set_panel(s, palette.theme.solid);
    }
}
