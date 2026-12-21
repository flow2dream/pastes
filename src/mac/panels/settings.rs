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
    pub limit: R<NSTextField>,
    pub language: R<NSPopUpButton>,
    pub shelf_limit: R<NSTextField>,
    pub shelf_mode: R<NSPopUpButton>,
    pub images: R<NSPopUpButton>,
    pub saving_limit: Option<i64>,
    pub saving_shelf: Option<(bool, usize)>,
    pub removed: usize,
}
const GAP: f64 = 10.;
const HEIGHT: f64 = 90.;
const EDGE: f64 = 16.;
const NAV_BOTTOM: f64 = 108.;
const TOP: f64 = NAV_BOTTOM + 9.;
const BOTTOM: f64 = 16.;
const GROUP: f64 = 34.;
#[derive(Default)]
struct Controls {
    limit: Option<Rect>,
    language: Option<Rect>,
    shelf_limit: Option<Rect>,
    shelf_mode: Option<Rect>,
    images: Option<Rect>,
}
struct Layout<'a> {
    s: &'a mut Scene,
    palette: Palette,
    list: Rect,
    mouse: Option<Point>,
    top: f64,
    p: &'a Prefs,
    grants: access::Status,
    controls: Controls,
    editing: bool,
    removed: usize,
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
        let width = (draw::text_width(title, 12.5, 0.24) + 38.).min(bar.w - 106.);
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
            Cmd::FinderSettings => self.grants.finder.enabled(),
            _ => false,
        };
        t.button(self.s, r, self.hover(r));
        let mid = r.center().x;
        t.symbol(
            self.s,
            rect(mid - 16., r.top() - 40., 32., 32.),
            icon,
            color,
        );
        self.s.center(
            rect(r.x + 3., r.y + 25., r.w - 6., 22.),
            title,
            13.5,
            0.32,
            t.ink,
        );
        let status = if allowed { t.mint } else { t.accent };
        let width = (draw::text_width(detail, 12., 0.21) + 2.).min(r.w - 26.);
        let x = mid - (width + 14.) * 0.5;
        let (text_x, icon_x, glyph) = if allowed {
            (x + 15., x, "checkmark")
        } else {
            (x, x + width + 2., "chevron.right")
        };
        self.s.center(
            rect(text_x, r.y + 6., width, 19.),
            detail,
            12.,
            0.21,
            status,
        );
        self.s
            .icon(rect(icon_x, r.y + 9.5, 12., 12.), glyph, status);
        let help = match cmd {
            Cmd::AutoPaste if self.grants.paste_pending => self.p.l(
                "辅助功能已开启，自动粘贴和新建后自动改名仍在等待生效。请按系统提示重新打开应用。",
                "Accessibility is on. Auto-paste and automatic renaming are pending. Reopen the app if prompted.",
            ),
            Cmd::AutoPaste => self.p.l(
                "辅助功能 · 单击记录粘贴到光标处，也用于新建文件后自动进入访达重命名",
                "Accessibility · Paste at the cursor and start renaming new files in Finder",
            ),
            Cmd::CapturePermission => self.p.l(
                "录屏与系统录音 · 授权后按系统提示重新打开应用",
                "Screen recording · Reopen if prompted by macOS",
            ),
            Cmd::FinderSettings => self.p.l(
                "在系统设置中管理访达右键菜单",
                "Manage the Finder extension in System Settings",
            ),
            _ => "",
        };
        self.hit(
            r,
            cmd,
            format!("{title} · {detail} · {help} · {}", self.p.display_name()),
        );
    }
    fn general(&mut self, login: (bool, bool)) {
        use Accessory::*;
        let p = self.p;
        let bar = self.heading(p.l("系统权限", "Permissions"));
        let reveal = p.l("在访达中显示", "Show in Finder");
        let name = p.display_name();
        self.link(
            bar,
            Cmd::RevealApp,
            "folder",
            &format!("{name} · {reveal}"),
            &format!("{reveal} · {name}.app"),
        );
        let access = self.take(HEIGHT);
        let w = (access.w - 2. * GAP) / 3.;
        let state = |allowed| {
            if allowed {
                p.l("已允许", "Allowed")
            } else {
                p.l("请求授权", "Allow…")
            }
        };
        for (i, (cmd, icon, label, detail, tint)) in [
            (
                Cmd::AutoPaste,
                "doc.on.clipboard",
                p.l("自动粘贴", "Auto-paste"),
                if self.grants.paste_pending {
                    p.l("等待生效", "Pending")
                } else {
                    state(self.grants.paste)
                },
                BLUE,
            ),
            (
                Cmd::CapturePermission,
                "display",
                p.l("截图权限", "Screen capture"),
                state(self.grants.capture),
                draw::INDIGO,
            ),
            (
                Cmd::FinderSettings,
                "puzzlepiece.extension",
                p.l("访达扩展", "Finder extension"),
                match self.grants.finder {
                    create::FinderState::Running => p.l("运行中", "Running"),
                    create::FinderState::Enabled => p.l("已启用", "Enabled"),
                    create::FinderState::Disabled => p.l("未启用", "Disabled"),
                    create::FinderState::Unknown => p.l("查看设置", "Check settings"),
                },
                draw::TEAL,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.control(
                rect(access.x + i as f64 * (w + GAP), access.y, w, HEIGHT),
                cmd,
                icon,
                label,
                detail,
                tint,
            );
        }
        self.heading(p.l("偏好设置", "Preferences"));
        let prefs = self.group(5, 47.);
        let limit = p.history.to_string();
        self.row(
            prefs,
            0,
            "clock.arrow.circlepath",
            p.l("历史记录上限", "History limit"),
            Cmd::SetHistory,
            History(&limit),
        );
        self.row(
            prefs,
            1,
            "globe",
            p.l("语言", "Language"),
            Cmd::Language,
            Popup(p.language.name()),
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
        self.row(
            prefs,
            3,
            "text.viewfinder",
            p.l("搜索历史图片中的文字", "Search text in history images"),
            Cmd::IndexText,
            Switch(p.index_text),
        );
        self.row(
            prefs,
            4,
            "doc.badge.plus",
            p.l("启用新建文件", "Enable New File"),
            Cmd::Toggle(system::NEW_FILES),
            Switch(p.new_files),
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
            Cmd::ImageVisibility
            | Cmd::Toggle(system::VIDEOS | system::NEW_FILES)
            | Cmd::Project => draw::INDIGO,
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
        let mut action_row = row;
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
            Accessory::History(value) => {
                let frame = rect(row.right() - 106., cy - 15., 94., 30.);
                self.s.tile(
                    frame,
                    9.,
                    t.background,
                    if self.editing { t.accent } else { t.stroke },
                    if self.editing { 1.5 } else { 0.9 },
                );
                let hint = p.l("0 表示不限", "0 for unlimited");
                let w = draw::text_width(hint, 12., 0.16) + 5.;
                space = frame.w + w + 38.;
                self.s.right(
                    rect(frame.x - w - 10., row.y, w, row.h),
                    hint,
                    12.,
                    0.16,
                    t.secondary,
                );
                self.controls.limit = Some(rect(frame.x + 5., cy - 10., frame.w - 10., 20.));
                value
            }
            Accessory::Images(value) => {
                space = 184.;
                self.controls.images = Some(rect(row.right() - 174., cy - 14., 165., 28.));
                value
            }
            Accessory::ShelfMode(value) => {
                let mut right = row.right() - 9.;
                if !p.adaptive {
                    let frame = rect(right - 77., cy - 15., 74., 30.);
                    self.s.tile(
                        frame,
                        9.,
                        t.background,
                        if self.editing { t.accent } else { t.stroke },
                        if self.editing { 1.5 } else { 0.9 },
                    );
                    self.controls.shelf_limit =
                        Some(rect(frame.x + 5., cy - 10., frame.w - 10., 20.));
                    self.hit(
                        frame,
                        Cmd::SetShelf,
                        p.l(
                            "保留数量，输入正整数",
                            "Shelf limit, enter a positive number",
                        ),
                    );
                    right = frame.x - 6.;
                    action_row.w = right - row.x;
                }
                let width = if p.adaptive { 165. } else { 110. };
                self.controls.shelf_mode = Some(rect(right - width, cy - 14., width, 28.));
                space = row.right() - right + width + 8.;
                value
            }
            Accessory::Popup(value) => {
                space = 145.;
                self.controls.language = Some(rect(row.right() - 135., cy - 14., 126., 28.));
                value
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
                    "chevron.right",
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
        let mut title_frame = rect(row.x + 54., row.y, row.w - space - 54., row.h);
        let help = if cmd == Cmd::Toggle(system::NEW_FILES) && p.new_files {
            match self.grants.finder {
                create::FinderState::Disabled => Some((
                    Cmd::FinderHelp,
                    p.l("需启用访达扩展", "Enable Finder extension"),
                )),
                state if state.enabled() && !self.grants.paste => Some((
                    Cmd::RenameHelp,
                    if self.grants.paste_pending {
                        p.l(
                            "自动改名等待授权生效，暂按回车改名",
                            "Access pending · Press Return to rename",
                        )
                    } else {
                        p.l(
                            "按回车改名 · 开启自动改名",
                            "Return to rename · Enable auto-rename",
                        )
                    },
                )),
                _ => None,
            }
        } else {
            None
        };
        if let Some((_, hint)) = help.as_ref() {
            title_frame.y = cy - 1.;
            title_frame.h = 21.;
            let width = draw::text_width(hint, 11.5, 0.22) + 4.;
            self.s.text(
                rect(title_frame.x, cy - 20., width, 19.),
                *hint,
                11.5,
                0.22,
                t.accent,
            );
            self.s.icon(
                rect(title_frame.x + width, cy - 15., 10., 10.),
                "chevron.right",
                t.accent,
            );
        }
        self.s.text(title_frame, title, 14., 0.25, t.ink);
        if !matches!(accessory, Accessory::Disabled) {
            let label = if cmd == Cmd::SetHistory {
                format!(
                    "{title} · {detail} · {}",
                    p.l("填 0 表示不限数量", "Enter 0 for unlimited history")
                )
            } else {
                format!("{title} · {detail}")
            };
            self.hit(action_row, cmd, label);
            if let Some((action, hint)) = help {
                // Keep the switch independent of the shortcut to System Settings.
                let help_width = (draw::text_width(hint, 11.5, 0.22) + 25.).min(title_frame.w);
                self.hit(
                    rect(title_frame.x - 3., cy - 21., help_width, 20.),
                    action,
                    hint,
                );
            }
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
        let t = self.palette;
        self.heading(if p.enabled {
            p.l(
                "收集来源 · 视频和文件只引用原件",
                "Sources · Files and videos link to originals",
            )
        } else {
            p.l("收集来源 · 已暂停", "Sources · Paused")
        });
        let media = self.group(5, 37.);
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
        let options = self.group(2, 42.);
        self.row(
            options,
            0,
            "photo.stack",
            p.l("历史中的图片", "History images"),
            Cmd::ImageVisibility,
            Images(p.images.label(p)),
        );
        self.row(
            options,
            1,
            "square.stack",
            p.l("保留数量", "Shelf limit"),
            Cmd::ShelfMode,
            ShelfMode(shelf_choices(p)[usize::from(p.adaptive)]),
        );
        let hint = self.take(20.);
        let text = if !p.enabled {
            p.l(
                "启用图片架后生效，各收集选项将保留。",
                "Paused until the shelf is enabled. Choices are kept.",
            )
        } else {
            match p.images {
                system::ImageVisibility::HideShelved => p.l(
                    "图片移出架子后，保留期内的记录会重新显示。",
                    "Removed images reappear if still in history.",
                ),
                system::ImageVisibility::ShowAll => p.l(
                    "历史中也会显示已上架的图片。",
                    "History also shows images on the shelf.",
                ),
                system::ImageVisibility::HideAll if !p.copied => p.l(
                    "复制的图片在两处都不可见。",
                    "Copied images hidden in both places.",
                ),
                system::ImageVisibility::HideAll => {
                    p.l("历史中已隐藏全部图片。", "All history images are hidden.")
                }
            }
        };
        let mut info = rect(hint.x + 6., hint.y + 2., hint.w - 12., hint.h);
        if p.enabled && p.images == system::ImageVisibility::HideAll {
            // An old true preference cannot tell us whether hiding all images
            // was intentional. Offer the narrower rule without exposing old
            // items until the user explicitly chooses it.
            let label = p.l("改为仅隐藏已上架", "Hide shelved only");
            let width = draw::text_width(label, 12., 0.25) + 19.;
            let link = rect(info.right() - width, info.y - 2., width, 24.);
            info.w -= width + 6.;
            if self.hover(link) {
                self.s.fill(link, 8., t.hover);
            }
            self.s.text(
                rect(link.x + 3., link.y, link.w - 15., link.h),
                label,
                12.,
                0.25,
                t.accent,
            );
            self.s.icon(
                rect(link.right() - 11., link.center().y - 5., 10., 10.),
                "chevron.right",
                t.accent,
            );
            self.hit(
                link,
                Cmd::ChooseImageVisibility(system::ImageVisibility::HideShelved),
                label,
            );
        }
        self.s.text(info, text, 12., 0.15, t.secondary);
        let bar = self.take(42.);
        if bar.clip(self.list).h > 0. {
            t.surface(self.s, bar, 14.);
            let count = if self.removed == 0 {
                p.l("暂无已移除项", "No removed items").to_owned()
            } else if p.english() {
                format!("Removed · {}", self.removed)
            } else {
                format!("已移除 {} 项", self.removed)
            };
            self.s.icon(
                rect(bar.x + 15., bar.y + 13., 16., 16.),
                "trash",
                t.secondary,
            );
            self.s.text(
                rect(bar.x + 43., bar.y, bar.w - 195., bar.h),
                &count,
                13.,
                0.2,
                t.secondary,
            );
            let label = p.l("永久清理…", "Purge items…");
            let button = rect(bar.right() - 132., bar.y + 4., 124., 34.);
            let enabled = self.removed > 0;
            if enabled {
                if self.hover(button) {
                    self.s.fill(button, 11., t.hover);
                }
                self.hit(button, Cmd::Purge, format!("{label} · {count}"));
            }
            self.s.right(
                rect(button.x, bar.y, button.w - 6., bar.h),
                label,
                13.,
                0.26,
                if enabled {
                    t.danger
                } else {
                    t.secondary.a(0.55)
                },
            );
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
        let keys = self.group(p.bindings.len(), 45.);
        for (i, (glyph, label)) in [
            ("doc.on.clipboard", p.l("剪贴板历史", "Clipboard history")),
            ("photo.stack", p.l("顶部图片架", "Capture shelf")),
            ("viewfinder", p.l("框选截图", "Screenshot")),
            ("text.viewfinder", p.l("屏幕取字", "Select screen text")),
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
        let note = self.take(116.);
        if note.clip(self.list).h > 0. {
            let background = if t.theme.dark {
                Color(0x1e375c, 1.)
            } else {
                Color(0xdcecff, 1.)
            };
            self.s.fill(note, 17., background);
            self.s.duck(
                rect(note.right() - 111., note.y + 8., 96., 100.),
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
                    "Click a row, then press the new keys.",
                ),
                p.l("按 Esc 取消录制。", "Press Esc to cancel recording."),
                if p.enabled {
                    p.l("图片架快捷键已启用。", "The shelf shortcut is enabled.")
                } else {
                    p.l(
                        "启用图片架后，对应的快捷键才会生效。",
                        "Turn on the shelf to use its shortcut.",
                    )
                },
            ];
            for (i, text) in lines.into_iter().enumerate() {
                let y = note.top() - 33. - i as f64 * 23.;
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
    History(&'a str),
    Popup(&'a str),
    Images(&'a str),
    ShelfMode(&'a str),
    Action(&'a str),
    Shortcut(&'a str, bool),
    Disabled,
}
fn shelf_choices(p: &Prefs) -> [&'static str; 2] {
    [
        p.l("固定数量", "Fixed"),
        p.l("自适应屏幕宽度", "Fit screen width"),
    ]
}
fn split_shortcut(label: &str) -> (&str, &str) {
    let key = label.trim_start_matches(['⌘', '⌥', '⌃', '⇧']);
    (&label[..label.len() - key.len()], key)
}
impl Settings {
    pub fn new() -> Self {
        let f = rr(ui::active_screen().visibleFrame());
        let r = rect(0., 0., 436., (f.h - 48.).clamp(390., 556.)).at(f.center());
        let win = Window::new(Id::Settings, r);
        // Separate controls keep delayed end-editing callbacks unambiguous
        // when the user leaves one page and immediately edits the other.
        let field = |tag| {
            let limit = NSTextField::initWithFrame(NSTextField::alloc(mt()), NSRect::ZERO);
            limit.setTag(tag);
            limit.setBezeled(false);
            limit.setBordered(false);
            limit.setDrawsBackground(false);
            limit.setFocusRingType(NSFocusRingType::None);
            limit.setEditable(true);
            limit.setSelectable(true);
            limit.setUsesSingleLineMode(true);
            limit.setAlignment(NSTextAlignment::Center);
            limit.setFont(Some(&NSFont::systemFontOfSize_weight(14., 0.26)));
            unsafe { limit.setDelegate(Some(ProtocolObject::from_ref(&*win.view))) };
            limit.setHidden(true);
            win.view.addSubview(&limit);
            limit
        };
        let popup = |action| {
            let control = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mt()),
                NSRect::ZERO,
                false,
            );
            // Canvas outlives these controls and handles their selectors.
            unsafe {
                control.setTarget(Some(&win.view));
                control.setAction(Some(action));
            }
            control.setHidden(true);
            win.view.addSubview(&control);
            control
        };
        let limit = field(0);
        let shelf_limit = field(ui::SHELF_LIMIT_TAG);
        let language = popup(sel!(languageChanged:));
        let images = popup(sel!(imageVisibilityChanged:));
        let shelf_mode = popup(sel!(shelfModeChanged:));
        for choice in system::Language::ALL {
            language.addItemWithTitle(&ns(choice.name()));
        }
        Self {
            win,
            limit,
            language,
            shelf_limit,
            images,
            shelf_mode,
            saving_limit: None,
            saving_shelf: None,
            removed: 0,
            page: Page::General,
            scroll: 0.,
            maximum: 0.,
            recording: None,
            access: access::Status::default(),
        }
    }
    pub fn editing_limit(&self) -> bool {
        self.limit.currentEditor().is_some() || self.shelf_limit.currentEditor().is_some()
    }
    pub fn focus_limit(&self, shelf: bool) {
        let field = if shelf {
            &self.shelf_limit
        } else {
            &self.limit
        };
        if !field.isHidden() {
            self.win.panel.makeFirstResponder(Some(field));
            unsafe { field.selectText(None) };
        }
    }
    pub fn finish_edit(&self) {
        if self.editing_limit() {
            self.win.panel.makeFirstResponder(Some(&self.win.view));
        }
    }
    pub fn cancel_edit(&self, p: &Prefs) {
        if self.shelf_limit.currentEditor().is_some() {
            self.shelf_limit.abortEditing();
            self.shelf_limit.setStringValue(&ns(&self
                .saving_shelf
                .map_or(p.shelf, |(_, n)| n)
                .to_string()));
        } else {
            self.limit.abortEditing();
            self.limit
                .setStringValue(&ns(&self.saving_limit.unwrap_or(p.history).to_string()));
        }
        self.win.panel.makeFirstResponder(Some(&self.win.view));
    }
    fn position_controls(&self, frames: Controls, list: Rect, p: &Prefs, t: Palette) {
        let place = |view: &NSView, rect: Option<Rect>| {
            let Some(rect) = rect.filter(|r| r.y >= list.y && r.top() <= list.top()) else {
                view.setHidden(true);
                return;
            };
            let mut frame = nr(rect);
            frame.origin.y = frame.origin.y.round();
            if view.frame() != frame {
                view.setFrame(frame);
            }
            view.setHidden(false);
        };
        // Hover and permission polling can redraw a page during an edit.
        for (field, frame, value, label) in [
            (
                &self.limit,
                frames.limit,
                self.saving_limit.unwrap_or(p.history).to_string(),
                p.l("历史记录上限，0 表示不限", "History limit, 0 for unlimited"),
            ),
            (
                &self.shelf_limit,
                frames.shelf_limit,
                p.shelf.to_string(),
                p.l(
                    "图片架保留数量，输入正整数",
                    "Shelf limit, enter a positive number",
                ),
            ),
        ] {
            if field.currentEditor().is_some()
                && frame.is_none_or(|r| r.y < list.y || r.top() > list.top())
            {
                self.finish_edit();
            }
            place(field, frame);
            if field.currentEditor().is_none() {
                if field.stringValue().to_string() != value {
                    field.setStringValue(&ns(&value));
                }
                field.setTextColor(Some(&t.ink.native()));
            }
            field.setAccessibilityLabel(Some(&ns(label)));
        }
        place(&self.language, frames.language);
        place(&self.images, frames.images);
        place(&self.shelf_mode, frames.shelf_mode);
        let appearance = NSAppearance::appearanceNamed(unsafe {
            match (t.theme.dark, t.theme.contrast) {
                (false, false) => NSAppearanceNameAqua,
                (true, false) => NSAppearanceNameDarkAqua,
                (false, true) => NSAppearanceNameAccessibilityHighContrastAqua,
                (true, true) => NSAppearanceNameAccessibilityHighContrastDarkAqua,
            }
        });
        for popup in [&self.language, &self.images, &self.shelf_mode] {
            popup.setAppearance(appearance.as_deref());
        }
        let sync = |popup: &NSPopUpButton, label: &str, choices: &[&str], value: &str| {
            // A fresh NSPopUpButton has no items. AppKit raises an exception
            // for itemAtIndex(0) on an empty menu, even though the binding
            // returns an Option. Rebuild only on first use or language changes.
            if popup.numberOfItems() != choices.len() as isize
                || popup
                    .itemAtIndex(0)
                    .is_none_or(|item| item.title().to_string() != choices[0])
            {
                popup.removeAllItems();
                for choice in choices {
                    popup.addItemWithTitle(&ns(choice));
                }
            }
            popup.setAccessibilityLabel(Some(&ns(label)));
            popup.selectItemWithTitle(&ns(value));
        };
        sync(
            &self.images,
            p.l("历史中的图片", "History images"),
            &system::ImageVisibility::ALL.map(|v| v.label(p)),
            p.images.label(p),
        );
        let modes = shelf_choices(p);
        sync(
            &self.shelf_mode,
            p.l("图片架保留方式", "Shelf limit mode"),
            &modes,
            modes[usize::from(p.adaptive)],
        );
        self.language
            .setAccessibilityLabel(Some(&ns(p.l("语言", "Language"))));
        self.language.selectItemWithTitle(&ns(p.language.name()));
    }
    pub fn select(&mut self, page: Page) {
        if self.page != page {
            self.finish_edit();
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
        let mut pending;
        let p = if let Some((adaptive, count)) = self.saving_shelf {
            pending = p.clone();
            pending.shelf = count;
            pending.adaptive = adaptive;
            &pending
        } else {
            p
        };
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
                p.l("实色面板 · 跟随系统", "Solid panels · System"),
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
                editing: self.editing_limit(),
                removed: self.removed,
                controls: Controls::default(),
            };
            match self.page {
                Page::General => grid.general(login),
                Page::Shelf => grid.shelf(),
                Page::Shortcuts => grid.shortcuts(self.recording),
                Page::About => grid.about(updater.is_some_and(|u| u.auto())),
            }
            self.maximum = (start - grid.top - list.h - GAP + 2.).max(0.);
            if self.scroll <= self.maximum {
                self.position_controls(grid.controls, list, p, palette);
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
