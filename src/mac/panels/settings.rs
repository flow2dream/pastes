//! Settings pages share navigation, a common viewport and a single set of
//! coordinates for drawing, mouse targets and VoiceOver.
use super::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    General,
    Shelf,
    Shortcuts,
    About,
}
impl Page {
    pub const ALL: [Page; 4] = [Self::General, Self::Shelf, Self::Shortcuts, Self::About];
    pub fn shortcut(code: u32) -> Option<Self> {
        // The top-row number keys use consecutive hardware codes 18..=21.
        Self::ALL.get(code.checked_sub(18)? as usize).copied()
    }
    fn label(self, p: &Prefs) -> (&'static str, &'static str) {
        match self {
            Self::General => ("slider.horizontal.3", p.l("通用", "General")),
            Self::Shelf => ("photo.stack", p.l("图片架", "Shelf")),
            Self::Shortcuts => ("keyboard", p.l("快捷键", "Shortcuts")),
            Self::About => ("info.circle", p.l("关于", "About")),
        }
    }
}
pub struct Settings {
    pub win: Window,
    pub page: Page,
    pub scroll: f64,
    pub maximum: f64,
    pub recording: Option<usize>,
    pub access: access::Status,
}
const GAP: f64 = 10.;
const HEIGHT: f64 = 68.;
const EDGE: f64 = 16.;
const NAV_BOTTOM: f64 = 108.;
const TOP: f64 = NAV_BOTTOM + 9.;
const BOTTOM: f64 = 16.;
const GROUP: f64 = 34.;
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
        if hit.h >= 18. && hit.w > 0. {
            self.s.hit(hit, cmd, text)
        }
    }
    fn heading(&mut self, title: &str) -> Rect {
        self.top -= GROUP;
        let r = rect(
            EDGE + 5.,
            self.top + 2.,
            self.list.w - 2. * (EDGE + 5. - self.list.x),
            GROUP,
        );
        if r.clip(self.list).h > 0. {
            self.s.text(r, title, 13.5, 0.34, self.palette.ink);
        }
        r
    }
    fn link(&mut self, bar: Rect, cmd: Cmd, icon: &'static str, title: &str, help: &str) {
        let width = (draw::text_width(title, 12.5, 0.24) + 38.).min(bar.w - 115.);
        let r = rect(bar.right() - width, bar.center().y - 15., width, 30.);
        if r.clip(self.list).h <= 0. {
            return;
        }
        if self.hover(r) {
            self.s.fill(r, 10., self.palette.hover);
        }
        self.s.icon(
            rect(r.x + 8., r.y + 7.5, 15., 15.),
            icon,
            self.palette.accent,
        );
        self.s.text(
            rect(r.x + 28., r.y, width - 33., 30.),
            title,
            12.5,
            0.24,
            self.palette.accent,
        );
        self.hit(r, cmd, help);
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
        t.symbol(self.s, rect(r.x + 12., r.y + 14., 40., 40.), icon, color);
        let w = r.w - 100.;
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
            self.s.icon(mark.inset(2.), "chevron.right", t.secondary);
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
            _ => "",
        };
        let mut label = format!("{title} · {detail}");
        if !help.is_empty() {
            label.push_str(" · ");
            label.push_str(help);
        }
        self.hit(r, cmd, label);
    }
    fn general(&mut self, login: (bool, bool)) {
        use Accessory::*;
        let p = self.p;
        let bar = self.heading(p.l("系统权限", "Permissions"));
        let reveal = p.l("在访达中显示", "Show in Finder");
        let name = format!("{}.app", p.display_name());
        self.link(
            bar,
            Cmd::RevealApp,
            "folder",
            &format!("{name} · {reveal}"),
            &format!("{reveal} · {name}"),
        );
        let access = self.take(HEIGHT);
        let w = (access.w - GAP) * 0.5;
        let state = |allowed| {
            if allowed {
                p.l("已允许", "Allowed")
            } else {
                p.l("请求授权", "Allow…")
            }
        };
        self.control(
            rect(access.x, access.y, w, HEIGHT),
            Cmd::AutoPaste,
            "doc.on.clipboard",
            p.l("自动粘贴", "Auto-paste"),
            state(self.grants.paste),
            BLUE,
        );
        self.control(
            rect(access.right() - w, access.y, w, HEIGHT),
            Cmd::CapturePermission,
            "display",
            p.l("截图权限", "Screen capture"),
            state(self.grants.capture),
            draw::INDIGO,
        );
        let shot = self.take(54.);
        if shot.clip(self.list).h > 0. {
            let title = p.l("框选截图", "Take a screenshot");
            self.s.primary_button(shot, self.hover(shot));
            self.s
                .medallion(rect(shot.x + 11., shot.y + 10., 34., 34.), "camera.fill");
            self.s.text(
                rect(shot.x + 57., shot.y, shot.w - 223., shot.h),
                title,
                15.,
                0.35,
                WHITE,
            );
            let key = p.bindings[2].label();
            self.s.right(
                rect(shot.right() - 159., shot.y, 116., shot.h),
                &key,
                14.,
                0.27,
                WHITE,
            );
            self.s.icon(
                rect(shot.right() - 30., shot.y + 20., 14., 14.),
                "arrow.up.right",
                WHITE,
            );
            self.hit(shot, Cmd::Shot, format!("{title} · {key}"));
        }
        self.heading(p.l("偏好设置", "Preferences"));
        let prefs = self.group(3, 58.);
        let limit = if p.history == 0 {
            p.l("不限", "Unlimited").to_owned()
        } else {
            format!("{} {}", p.history, p.l("条", "items"))
        };
        self.row(
            prefs,
            0,
            "clock.arrow.circlepath",
            p.l("历史记录上限", "History limit"),
            Cmd::SetHistory,
            Value(&limit),
        );
        self.row(
            prefs,
            1,
            "globe",
            p.l("语言", "Language"),
            Cmd::Language,
            Value(p.l("简体中文", "English")),
        );
        self.row(
            prefs,
            2,
            "power",
            if login.1 {
                p.l("登录时启动 · 等待批准", "Launch at login · Pending")
            } else {
                p.l("登录时启动", "Launch at login")
            },
            Cmd::Login,
            Switch(login.0 || login.1),
        );
    }
    fn group(&mut self, count: usize, height: f64) -> Group {
        let r = self.take(count as f64 * height + 12.);
        if r.clip(self.list).h > 0. {
            self.palette.surface(self.s, r, 17.);
        }
        Group { r, height }
    }
    fn row(
        &mut self,
        group: Group,
        index: usize,
        icon: &'static str,
        title: &str,
        cmd: Cmd,
        accessory: Accessory<'_>,
    ) {
        let b = group.r;
        let row = rect(
            b.x + 6.,
            b.top() - 6. - (index + 1) as f64 * group.height,
            b.w - 12.,
            group.height,
        );
        if row.clip(self.list).h <= 0. {
            return;
        }
        let t = self.palette;
        let p = self.p;
        let cy = row.center().y;
        if index > 0 {
            self.s.line(
                &[pt(row.x + 54., row.top()), pt(row.right() - 12., row.top())],
                t.divider,
                0.7,
            );
        }
        if self.hover(row) && !matches!(accessory, Accessory::Disabled) {
            self.s.fill(row.inset(1.), 12., t.hover);
        }
        let colors = match cmd {
            Cmd::Language | Cmd::Toggle(system::WATCH) | Cmd::Record(1) | Cmd::AutoUpdate => t.mint,
            Cmd::Toggle(system::COPIED) | Cmd::Login | Cmd::Record(2) | Cmd::SetShelf => t.gold,
            Cmd::Toggle(system::HIDE | system::VIDEOS) | Cmd::Project => draw::INDIGO,
            _ => t.accent,
        };
        let d = if group.height > 50. { 34. } else { 30. };
        t.symbol(
            self.s,
            rect(0., 0., d, d).at(pt(row.x + 26., cy)),
            icon,
            colors,
        );
        let mut space = 76.;
        let detail = match accessory {
            Accessory::Switch(on) => {
                let track = rect(row.right() - 55., cy - 12., 42., 24.);
                t.toggle(self.s, track, on);
                if on {
                    p.l("已开启", "On")
                } else {
                    p.l("已关闭", "Off")
                }
            }
            Accessory::Value(value) => {
                space = (draw::text_width(value, 13., 0.24) + 48.).clamp(90., 201.);
                self.s.right(
                    rect(row.right() - space, row.y, space - 32., row.h),
                    value,
                    13.,
                    0.24,
                    t.secondary,
                );
                self.s.icon(
                    rect(row.right() - 25., cy - 6., 12., 12.),
                    if cmd == Cmd::Language {
                        "chevron.up.chevron.down"
                    } else {
                        "chevron.right"
                    },
                    t.action,
                );
                value
            }
            Accessory::Action(value) => {
                let width = draw::text_width(value, 13., 0.3) + 28.;
                space = width + 24.;
                let cap = rect(row.right() - 10. - width, cy - 16., width, 32.);
                self.s.primary_button(cap, self.hover(row));
                self.s.center(cap, value, 13., 0.30, WHITE);
                value
            }
            Accessory::Shortcut(value, recording) => {
                space = self.keys(row, value, recording) + 22.;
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
            rect(row.x + 54., row.y, row.w - space - 54., row.h),
            title,
            14.,
            0.25,
            t.ink,
        );
        if !matches!(accessory, Accessory::Disabled) {
            let label = if cmd == Cmd::SetHistory {
                format!(
                    "{title} · {detail} · {}",
                    p.l("填 0 表示不限数量", "Enter 0 for unlimited history")
                )
            } else {
                format!("{title} · {detail}")
            };
            self.hit(row, cmd, label);
        }
    }
    fn keys(&mut self, row: Rect, value: &str, recording: bool) -> f64 {
        let right = row.right() - 12.;
        let y = row.center().y - 15.;
        let mut x = right;
        if recording {
            let w = draw::text_width(value, 13., 0.33) + 22.;
            let box_ = rect(right - w, y, w, 30.);
            self.s.sunny(box_, 10., false);
            self.s.center(box_, value, 13., 0.33, NAVY);
            return w;
        }
        // Keep the last key intact (e.g. F12 or Page Down).
        let (modifiers, key) = split_shortcut(value);
        let w = (draw::text_width(key, 12.5, 0.28) + 15.).max(30.);
        x -= w;
        let cap = rect(x, y, w, 30.);
        self.s.sunny(cap, 8., false);
        self.s.center(cap, key, 12.5, 0.33, NAVY);
        for ch in modifiers.chars().rev() {
            x -= 35.;
            self.palette
                .keycap(self.s, rect(x, y, 30., 30.), &ch.to_string());
        }
        right - x
    }
    fn shelf(&mut self) {
        use Accessory::*;
        let p = self.p;
        self.heading(p.l(
            "收集来源 · 视频和文件只引用原件",
            "Sources · Videos and files link to originals",
        ));
        let media = self.group(6, 37.);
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
                "film",
                p.l("收集复制的视频", "Collect copied videos"),
                system::VIDEOS,
                p.videos,
            ),
            (
                "folder.fill",
                p.l("收集复制的文件和文件夹", "Collect copied files and folders"),
                system::FILES,
                p.files,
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
        let limits = self.group(2, 38.);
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
            Value(&limit),
        );
        let actions = self.take(42.);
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
                if i == 0 {
                    self.s.sunny(r, 14., hover);
                } else {
                    self.palette.button(self.s, r, hover);
                }
                let color = if i == 0 {
                    NAVY
                } else if i == 2 {
                    self.palette.danger
                } else {
                    self.palette.accent
                };
                self.s
                    .icon(rect(r.x + 12., r.y + 13., 16., 16.), icon, color);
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
    }
    fn shortcuts(&mut self, recording: Option<usize>) {
        let p = self.p;
        let t = self.palette;
        let bar = self.heading(p.l("全局快捷键", "Global shortcuts"));
        let reset = p.l("恢复默认", "Restore defaults");
        self.link(
            bar,
            Cmd::ResetKeys,
            "arrow.counterclockwise",
            reset,
            p.l("恢复默认快捷键", "Restore default shortcuts"),
        );
        let keys = self.group(3, 70.);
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
                p.l("请按快捷键…", "Press keys…").to_owned()
            } else {
                p.bindings[i].label()
            };
            self.row(
                keys,
                i,
                glyph,
                label,
                Cmd::Record(i),
                Accessory::Shortcut(&key, active),
            );
        }
        let note = self.take(128.);
        if note.clip(self.list).h > 0. {
            let background = if t.theme.dark {
                Color(0x1e375c, 1.)
            } else {
                Color(0xdcecff, 1.)
            };
            self.s.fill(note, 17., background);
            self.s.duck(
                rect(note.right() - 111., note.y + 12., 100., 104.),
                Duck::Wink,
            );
            self.s.icon(
                rect(note.right() - 124., note.top() - 40., 19., 19.),
                "sparkles",
                duck::AMBER,
            );
            let lines = [
                p.l("自定义快捷键", "Customize a shortcut"),
                p.l(
                    "点选上方任意一行，按下新的组合键。",
                    "Click a row, then press a new key combination.",
                ),
                p.l("按 Esc 取消录制。", "Press Esc to cancel recording."),
                if p.enabled {
                    p.l("图片架快捷键已启用。", "The shelf shortcut is enabled.")
                } else {
                    p.l(
                        "启用图片架后，对应的快捷键才会生效。",
                        "The shelf shortcut works when the shelf is on.",
                    )
                },
            ];
            for (i, text) in lines.into_iter().enumerate() {
                let y = note.top() - 36. - i as f64 * 24.;
                self.s.text(
                    rect(note.x + 18., y, note.w - 147., 23.),
                    text,
                    if i == 0 { 15. } else { 12.5 },
                    if i == 0 { 0.34 } else { 0.12 },
                    if i == 0 { t.ink } else { t.secondary },
                );
            }
        }
    }
    fn about(&mut self, updates: bool) {
        use Accessory::*;
        let p = self.p;
        let t = self.palette;
        let r = self.take(207.);
        if r.clip(self.list).h > 0. {
            let x = r.center().x;
            let y = r.y + 139.;
            self.s
                .oval(rect(x - 55., y - 57., 110., 12.), t.accent.a(0.11), 0.);
            self.s
                .oval(rect(x - 72., y - 52., 144., 108.), SUN.a(0.16), 0.);
            self.s
                .icon(rect(x + 66., y + 10., 24., 24.), "sparkles", duck::AMBER);
            self.s
                .icon(rect(x - 87., y - 13., 14., 14.), "sparkle", t.accent);
            self.s.duck(rect(x - 61., y - 55., 122., 122.), Duck::Wave);
            self.s
                .center(rect(r.x, r.y + 40., r.w, 38.), "Pastes", 27., 0.55, t.ink);
            let version = format!(
                "{}  {}",
                if p.dev {
                    p.l("试用版", "Trial")
                } else {
                    p.l("版本", "Version")
                },
                env!("CARGO_PKG_VERSION")
            );
            self.s.center(
                rect(r.x, r.y + 16., r.w, 24.),
                version,
                13.,
                0.22,
                t.secondary,
            );
        }
        let info = self.group(3, 58.);
        self.row(
            info,
            0,
            "arrow.triangle.2.circlepath",
            p.l("自动检查更新", "Check for updates automatically"),
            Cmd::AutoUpdate,
            if p.dev { Disabled } else { Switch(updates) },
        );
        if p.dev {
            self.row(
                info,
                1,
                "link",
                p.l("项目主页", "Project home"),
                Cmd::Update,
                Action("GitHub"),
            );
            self.row(
                info,
                2,
                "folder",
                &format!("{}.app", p.display_name()),
                Cmd::RevealApp,
                Value(p.l("在访达中显示", "Show in Finder")),
            );
        } else {
            self.row(
                info,
                1,
                "arrow.down.circle",
                p.l("软件更新", "Software update"),
                Cmd::Update,
                Action(p.l("检查更新", "Check now")),
            );
            self.row(
                info,
                2,
                "link",
                p.l("项目主页", "Project home"),
                Cmd::Project,
                Value("GitHub"),
            );
        }
    }
}
#[derive(Clone, Copy)]
struct Group {
    r: Rect,
    height: f64,
}
#[derive(Clone, Copy)]
enum Accessory<'a> {
    Switch(bool),
    Value(&'a str),
    Action(&'a str),
    Shortcut(&'a str, bool),
    Disabled,
}
fn split_shortcut(label: &str) -> (&str, &str) {
    let key = label.trim_start_matches(['⌘', '⌥', '⌃', '⇧']);
    (&label[..label.len() - key.len()], key)
}
impl Settings {
    pub fn new() -> Self {
        let f = rr(ui::active_screen().visibleFrame());
        let r = rect(0., 0., 488., (f.h - 48.).clamp(390., 556.)).at(f.center());
        Self {
            win: Window::new(Id::Settings, r),
            page: Page::General,
            scroll: 0.,
            maximum: 0.,
            recording: None,
            access: access::Status::default(),
        }
    }
    pub fn select(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.scroll = 0.;
        }
    }
    fn navigation(&self, s: &mut Scene, p: &Prefs, t: Palette, bounds: Rect) {
        let bar = rect(EDGE, bounds.h - NAV_BOTTOM, bounds.w - 2. * EDGE, 45.);
        t.surface(s, bar, 16.);
        let width = (bar.w - 8.) / Page::ALL.len() as f64;
        for (i, page) in Page::ALL.into_iter().enumerate() {
            let r = rect(bar.x + 4. + i as f64 * width, bar.y + 4., width, bar.h - 8.);
            let active = self.page == page;
            let (icon, label) = page.label(p);
            let hot = hovered(&self.win, r);
            if active {
                s.sunny(r, 12., hot);
            } else if hot {
                s.fill(r, 12., t.hover);
            }
            let c = if active { NAVY } else { t.secondary };
            let w = draw::text_width(label, 13., 0.30) + 2.;
            let x = r.center().x - (w + 24.) * 0.5;
            s.icon(rect(x, r.center().y - 8.5, 17., 17.), icon, c);
            s.text(rect(x + 24., r.y, w, r.h), label, 13., 0.30, c);
            let selected = if active {
                p.l(" · 已选择", " · Selected")
            } else {
                ""
            };
            s.hit(
                r,
                Cmd::SettingsPage(page),
                format!("{label}{selected} · ⌘{}", i + 1),
            );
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
        let bottom = if notice.is_empty() { BOTTOM } else { 66. };
        let list = rect(5., bottom, w - 10., h - bottom - TOP);
        let login = if p.isolated || self.page != Page::General {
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
        let close = rect(w - EDGE - 36., h - 50., 36., 36.);
        palette.masthead(&mut s, frame, p.l("设置", "Settings"));
        self.navigation(&mut s, p, palette, frame);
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
        s.clip(rect(EDGE - 2., list.y, w - 2. * EDGE + 4., list.h), 15.);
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
            match self.page {
                Page::General => grid.general(login),
                Page::Shelf => grid.shelf(),
                Page::Shortcuts => grid.shortcuts(self.recording),
                Page::About => grid.about(updater.is_some_and(|u| u.auto())),
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_numbers_map_only_to_visible_pages() {
        for (i, page) in Page::ALL.into_iter().enumerate() {
            assert_eq!(Page::shortcut(i as u32 + 18), Some(page));
        }
        for code in [0, 17, 22, 53, u32::MAX] {
            assert_eq!(Page::shortcut(code), None);
        }
    }
    #[test]
    fn shortcut_keeps_named_keys_in_one_cap() {
        for (label, parts) in [
            ("⌘⌥⌃⇧Page Down", ("⌘⌥⌃⇧", "Page Down")),
            ("⌃F12", ("⌃", "F12")),
            ("Space", ("", "Space")),
            ("⌘⇧V", ("⌘⇧", "V")),
        ] {
            assert_eq!(split_shortcut(label), parts);
        }
    }
}
