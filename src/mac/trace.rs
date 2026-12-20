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
        let t = panels::Palette::for_panels(Theme::current(), false);
        let b = self.win.bounds();
        let mut s = Scene::default();
        t.base(&mut s, b);
        let top = b.h - 51.;
        s.duck(rect(16., top - 1., 49., 40.), Duck::Head);
        s.text(
            rect(76., top, b.w - 240., 38.),
            p.l("缩放实时日志", "Live zoom log"),
            17.,
            0.38,
            t.ink,
        );
        for (offset, icon, cmd, title) in [
            (144., "trash", Cmd::LogClear, p.l("清空", "Clear")),
            (98., "doc.on.doc", Cmd::LogCopy, p.l("复制", "Copy")),
            (52., "xmark", Cmd::Close, p.l("关闭", "Close")),
        ] {
            let r = rect(b.w - offset, top, 38., 38.);
            if cmd == Cmd::LogCopy {
                s.sunny(r, 14., false);
                s.icon(r.inset(10.), icon, NAVY);
            } else {
                t.button(&mut s, r, false);
                s.icon(r.inset(11.), icon, t.ink);
            }
            s.hit(r, cmd, title);
        }
        let log = rect(14., 52., b.w - 28., top - 65.);
        t.surface(&mut s, log, 17.);
        let height = (log.h - 24.) / Self::ROWS as f64;
        let start = self.lines.len().saturating_sub(Self::ROWS + self.scroll);
        for (index, line) in self.lines.iter().skip(start).take(Self::ROWS).enumerate() {
            if index % 2 == 0 {
                s.fill(
                    rect(
                        log.x + 7.,
                        log.top() - 12. - (index + 1) as f64 * height,
                        log.w - 14.,
                        height,
                    ),
                    5.,
                    t.hover,
                );
            }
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
                t.ink,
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
        s.icon(rect(22., 17., 18., 18.), "waveform.path.ecg", t.accent);
        s.text(
            rect(50., 9., b.w - 72., 34.),
            count,
            12.5,
            0.24,
            t.secondary,
        );
        self.win.set_panel(s, t.theme.solid);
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
