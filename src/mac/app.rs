use super::runtime::{Hooks, Hub};
use super::*;
use objc2_core_graphics::{CGPreflightPostEventAccess, CGRequestPostEventAccess};
use pastes::{
    library::{Remove, Target},
    storage::{Snapshot, Storage, Worker},
    watcher::Tracker,
};
use std::{
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
type Reply = Box<dyn FnOnce(&mut App) + Send>;
type Later = Box<dyn FnOnce(&mut App)>;
pub struct App {
    pub hub: R<Hub>,
    pub hooks: Option<Hooks>,
    pub prefs: Prefs,
    pub trace: trace::Trace,
    pub quit: bool,
    pub history: panels::HistoryPanel,
    pub settings: panels::Settings,
    pub context: Vec<(Id, Cmd)>,
    pub snap: Snapshot,
    pub board: board::Board,
    pub folder: PathBuf,
    pub thumbs: panels::Thumbs,
    pub notice: String,
    pub epoch: u64,
    theme: Theme,
    source_click: Option<(i32, Point, Instant)>,
    pub presentation_epoch: u64,
    pub keys: hotkeys::Hotkeys,
    pub updater: Option<system::Updater>,
    pub focus: Focus,
    pub test_input: Option<R<NSTextView>>,
    pub pending: usize,
    worker: Worker,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    later: Vec<(Instant, Later)>,
    timer: Option<(f64, R<NSTimer>)>,
    notice_until: Instant,
    last_poll: Instant,
    last_refresh: Instant,
    pub watch: Option<(PathBuf, SystemTime, Tracker)>,
    pub watching: bool,
    pub last_scan: Instant,
    moving: Option<(Id, Point, Point)>,
    last_mouse: Point,
    hover: Option<(Id, Cmd)>,
    selected: Option<(Id, Cmd)>,
    pub shelf: Shelf,
    pub floats: HashMap<u64, Float>,
    pub editors: HashMap<u64, Editor>,
    pub movies: HashMap<u64, Movie>,
    pub capturing: bool,
    pub capture: Option<capture::Capture>,
}
impl Drop for App {
    fn drop(&mut self) {
        if let Some((_, timer)) = self.timer.take() {
            timer.invalidate()
        }
        self.keys.stop();
    }
}
impl App {
    pub fn start(hub: R<Hub>, isolated: bool, root: Option<PathBuf>) -> Result<Self> {
        let p = Prefs::load(isolated);
        if !isolated && p.dev && !p.debug && system::other_trial_running() {
            return Err(p.l(
                "旧版 Pastes 正在使用这份历史。请先保存编辑，右键点菜单栏的 Pastes 图标并退出旧版，再打开新版。",
                "Another Pastes trial is using this history. Save your edits, quit it from the Pastes menu bar icon, then open this version.",
            ).into());
        }
        let trace = trace::Trace::load(&p)?;
        let board = board::Board::open(isolated, trace.board.as_deref());
        let folder = match root.or_else(|| trace.root.clone()) {
            Some(f) => f,
            None => p.folder()?,
        };
        let (worker, snap) = Worker::start(
            folder.clone(),
            p.limit(ui::active_screen().visibleFrame().size.width),
        )?;
        if !isolated && !p.dev && trace.root.is_none() {
            system::recover_legacy(&folder)
        }
        let (tx, rx) = mpsc::channel();
        let now = Instant::now();
        let mut focus = Focus::default();
        if !isolated {
            focus.observe(ui::front(), std::process::id() as i32)
        }
        Ok(Self {
            hub,
            hooks: None,
            prefs: p,
            quit: false,
            history: panels::HistoryPanel::new(),
            settings: panels::Settings::new(),
            context: vec![],
            snap,
            board,
            trace,
            folder,
            thumbs: Default::default(),
            notice: String::new(),
            epoch: 0,
            source_click: None,
            presentation_epoch: 0,
            theme: Theme::current(),
            keys: hotkeys::Hotkeys::new(isolated)?,
            updater: None,
            focus,
            test_input: None,
            pending: 0,
            worker,
            tx,
            rx,
            later: vec![],
            timer: None,
            notice_until: now,
            last_poll: now,
            last_refresh: now,
            watch: None,
            watching: false,
            last_scan: now,
            moving: None,
            last_mouse: pt(-1., -1.),
            hover: None,
            selected: None,
            shelf: Shelf::new(),
            floats: HashMap::new(),
            editors: HashMap::new(),
            movies: HashMap::new(),
            capturing: false,
            capture: None,
        })
    }
    pub fn setup(&mut self) {
        self.hooks = Some(Hooks::install(&self.hub, &self.prefs));
        if self.prefs.isolated {
            self.timing();
            return;
        }
        self.trace.event("launch", self.focus.target, None);
        self.history.pinned = self.trace.paste;
        self.register();
        if let Some(problem) = self.snap.library_error.as_deref() {
            let title = self.prefs.l(
                "图片架暂不可用，剪贴板历史可继续使用",
                "Shelf unavailable. Clipboard history remains available.",
            );
            let help = self.prefs.l(
                "现有媒体文件已保留。请退出应用，检查或从备份恢复 CaptureLibrary 后重新启动。",
                "Existing files are preserved. Quit, check or restore CaptureLibrary from backup and reopen Pastes.",
            );
            system::alert(title, &format!("{help}\n\n{problem}"));
        }
        self.scan();
        if !self.prefs.dev {
            match system::Updater::start() {
                Ok(u) => self.updater = Some(u),
                Err(e) => self.error(e),
            };
            if !CGPreflightPostEventAccess() {
                CGRequestPostEventAccess();
            }
        }
        if self.prefs.dev {
            self.toggle_history(false)
        }
        self.timing();
    }
    pub fn external_destination(&self, path: &Path) -> bool {
        // Atomic replacement targets the directory entry. Resolve the directory,
        // including Finder aliases expanded by the save panel, before comparing.
        let Some(parent) = path.parent() else {
            return false;
        };
        match (parent.canonicalize(), self.folder.canonicalize()) {
            (Ok(p), Ok(root)) => !p.starts_with(root),
            _ => false,
        }
    }
    pub fn next(&mut self) -> u64 {
        self.epoch += 1;
        self.epoch
    }
    pub fn note(&mut self, s: impl Into<String>) {
        self.notice = s.into();
        self.notice_until = Instant::now() + Duration::from_secs(4);
        self.refresh()
    }
    pub fn error(&mut self, e: pastes::Error) {
        let msg = e.to_string();
        self.note(&msg);
        if self.prefs.isolated {
            return;
        }
        if self.editors.values().any(|e| e.win.visible()) {
            self.pause_overlay(true);
            system::alert("Pastes", &msg);
            self.pause_overlay(false);
        } else if !self.settings.win.visible() && !self.history.win.visible() {
            system::alert("Pastes", &msg);
        }
    }
    pub fn after(&mut self, ms: u64, f: impl FnOnce(&mut Self) + 'static) {
        self.later
            .push((Instant::now() + Duration::from_millis(ms), Box::new(f)))
    }
    pub fn queue<T: Send + 'static>(
        &mut self,
        refresh: bool,
        task: impl FnOnce(&mut Storage) -> Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T>) + Send + 'static,
    ) {
        let tx = self.tx.clone();
        let r = self.worker.submit(move |store| {
            let result = objc2::rc::autoreleasepool(|_| task(store));
            let snapshot = if refresh && result.is_ok() {
                Some(store.snapshot())
            } else {
                None
            };
            let _ = tx.send(Box::new(move |app| {
                if let Some(s) = snapshot {
                    match s {
                        Ok(snapshot) => {
                            app.history.invalidate();
                            app.snap = snapshot;
                            app.refresh()
                        }
                        Err(e) => app.error(e),
                    }
                }
                done(app, result);
            }));
        });
        if let Err(e) = r {
            self.error(e)
        } else {
            self.pending += 1;
        }
    }
    pub fn edit_data(&mut self, f: impl FnOnce(&mut Storage) -> Result<()> + Send + 'static) {
        self.queue(true, f, |a, r| {
            if let Err(e) = r {
                a.error(e)
            }
        })
    }
    pub fn refresh(&mut self) {
        if self.history.win.visible() {
            self.render_history()
        }
        if self.settings.win.visible() {
            self.settings
                .render(&self.prefs, self.updater.as_ref(), &self.notice)
        }
        if self.shelf.win.visible() {
            self.render_shelf()
        }
    }
    fn refresh_appearance(&mut self) {
        self.refresh();
        for ed in self.editors.values() {
            ed.render(&self.prefs);
        }
        for picture in self.floats.values() {
            picture.render(&self.prefs);
        }
        for movie in self.movies.values() {
            movie.render(&self.prefs);
        }
        if let Some(log) = &mut self.trace.zoom
            && log.win.visible()
        {
            log.render(&self.prefs);
        }
    }
    fn render_history(&mut self) {
        self.history
            .render(&self.prefs, &self.snap, &self.thumbs, &self.notice);
        for key in std::mem::take(&mut self.history.missing) {
            if self.thumbs.request(&key) {
                let q = key.clone();
                self.queue(
                    false,
                    move |s| match s.history.detail(&q)? {
                        Payload::Image(b) => thumbnail(&b, 144),
                        _ => Err("Not an image".into()),
                    },
                    move |app, r| app.thumbnail_done(key, r),
                )
            }
        }
    }
    pub fn thumbnail_done(&mut self, k: String, r: Result<Vec<u8>>) {
        self.thumbs
            .finish(k, r.ok().and_then(|bytes| board::image(&bytes)));
        if self.history.win.visible() {
            self.render_history()
        }
        if self.shelf.win.visible() {
            self.render_shelf()
        }
    }
    pub fn register(&mut self) {
        for i in 0..3 {
            if i == 1 && !self.prefs.enabled {
                continue;
            }
            if let Err(e) = self.keys.install(i, self.prefs.bindings[i]) {
                self.note(format!(
                    "{} {}",
                    self.prefs.l("快捷键不可用", "Shortcut unavailable"),
                    e
                ));
            }
        }
    }
    pub fn record(&mut self, index: Option<usize>) {
        self.keys.stop();
        self.settings.recording = index;
        runtime::recording(index.is_some());
        if index.is_none() {
            self.register()
        }
        self.refresh();
    }
    fn receive_key(&mut self, index: usize, b: Binding) {
        if b.code == 53 {
            self.record(None);
            return;
        }
        let err = match b.validate(&self.prefs.bindings, index) {
            Err(Conflict::Invalid) => Some(
                self.prefs
                    .l("请使用组合键或 F1–F20", "Use a modifier or F1–F20"),
            ),
            Err(Conflict::Reserved) => Some(self.prefs.l(
                "这是系统或编辑快捷键",
                "Reserved system or editing shortcut",
            )),
            Err(Conflict::Duplicate) => {
                Some(self.prefs.l("已用于其他功能", "Assigned to another action"))
            }
            Ok(()) => {
                if self.keys.install(index, b).is_err() {
                    Some(self.prefs.l("快捷键已被占用", "Shortcut already in use"))
                } else {
                    None
                }
            }
        };
        if let Some(error) = err {
            self.note(error)
        } else {
            self.prefs.bindings[index] = b;
            self.prefs.save();
            self.notice.clear();
        }
        self.record(None);
    }
    fn timing(&mut self) {
        if self.hooks.is_none() {
            return;
        }
        let interval = if self.capture.is_some() || self.shelf.animating() {
            1. / 60.
        } else if self.pending > 0
            || self
                .later
                .iter()
                .any(|(t, _)| *t < Instant::now() + Duration::from_millis(280))
            || !self.editors.is_empty()
            || !self.movies.is_empty()
            || self.shelf.win.visible()
            || self.history.win.visible()
            || self.settings.win.visible()
            || !self.floats.is_empty()
        {
            0.045
        } else {
            0.25
        };
        if self.timer.as_ref().is_none_or(|(i, _)| *i != interval) {
            if let Some((_, t)) = self.timer.take() {
                t.invalidate()
            }
            self.timer = Some((interval, self.hub.timer(interval)))
        }
    }
    pub fn tick(&mut self) {
        while let Ok(done) = self.rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            done(self);
        }
        let now = Instant::now();
        for (when, f) in std::mem::take(&mut self.later) {
            if when <= now {
                f(self)
            } else {
                self.later.push((when, f))
            }
        }
        if !self.notice.is_empty() && now >= self.notice_until {
            self.notice.clear();
            self.refresh()
        }
        if self.last_poll.elapsed() >= Duration::from_millis(125) {
            self.last_poll = now;
            self.poll()
        }
        if self.last_scan.elapsed() > Duration::from_millis(1470) {
            self.last_scan = now;
            self.scan()
        }
        if self.history.win.visible() && self.history.check_query() {
            self.render_history()
        }
        if self.last_refresh.elapsed() > Duration::from_secs(1) {
            self.last_refresh = now;
            let theme = Theme::current();
            if self.settings.win.visible() {
                self.settings.refresh_permissions(&self.prefs);
            }
            if self.history.win.visible()
                && self.history.needs_paste_access
                && !self.prefs.isolated
                && CGPreflightPostEventAccess()
            {
                self.history.needs_paste_access = false;
                self.notice.clear();
                self.render_history();
            }
            if theme != self.theme {
                self.theme = theme;
                self.refresh_appearance();
            } else if self.settings.win.visible() {
                self.settings
                    .render(&self.prefs, self.updater.as_ref(), &self.notice)
            }
        }
        let mouse = rp(NSEvent::mouseLocation());
        if mouse != self.last_mouse {
            self.last_mouse = mouse;
            let mut hover = None;
            for (id, w) in [
                (Id::History, &self.history.win),
                (Id::Settings, &self.settings.win),
            ] {
                if w.visible() && w.frame().contains(mouse) {
                    w.view.tooltip(w.local());
                    hover = w.view.hit(w.local()).map(|cmd| (id, cmd));
                }
            }
            if self.hover != hover {
                self.hover = hover;
                if self.history.win.visible() {
                    self.render_history()
                }
                if self.settings.win.visible() {
                    self.settings
                        .render(&self.prefs, self.updater.as_ref(), &self.notice)
                }
            }
        }
        self.tick_shelf();
        self.tick_editors();
        self.tick_movies();
        self.tick_floats();
        if let Some(log) = &mut self.trace.zoom {
            log.tick(&self.prefs)
        }
    }
    // Listening never writes back to the pasteboard. Both system copies and our
    // copy-only Finder service keep one ordered selection in history, even if
    // adding selected types to the shelf fails.
    fn record_files(
        store: &mut Storage,
        files: &FileSelection,
        prefs: &Prefs,
    ) -> Result<(Option<String>, Option<String>)> {
        store.history.add_files(files, prefs.history)?;
        let selected = files
            .items()
            .iter()
            .filter(|file| prefs.collect_file(file.kind));
        match store.library.link_files(selected, false) {
            Ok(last) => Ok((last, None)),
            Err(e) => Ok((None, Some(e.to_string()))),
        }
    }
    pub(super) fn remember_file_copy(&mut self, files: FileSelection, collect: bool) {
        // Board::commit marks the new changeCount as our own. Record it once
        // here, and never feed a shelf click back into shelf collection.
        let mut prefs = self.prefs.clone();
        prefs.enabled &= collect;
        let epoch = self.presentation_epoch;
        self.queue(
            true,
            move |s| Self::record_files(s, &files, &prefs),
            move |a, r| match r {
                Ok((Some(key), _)) if epoch == a.presentation_epoch => a.arrive(&key, None),
                Ok((_, Some(msg))) => a.note(msg),
                Err(e) => a.error(e),
                _ => (),
            },
        );
    }
    fn copy_finder_selection(&mut self, paths: Vec<PathBuf>) {
        self.focus.cancel();
        let request = self.board.request();
        self.queue(
            false,
            move |_| FileSelection::capture(paths),
            move |a, r| {
                if !a.board.current(request) {
                    return;
                }
                let Ok(files) = r else {
                    a.error(a.file_unavailable().into());
                    return;
                };
                match a
                    .board
                    .commit(request, Ok(board::Prepared::Files(files.clone())))
                {
                    Ok(Some(_)) => a.remember_file_copy(files, true),
                    Ok(None) => (),
                    Err(e) => a.error(e),
                }
            },
        );
    }
    pub(super) fn poll(&mut self) {
        let Some(value) = self.board.poll() else {
            return;
        };
        let limit = self.prefs.history;
        match value {
            board::Input::Ready(Payload::Text(s, r)) => {
                self.edit_data(move |store| store.history.add_text(&s, r.as_deref(), limit))
            }
            input => {
                let prefs = self.prefs.clone();
                let collect =
                    self.prefs.enabled && self.prefs.copied && self.snap.library_error.is_none();
                let title = self.prefs.l("复制的图片", "Copied image").to_owned();
                let origin = if collect && !self.prefs.isolated && input.may_be_image() {
                    source::Request::current(self.source_click.take())
                } else {
                    None
                };
                let presentation_epoch = self.presentation_epoch;
                self.queue(
                    true,
                    move |s| {
                        let bytes = match input.resolve()? {
                            Payload::Image(b) => b,
                            Payload::Files(files) => {
                                let (key, error) = Self::record_files(s, &files, &prefs)?;
                                return Ok((key, None, error));
                            }
                            Payload::Text(s0, r) => {
                                s.history.add_text(&s0, r.as_deref(), limit)?;
                                return Ok((None, None, None));
                            }
                        };
                        let image = board::decode(&bytes)?;
                        let from = origin.and_then(|o| {
                            o.resolve(pt(image.pixelsWide() as f64, image.pixelsHigh() as f64))
                        });
                        let data = board::as_png(&image)?;
                        if collect {
                            match s.save_image(&data, &title, Target::Copy, false, limit) {
                                Ok(key) => return Ok((Some(key), from, None)),
                                Err(e) => {
                                    s.history.add_image(&data, limit, false)?;
                                    return Ok((None, None, Some(e.to_string())));
                                }
                            }
                        }
                        s.history.add_image(&data, limit, false)?;
                        Ok((None, None, None))
                    },
                    move |app, r| match r {
                        Ok((Some(k), from, _)) if presentation_epoch == app.presentation_epoch => {
                            app.arrive(&k, from)
                        }
                        Ok((_, _, Some(msg))) => app.note(msg),
                        Err(e) => app.note(e.to_string()),
                        _ => {}
                    },
                )
            }
        }
    }
    pub fn toggle_history(&mut self, mouse: bool) {
        if self.history.win.visible() {
            self.history.win.hide();
            self.board.cancel_pending();
            self.focus.cancel();
            return;
        }
        self.focus.cancel();
        self.board.cancel_pending();
        self.focus.observe(ui::front(), std::process::id() as i32);
        // Opening history immediately after Finder’s context menu must not wait
        // for the next idle tick. Delayed providers remain pending until ready.
        self.poll();
        let anchor = self
            .hooks
            .as_ref()
            .map(|h| h.anchor())
            .unwrap_or_else(|| rr(ui::active_screen().visibleFrame()).center());
        self.history.needs_paste_access = !self.prefs.isolated && !CGPreflightPostEventAccess();
        // Measure the filtered history before positioning the window. This also
        // prevents a flash at the previous height on the first frame.
        self.render_history();
        self.history.show(mouse, anchor);
    }
    pub(super) fn file_unavailable(&self) -> &'static str {
        self.prefs
            .l("原项目不可用，请重新复制", "Item unavailable. Copy again.")
    }
    fn reveal_files(&mut self, key: String) {
        self.focus.cancel();
        let request = self.board.request();
        self.queue(
            false,
            move |s| {
                let Payload::Files(files) = s.history.detail(&key)? else {
                    return Err("Expected a file selection".into());
                };
                files.check_available()?;
                Ok(files)
            },
            move |a, result| {
                if !a.board.current(request) {
                    return;
                }
                match result {
                    Ok(files) if !a.prefs.isolated => {
                        let urls = NSArray::from_retained_slice(&board::urls(&files));
                        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
                    }
                    Ok(_) => (),
                    Err(_) => a.note(a.file_unavailable()),
                }
            },
        );
    }
    fn history_copy(&mut self, key: String, paste: bool) {
        // A pinned panel may stay open across app switches. Capture the current
        // destination now, never at the end of the asynchronous SQLite read.
        if paste && self.history.pinned && !self.prefs.isolated {
            self.focus.observe(ui::front(), std::process::id() as i32);
        }
        let intent = self.focus.begin();
        let target = intent.map(|i| i.pid);
        self.trace.event(
            if paste {
                "paste_requested"
            } else {
                "copy_requested"
            },
            target,
            None,
        );
        let request = self.board.request();
        let unavailable = self.file_unavailable();
        self.queue(
            false,
            move |s| {
                let payload = s.history.detail(&key)?;
                let files = matches!(payload, Payload::Files(_));
                board::Prepared::new(payload)
                    .map_err(|e| if files { unavailable.into() } else { e })
            },
            move |a, r| {
                if paste && intent.is_some_and(|i| !a.focus.current(i)) {
                    a.trace.event("paste_cancelled", target, None);
                    return;
                }
                let copied = match &r {
                    Ok(board::Prepared::Files(files)) if !paste => Some(files.clone()),
                    _ => None,
                };
                match a.board.commit(request, r) {
                    Err(e) => {
                        a.trace.event("copy_failed", target, None);
                        a.error(e)
                    }
                    Ok(None) => a.trace.event("copy_cancelled", target, None),
                    Ok(Some(g)) => {
                        a.trace.event("copy_written", target, Some(g));
                        if let Some(files) = copied {
                            a.remember_file_copy(files, false);
                            a.history.release_for_paste();
                            a.note(a.prefs.l(
                                "已复制文件 · 按 ⌘V 粘贴",
                                "Files copied · Press ⌘V to paste",
                            ));
                        } else if !paste || a.trace.board.is_some() {
                            a.note(a.prefs.l("已复制", "Copied"));
                        } else if let Some(intent) = intent {
                            a.start_paste(intent, g);
                        } else {
                            a.note(a.prefs.l(
                                "请先点目标输入框，再选择记录",
                                "Focus an input first, then choose the item.",
                            ));
                        }
                    }
                }
            },
        );
    }
}

