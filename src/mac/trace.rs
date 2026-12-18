//! Opt-in Dev diagnostics. Deliberately accepts event metadata only. The
//! clipboard payload, file paths, process names and images never enter logs.
use super::*;
use std::{
    collections::VecDeque,
    io::Write,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Trace {
    pub paste: bool,
    pub board: Option<String>,
    pub root: Option<PathBuf>,
    pub zoom: Option<ZoomLog>,
}
impl Trace {
    pub fn load(p: &Prefs) -> Result<Self> {
        let mut t = Self::default();
        if !cfg!(debug_assertions) || !p.dev || p.isolated {
            return Ok(t);
        }
        let on = |name: &str| std::env::var_os(name).is_some_and(|s| s == "1");
        if on("PASTES_DEBUG_PASTE") {
            t.paste = true;
            if let Some(name) = std::env::var_os("PASTES_DEBUG_PASTEBOARD") {
                let name = name
                    .to_str()
                    .filter(|s| debug_board(s))
                    .ok_or("Invalid debug pasteboard name")?;
                t.board = Some(name.to_owned());
            }
            t.root = std::env::var_os("PASTES_DEBUG_DATA_DIRECTORY")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
        }
        if on("PASTES_ZOOM_TRACE") {
            t.zoom = Some(ZoomLog::new());
        }
        Ok(t)
    }
    pub fn event(&self, event: &'static str, target: Option<i32>, generation: Option<isize>) {
        if self.paste {
            let line = serde_json::json!({"event":event, "timestamp":pastes::now(), "pid":std::process::id(),
                "targetPID":target, "generation":generation});
            let _ = writeln!(std::io::stdout().lock(), "{line}");
        }
    }
}

/// A non-key panel. Repaint in batches, and retain only the most recent 1,000
/// gestures. No background recording while closed and no automatic log files.
pub struct ZoomLog {
    pub win: Window,
    lines: VecDeque<String>,
    origin: Instant,
    rendered: Instant,
    count: usize,
    scroll: usize,
    dirty: bool,
    recording: bool,
}
impl ZoomLog {
    const ROWS: usize = 15;
    fn new() -> Self {
        let frame = rr(ui::active_screen().visibleFrame()).inset(12.);
        let r = rect(frame.right() - 548., frame.top() - 414., 548., 414.).inside(frame);
        let now = Instant::now();
        Self {
            win: Window::new(Id::ZoomLog, r),
            lines: VecDeque::new(),
            origin: now,
            rendered: now,
            count: 0,
            scroll: 0,
            dirty: false,
            recording: false,
        }
    }
    pub fn show(&mut self, p: &Prefs) {
        self.recording = true;
        self.render(p);
        if !p.isolated {
            self.win.show(false);
        }
    }
    pub fn close(&mut self) {
        self.recording = false;
        self.win.hide();
    }
    pub fn clear(&mut self, p: &Prefs) {
        self.count = 0;
        self.scroll = 0;
        self.lines.clear();
        self.render(p)
    }
    pub fn text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
    pub fn sample(&mut self, n: u64, delta: f64, scale: f64, status: &'static str) {
        if !self.recording {
            return;
        }
        if self.lines.len() >= 1000 {
            self.lines.pop_front();
        }
        self.count += 1;
        self.lines.push_back(format!(
            "+{:.3} s     #{}      Δ {:+.5}      {:.1}%      {}",
            self.origin.elapsed().as_secs_f64(),
            n,
            delta,
            scale * 100.,
            status
        ));
        if self.scroll > 0 {
            self.scroll = (self.scroll + 1).min(self.lines.len().saturating_sub(Self::ROWS));
        }
        self.dirty = true;
    }
    pub fn tick(&mut self, p: &Prefs) {
        if self.recording && self.dirty && self.rendered.elapsed() >= Duration::from_millis(200) {
            self.render(p)
        }
    }
    pub fn scroll(&mut self, delta: f64, p: &Prefs) {
        self.scroll = self
            .scroll
            .saturating_add_signed(delta.round() as isize)
            .min(self.lines.len().saturating_sub(Self::ROWS));
        self.render(p)
    }
    pub(super) fn render(&mut self, p: &Prefs) {
        let t = Theme::current();
        let b = self.win.bounds();
        let mut s = Scene::default();
        t.panel(&mut s, b);
        let top = b.h - 57.;
        let title = rect(13., top, b.w - 177., 44.);
        s.capsule(title, t.card);
        s.disc(
            rect(title.x + 6., top + 6., 32., 32.),
            "waveform.path.ecg",
            BLUE,
        );
        s.text(
            rect(title.x + 48., top, title.w - 64., title.h),
            p.l("缩放实时日志", "Live zoom log"),
            16.,
            0.37,
            WHITE,
        );
        for (offset, icon, cmd, title) in [
            (161., "trash", Cmd::LogClear, p.l("清空", "Clear")),
            (109., "doc.on.doc", Cmd::LogCopy, p.l("复制", "Copy")),
            (57., "xmark", Cmd::Close, p.l("关闭", "Close")),
        ] {
            let r = rect(b.w - offset, top, 44., 44.);
            s.capsule(r, t.card);
            s.icon(r.inset(13.), icon, WHITE);
            s.hit(r, cmd, title);
        }
        let log = rect(13., 59., b.w - 26., top - 69.);
        s.glass(log, 28., t.badge());
        let height = (log.h - 24.) / Self::ROWS as f64;
        let start = self.lines.len().saturating_sub(Self::ROWS + self.scroll);
        for (index, line) in self.lines.iter().skip(start).take(Self::ROWS).enumerate() {
            s.text(
                rect(
                    log.x + 18.,
                    log.top() - 12. - (index + 1) as f64 * height,
                    log.w - 36.,
                    height,
                ),
                line,
                12.,
                0.,
                WHITE,
            );
        }
        if self.lines.is_empty() {
            s.center(
                rect(0., 0., b.w, 42.).at(b.center()),
                p.l("请选中悬浮图并捏合", "Select a floating image and pinch"),
                14.,
                0.,
                t.secondary,
            );
        }
        let count = format!(
            "{} {}  ·  {} {}",
            p.l("手势", "Samples"),
            self.count,
            p.l("保留", "Retained"),
            self.lines.len()
        );
        let footer = rect(13., 13., draw::text_width(&count, 12., 0.23) + 34., 36.);
        s.capsule(footer, t.badge());
        s.center(footer, count, 12., 0.23, WHITE);
        self.win.view.set(s);
        self.dirty = false;
        self.rendered = Instant::now();
    }
}
pub fn check(p: &Prefs, dir: &Path) -> Result<()> {
    assert!(p.isolated);
    let t = Trace::load(p)?;
    assert!(t.root.is_none() && t.board.is_none() && t.zoom.is_none() && !t.paste);
    let mut log = ZoomLog::new();
    assert!(!log.win.panel.canBecomeKeyWindow());
    log.show(p);
    for n in 0..1010 {
        log.sample(n, 0.25, 1.25, "applied");
    }
    log.scroll(4000., p);
    log.win.snapshot(&dir.join("zoom-log.png"))?;
    assert_eq!(log.lines.len(), 1000);
    assert_eq!(log.scroll, 985);
    assert!(log.lines[0].contains("#10 "));
    assert!(log.text().ends_with("applied"));
    log.clear(p);
    log.close();
    log.sample(1, 0.3, 1.3, "applied");
    assert!(log.lines.is_empty() && !log.win.visible());
    println!("Isolated diagnostics, non-key log, retention, scrolling and pause passed");
    Ok(())
}