use board::thumbnail;
impl App {
    pub fn event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Timer => self.tick(),
            Event::Press(id, cmd) => self.command(id, cmd)?,
            Event::Status(false) => self.toggle_history(false),
            Event::Status(true) => {
                let p = self.prefs.clone();
                self.hide_shelf();
                let mut entries = vec![
                    (p.l("剪贴板历史", "Clipboard history"), Cmd::History),
                    (p.l("框选截图", "Take a screenshot"), Cmd::Shot),
                    (p.l("显示或收起图片架", "Toggle capture shelf"), Cmd::Shelf),
                    (p.l("导入文件…", "Import files…"), Cmd::Import),
                    ("", Cmd::Noop),
                    (p.l("设置…", "Settings…"), Cmd::Settings),
                    (p.l("退出 Pastes", "Quit Pastes"), Cmd::Quit),
                ];
                if self.trace.zoom.is_some() {
                    entries.insert(4, (p.l("缩放实时日志", "Live zoom log"), Cmd::LogShow));
                }
                self.menu(Id::History, entries, None)
            }
            Event::Shortcut(n) => {
                if let Some(i) = self.keys.action(n)
                    && !self.capturing
                {
                    self.command(
                        Id::History,
                        [Cmd::History, Cmd::Shelf, Cmd::Shot][i].clone(),
                    )?
                }
            }
            Event::Menu(i) => {
                if let Some((id, cmd)) = self.context.get(i).cloned() {
                    self.command(id, cmd)?
                }
            }
            Event::Outside(right) => {
                self.focus.cancel();
                if !self.history.pinned && self.history.win.visible() {
                    self.board.cancel_pending();
                }
                self.source_click = (right && self.prefs.enabled && self.prefs.copied)
                    .then(|| (ui::front(), rp(NSEvent::mouseLocation()), Instant::now()));
                if !self.history.pinned {
                    self.history.win.hide();
                }
                self.deselect();
                if self.settings.recording.is_some() {
                    self.record(None)
                }
            }
            Event::Front(pid) => {
                self.focus.observe(pid, std::process::id() as i32);
                if pid != std::process::id() as i32 {
                    self.presentation_epoch = self.presentation_epoch.wrapping_add(1);
                    self.hide_shelf();
                    self.deselect();
                    if !self.history.pinned {
                        self.history.win.hide()
                    }
                    if self.settings.recording.is_some() {
                        self.record(None)
                    }
                }
            }
            Event::Space => {
                self.presentation_epoch = self.presentation_epoch.wrapping_add(1);
                self.source_click = None;
                self.board.cancel_pending();
                self.focus.cancel();
                self.hide_shelf();
                self.deselect();
                if !self.history.pinned {
                    self.history.win.hide()
                }
            }
            Event::Rescreen => {
                self.presentation_epoch = self.presentation_epoch.wrapping_add(1);
                self.hide_shelf();
                if self.history.win.visible() {
                    self.render_history();
                }
                self.update_limit(self.prefs.clone());
                if self.capturing {
                    self.close_editors()
                }
            }
            Event::Mouse(id, k, point, e) => self.mouse(id, k, point, &e)?,
            Event::Zoom(Id::Floating(id), d, p) => {
                let applied = self.zoom(id, d, p);
                if let Some(log) = &mut self.trace.zoom
                    && let Some(f) = self.floats.get(&id)
                {
                    log.sample(
                        id,
                        d,
                        f.zoom.scale,
                        if applied { "applied" } else { "ignored" },
                    );
                }
            }
            Event::Zoom(..) => {}
            Event::Import(paths, pin) => self.import_files(paths, pin),
            Event::CopyFiles(paths) => self.copy_finder_selection(paths),
            Event::Dragging(b) => {
                self.shelf.dropping = b;
                self.render_shelf()
            }
            Event::Dragged(op) => self.dragged(op),
            Event::Key(id, b) => self.key(id, b)?,
        }
        self.timing();
        Ok(())
    }
    fn mouse(&mut self, id: Id, k: Mouse, p: Point, event: &NSEvent) -> Result<()> {
        let k = if k == Mouse::Down
            && matches!(id, Id::History | Id::Shelf)
            && event
                .modifierFlags()
                .contains(NSEventModifierFlags::Control)
        {
            Mouse::Right
        } else {
            k
        };
        if matches!(k, Mouse::Down | Mouse::Right) {
            self.focus.cancel();
        }
        if k == Mouse::Down && !matches!(id, Id::Floating(_) | Id::ZoomLog) {
            self.deselect()
        }
        let delta = |v: f64| {
            if event.hasPreciseScrollingDeltas() {
                v
            } else {
                v * 14.
            }
        };
        let win = match id {
            Id::History => &self.history.win,
            Id::Settings => &self.settings.win,
            Id::ZoomLog => {
                let Some(log) = &mut self.trace.zoom else {
                    return Ok(());
                };
                if k == Mouse::Scroll {
                    log.scroll(delta(event.scrollingDeltaY()), &self.prefs);
                    return Ok(());
                }
                &log.win
            }
            Id::Shelf => return self.shelf_input(k, p, event),
            Id::Floating(n) => return self.float_input(n, k, p, event),
            Id::Editor(n) => return self.editor_input(n, k, p, event),
            Id::Movie(n) => return self.movie_input(n, k, p, event),
            _ => return Ok(()),
        };
        let command = win.view.hit(p);
        match k {
            Mouse::Move => win.view.tooltip(p),
            Mouse::Down => {
                self.selected = command.map(|c| (id, c));
                if self.selected.is_none() && p.y > win.bounds().h - 69. {
                    self.moving = Some((id, rp(NSEvent::mouseLocation()), win.frame().origin()))
                }
            }
            Mouse::Drag => {
                if let Some((target, initial, origin)) = self.moving
                    && id == target
                {
                    win.panel
                        .setFrameOrigin(np(origin + (rp(NSEvent::mouseLocation()) - initial)))
                }
            }
            Mouse::Up => {
                self.moving = None;
                if let Some((window, cmd)) = self.selected.take()
                    && window == id
                    && Some(&cmd) == command.as_ref()
                {
                    self.command(id, cmd)?
                }
            }
            Mouse::Right => {
                self.selected = None;
                if let Some(Cmd::Paste(key) | Cmd::CopyHistory(key)) = command {
                    let pref = self.prefs.clone();
                    let Some(item) = self.snap.history.iter().find(|i| i.id == key) else {
                        return Ok(());
                    };
                    let label = if item.files.is_some() {
                        pref.l("拷贝到剪贴板", "Copy to Clipboard")
                    } else {
                        pref.l("复制", "Copy")
                    };
                    let mut entries = vec![(label, Cmd::CopyHistory(key.clone()))];
                    if let Some(files) = &item.files {
                        let copy = if files.items().len() == 1 {
                            pref.l("复制路径", "Copy Path")
                        } else {
                            pref.l("复制全部路径", "Copy All Paths")
                        };
                        entries.push((
                            pref.l("粘贴到原应用", "Paste into previous app"),
                            Cmd::Paste(key.clone()),
                        ));
                        entries.push((
                            if files.items().len() > 1 {
                                pref.l("全部加入图片架", "Add All to Shelf")
                            } else {
                                pref.l("加入图片架", "Add to Shelf")
                            },
                            Cmd::AddFilesToShelf(key.clone()),
                        ));
                        entries.push((copy, Cmd::CopyPaths(key.clone())));
                        entries.push((
                            pref.l("在访达中显示", "Show in Finder"),
                            Cmd::RevealFiles(key.clone()),
                        ));
                        entries.push(("", Cmd::Noop));
                    }
                    let pin = if item.pinned {
                        pref.l("取消固定", "Unpin")
                    } else {
                        pref.l("固定", "Pin")
                    };
                    entries.push((pin, Cmd::PinHistory(key.clone())));
                    entries.push((pref.l("删除记录", "Delete Record"), Cmd::DeleteHistory(key)));
                    self.menu(id, entries, Some(rp(NSEvent::mouseLocation())))
                }
            }
            Mouse::Scroll => {
                let dy = delta(event.scrollingDeltaY());
                if id == Id::History {
                    self.history.scroll -= dy;
                    self.render_history()
                } else {
                    self.settings.scroll -= dy;
                    self.settings
                        .render(&self.prefs, self.updater.as_ref(), &self.notice)
                }
            }
        }
        Ok(())
    }
    fn key(&mut self, id: Id, b: Binding) -> Result<()> {
        if id == Id::History && self.history.check_query() {
            self.render_history()
        }
        if let Some(index) = self.settings.recording {
            self.receive_key(index, b);
            return Ok(());
        }
        if id == Id::Settings
            && b.mods == CMD
            && let Some(page) = panels::Page::shortcut(b.code)
        {
            return self.command(id, Cmd::SettingsPage(page));
        }
        let cmd = match (id, b.code, b.mods) {
            (Id::History, 53, _) if !self.history.query.is_empty() => Cmd::ClearSearch,
            (Id::History, 36 | 76, _) => self
                .history
                .first
                .as_ref()
                .and_then(|key| self.snap.history.iter().find(|i| &i.id == key))
                .map_or(Cmd::Noop, panels::history_action),
            (Id::Shelf, 51 | 117, _) => self
                .shelf
                .focus
                .clone()
                .map_or(Cmd::Noop, |k| Cmd::Remove(k, Remove::One)),
            (Id::Shelf, 8, CMD) => self.shelf.focus.clone().map_or(Cmd::Noop, Cmd::MediaCopy),
            (Id::Shelf, 6, CMD) => Cmd::Undo,
            (Id::Editor(n), _, _) => return self.editor_key(n, b),
            (Id::Floating(_), 53, _) => {
                self.deselect();
                return Ok(());
            }
            (Id::Floating(_), 13, CMD) => Cmd::Return,
            (Id::Floating(_), 8, CMD) => Cmd::CopyFloat,
            (_, 53, _) | (_, 13, CMD) => Cmd::Close,
            _ => Cmd::Noop,
        };
        self.command(id, cmd)
    }
    pub fn command(&mut self, id: Id, cmd: Cmd) -> Result<()> {
        let p = self.prefs.clone();
        let l = |zh: &'static str, en: &'static str| p.l(zh, en);
        match cmd {
            Cmd::History => self.toggle_history(true),
            Cmd::Quit => self.quit = true,
            Cmd::Settings => {
                self.focus.cancel();
                self.history.win.hide();
                self.hide_shelf();
                self.notice.clear();
                ui::activate();
                self.settings.refresh_permissions(&p);
                self.settings
                    .render(&p, self.updater.as_ref(), &self.notice);
                self.settings.win.show(true);
            }
            Cmd::SettingsPage(page) => {
                if self.settings.page != page {
                    if self.settings.recording.is_some() {
                        self.record(None);
                    }
                    self.settings.select(page);
                    self.notice.clear();
                    self.settings
                        .render(&p, self.updater.as_ref(), &self.notice);
                }
            }
            Cmd::Close => match id {
                Id::History => {
                    self.history.win.hide();
                    self.board.cancel_pending();
                    self.focus.cancel()
                }
                Id::Settings => {
                    if self.settings.recording.is_some() {
                        self.record(None)
                    }
                    self.settings.win.hide()
                }
                Id::Shelf => self.hide_shelf(),
                Id::Editor(_) => self.close_editors(),
                Id::Movie(n) => self.close_movie(n),
                Id::ZoomLog => {
                    if let Some(log) = &mut self.trace.zoom {
                        log.close()
                    }
                }
                _ => {}
            },
            Cmd::LogShow => {
                if let Some(log) = &mut self.trace.zoom {
                    log.show(&p)
                }
            }
            Cmd::LogClear => {
                if let Some(log) = &mut self.trace.zoom {
                    log.clear(&p)
                }
            }
            Cmd::LogCopy => {
                if let Some(log) = &self.trace.zoom
                    && !log.text().is_empty()
                {
                    self.board.write(&Payload::Text(log.text(), None))?;
                }
            }
            Cmd::KeepPanel => {
                self.history.pinned = !self.history.pinned;
                self.refresh()
            }
            Cmd::FocusSearch => self.history.focus_search(),
            Cmd::ClearSearch => {
                self.history.search.setStringValue(&ns(""));
                self.history.check_query();
                self.history.focus_search();
                self.refresh()
            }
            Cmd::Clear => {
                if self.snap.history.iter().any(|i| !i.pinned)
                    && system::confirm(
                        &p,
                        l("清除未固定的历史？", "Clear unpinned history?"),
                        l(
                            "已固定的记录、图片架和原文件不会改变。",
                            "Pinned records, shelf items and original files are kept.",
                        ),
                        l("清除", "Clear"),
                    )
                {
                    self.edit_data(|s| s.history.clear())
                }
            }
            Cmd::Paste(k) => self.history_copy(k, true),
            Cmd::CopyHistory(k) => self.history_copy(k, false),
            Cmd::AddFilesToShelf(k) => {
                self.focus.cancel();
                self.board.cancel_pending();
                if let Some(files) = self
                    .snap
                    .history
                    .iter()
                    .find(|i| i.id == k)
                    .and_then(|i| i.files.clone())
                {
                    self.add_shelf_files(files);
                }
            }
            Cmd::RevealFiles(k) => self.reveal_files(k),
            Cmd::CopyPaths(k) => {
                self.focus.cancel();
                if let Some(files) = self
                    .snap
                    .history
                    .iter()
                    .find(|item| item.id == k)
                    .and_then(|item| item.files.as_ref())
                {
                    self.board.write(&Payload::Text(files.path_text(), None))?;
                    self.note(l("已复制路径", "Copied paths"));
                }
            }
            Cmd::PinHistory(k) => self.edit_data(move |s| s.history.pin(&k)),
            Cmd::DeleteHistory(k) => self.edit_data(move |s| s.history.delete(&k)),
            Cmd::SolidPanels => {
                self.prefs.solid_panels = !p.solid_panels;
                self.prefs.save();
                self.refresh()
            }
            Cmd::Language => {
                self.prefs.en = !p.en;
                self.prefs.save();
                self.refresh_appearance()
            }
            Cmd::Login => {
                if !p.isolated {
                    system::toggle_login(&p)?;
                    self.refresh()
                }
            }
            Cmd::Record(i) => self.record(Some(i)),
            Cmd::ResetKeys => {
                self.keys.stop();
                let default = Binding::defaults(p.dev);
                let result = default
                    .into_iter()
                    .enumerate()
                    .try_for_each(|(i, k)| self.keys.install(i, k));
                if result.is_ok() {
                    self.prefs.bindings = default;
                    self.prefs.save()
                }
                self.record(None);
                result?;
            }
            Cmd::AutoPaste | Cmd::CapturePermission => {
                access::request(&p, cmd == Cmd::CapturePermission);
                self.settings.refresh_permissions(&p);
                self.history.needs_paste_access = !p.isolated && !self.settings.access.paste;
                self.refresh()
            }
            Cmd::RevealApp => access::reveal(&p),
            Cmd::Project => {
                if !p.isolated {
                    system::open_url(env!("CARGO_PKG_REPOSITORY"));
                }
            }
            Cmd::Update => {
                if let Some(u) = &self.updater {
                    u.check()
                } else if !p.isolated {
                    system::open_url(env!("CARGO_PKG_REPOSITORY"))
                }
            }
            Cmd::AutoUpdate => {
                if let Some(u) = &self.updater {
                    u.toggle();
                    self.refresh()
                }
            }
            Cmd::Toggle(key) => {
                match key {
                    system::COPIED => self.prefs.copied = !p.copied,
                    system::VIDEOS | system::FILES => {
                        let flag = if key == system::VIDEOS {
                            &mut self.prefs.videos
                        } else {
                            &mut self.prefs.files
                        };
                        *flag = !*flag;
                        if *flag && !p.enabled {
                            self.enable_shelf();
                            return Ok(());
                        }
                    }
                    system::HIDE => self.prefs.hide = !p.hide,
                    system::WATCH => self.prefs.watch = !p.watch,
                    system::ENABLED => {
                        self.prefs.enabled = !p.enabled;
                        if p.enabled {
                            self.hide_shelf()
                        }
                        self.record(None)
                    }
                    system::ADAPT => {
                        let mut new = p.clone();
                        new.adaptive = !p.adaptive;
                        self.update_limit(new);
                        return Ok(());
                    }
                    _ => {}
                }
                self.prefs.save();
                self.scan();
                self.refresh()
            }
            Cmd::SetHistory | Cmd::SetShelf => {
                let history = cmd == Cmd::SetHistory;
                let (title, initial) = if history {
                    (
                        l("历史记录上限，0 表示不限", "History limit, 0 for unlimited"),
                        p.history.to_string(),
                    )
                } else {
                    (
                        l("指定图片架保留数量", "Set capture shelf limit"),
                        p.shelf.to_string(),
                    )
                };
                if let Some(v) = system::input(&p, title, &initial, NSModalPanelWindowLevel) {
                    let Ok(value) = v.trim().parse::<i64>() else {
                        return Err(l("请输入整数", "Enter a whole number").into());
                    };
                    if value < 0 || (!history && value == 0) {
                        return Err(l("数量超出范围", "Invalid limit").into());
                    }
                    if history {
                        self.queue(
                            true,
                            move |s| s.history.limit(value),
                            move |a, r| match r {
                                Ok(()) => {
                                    a.prefs.history = value;
                                    a.prefs.save();
                                    a.refresh()
                                }
                                Err(e) => a.error(e),
                            },
                        )
                    } else {
                        let mut n = p.clone();
                        n.adaptive = false;
                        n.shelf = value as usize;
                        self.update_limit(n)
                    }
                }
            }
            Cmd::Purge => {
                if self.snap.hidden == 0 {
                    self.note(l("没有待清理的文件", "No removed files"))
                } else if system::confirm(
                    &p,
                    l(
                        "永久清理已移除的媒体？",
                        "Permanently delete removed media?",
                    ),
                    &format!(
                        "{} {}",
                        self.snap.hidden,
                        l(
                            "项，清理后不可撤销。外部原件不受影响。",
                            "items. This cannot be undone. Originals are kept."
                        )
                    ),
                    l("永久清理", "Delete permanently"),
                ) {
                    self.edit_data(|s| s.library.purge())
                }
            }
            Cmd::Shelf => {
                if !self.prefs.enabled {
                    self.enable_shelf()
                }
                if self.shelf.win.visible() {
                    self.hide_shelf()
                } else {
                    self.show_shelf(false)
                }
            }
            Cmd::Shot => self.begin_shot()?,
            Cmd::Import => {
                let files = system::choose_files();
                self.import_files(files, false)
            }
            Cmd::Noop => {}
            other => match id {
                Id::Editor(n) => self.editor_command(n, other)?,
                Id::Floating(n) => self.float_command(n, other)?,
                Id::Movie(n) => self.movie_command(n, other)?,
                _ => self.shelf_command(other)?,
            },
        }
        Ok(())
    }
    pub fn enable_shelf(&mut self) {
        if !self.prefs.enabled {
            self.prefs.enabled = true;
            self.prefs.save();
            self.register();
            self.scan();
            self.refresh()
        }
    }
    pub fn update_limit(&mut self, p: Prefs) {
        let limit = p.limit(ui::active_screen().visibleFrame().size.width);
        self.queue(
            true,
            move |s| s.library.set_limit(limit),
            move |app, result| match result {
                Ok(()) => {
                    app.prefs.adaptive = p.adaptive;
                    app.prefs.shelf = p.shelf;
                    app.prefs.save();
                    app.refresh()
                }
                Err(e) => app.error(e),
            },
        )
    }
}
