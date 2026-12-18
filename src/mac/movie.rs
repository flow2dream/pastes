//! AVKit's own trimming controls select the range. AVFoundation exports to a
//! fresh movie and reports completion through a channel, never touching UI off-main.
use super::*;
use block2::RcBlock;
use objc2_av_foundation::*;
use objc2_av_kit::*;
use objc2_core_media::{CMTime, CMTimeRange};
use std::{path::PathBuf, sync::mpsc};
#[allow(deprecated)]
pub fn playable(path: &Path) -> bool {
    // Local, regular file. This potentially blocking inspection runs on the worker.
    unsafe { AVURLAsset::assetWithURL(&url(path)).isPlayable() }
}
#[allow(deprecated)]
pub fn thumbnail(path: &Path) -> Result<Vec<u8>> {
    unsafe {
        let asset = AVURLAsset::assetWithURL(&url(path));
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(NSSize::new(420., 320.));
        let image = generator
            .copyCGImageAtTime_actualTime_error(CMTime::new(0, 600), std::ptr::null_mut())
            .map_err(|e| e.localizedDescription().to_string())?;
        board::as_png(&NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &image,
        ))
    }
}
struct Export {
    session: R<AVAssetExportSession>,
    destination: PathBuf,
    done: mpsc::Receiver<()>,
}
impl Export {
    fn start(asset: &AVAsset, range: CMTimeRange) -> Result<Self> {
        let destination = std::env::temp_dir().join(format!("Pastes-Trim-{}.mov", pastes::id()));
        let (tx, done) = mpsc::channel();
        // The immutable asset and session remain retained until the completion block fires.
        let session = unsafe {
            let s = AVAssetExportSession::exportSessionWithAsset_presetName(
                asset,
                AVAssetExportPresetPassthrough,
            )
            .ok_or("Unable to create export session")?;
            s.setTimeRange(range);
            s.setOutputFileType(AVFileTypeQuickTimeMovie);
            s.setOutputURL(Some(&url(&destination)));
            let cleanup = destination.clone();
            let block = RcBlock::new(move || {
                if tx.send(()).is_err() {
                    let _ = std::fs::remove_file(&cleanup);
                }
            });
            s.exportAsynchronouslyWithCompletionHandler(&block);
            s
        };
        Ok(Self {
            session,
            destination,
            done,
        })
    }
}
pub struct Movie {
    win: Window,
    player: R<AVPlayer>,
    view: R<AVPlayerView>,
    trimming: Option<mpsc::Receiver<bool>>,
    export: Option<Export>,
    ready: bool,
    failed: bool,
    floating: bool,
}
impl Drop for Movie {
    fn drop(&mut self) {
        unsafe {
            self.player.pause();
            self.view.setPlayer(None);
            if let Some(export) = self.export.take() {
                export.session.cancelExport();
                let _ = std::fs::remove_file(export.destination);
            }
        }
    }
}
const MEDIA_INSET: f64 = 10.;
const HEADER: f64 = 68.;
fn player_frame(b: Rect) -> Rect {
    rect(
        MEDIA_INSET,
        MEDIA_INSET,
        b.w - 2. * MEDIA_INSET,
        b.h - HEADER - MEDIA_INSET,
    )
}
impl Movie {
    pub(super) fn render(&self, p: &Prefs) {
        let mut s = Scene::default();
        let b = self.win.bounds();
        let t = Theme::current();
        t.panel(&mut s, b);
        let f = player_frame(b);
        s.tile(f.inset(-1.), 18., BLACK, WHITE.a(0.75), 1.3);
        let y = b.h - 57.;
        let close = rect(b.w - 56., y, 46., 46.);
        let action = rect(close.x - 150., y, 142., 46.);
        let title = rect(MEDIA_INSET, y, action.x - MEDIA_INSET - 8., 46.);
        s.capsule(title, t.card);
        s.disc(
            rect(title.x + 7., y + 7., 32., 32.),
            if self.floating { "pip" } else { "film" },
            BLUE,
        );
        s.text(
            rect(title.x + 49., y, title.w - 62., title.h),
            if self.floating {
                p.l("悬浮播放", "Floating player")
            } else {
                p.l("视频播放与裁剪", "Playback and trim")
            },
            15.,
            0.33,
            WHITE,
        );
        let enabled =
            self.ready && !self.failed && self.export.is_none() && self.trimming.is_none();
        let text = if self.failed {
            p.l("播放失败", "Failed")
        } else if self.export.is_some() {
            p.l("正在导出…", "Exporting…")
        } else if self.trimming.is_some() {
            p.l("裁剪中…", "Trimming…")
        } else if !self.ready {
            p.l("正在载入…", "Loading…")
        } else {
            p.l("裁剪为副本", "Trim a copy")
        };
        s.capsule(action, if enabled { t.control(true) } else { t.card });
        let icon = rect(action.x + 8., y + 8., 30., 30.);
        if enabled {
            s.disc(icon, "scissors", BLUE);
            s.hit(action, Cmd::Trim, text);
        } else {
            s.icon(
                icon.inset(6.),
                if self.failed {
                    "exclamationmark.triangle"
                } else {
                    "hourglass"
                },
                t.secondary,
            );
        }
        s.center(
            rect(action.x + 40., y, action.w - 50., action.h),
            text,
            13.,
            0.29,
            if enabled { WHITE } else { t.secondary },
        );
        s.capsule(close, t.card);
        s.icon(close.inset(14.), "xmark", WHITE);
        s.hit(close, Cmd::Close, p.l("关闭", "Close"));
        self.win.view.set(s)
    }
    pub(super) fn check_ui(&mut self, p: &Prefs, dir: &Path) -> Result<()> {
        assert!(p.isolated && !self.win.visible());
        let b = self.win.bounds();
        let f = rr(self.view.frame());
        assert_eq!(f, player_frame(b));
        assert!((f.w * 9. / 16. - f.h).abs() < 1.);
        assert!(self.win.view.rect(&Cmd::Trim).is_none());
        self.ready = true;
        self.render(p);
        for cmd in [Cmd::Close, Cmd::Trim] {
            let rect = self.win.view.rect(&cmd).expect("visible playback control");
            assert!(rect.y > f.top());
            assert_eq!(self.win.view.hit(rect.center()), Some(cmd));
        }
        self.win.snapshot(&dir.join(if self.floating {
            "movie-floating.png"
        } else {
            "movie.png"
        }))?;
        self.ready = false;
        self.render(p);
        Ok(())
    }
    fn trim(&mut self) -> Result<()> {
        if self.export.is_some() || self.trimming.is_some() {
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        self.trimming = Some(rx);
        unsafe {
            if !self.view.canBeginTrimming() {
                self.trimming = None;
                return Err("This video cannot be trimmed".into());
            }
            self.player.pause();
            let callback = RcBlock::new(move |r: AVPlayerViewTrimResult| {
                let _ = tx.send(r == AVPlayerViewTrimResult::OKButton);
            });
            self.view
                .beginTrimmingWithCompletionHandler(Some(&callback));
        }
        Ok(())
    }
    #[allow(deprecated)]
    fn export(&mut self) -> Result<()> {
        unsafe {
            let item = self
                .player
                .currentItem()
                .ok_or("Video no longer available")?;
            let duration = item.duration();
            let start = item.reversePlaybackEndTime();
            let end = item.forwardPlaybackEndTime();
            let start = if start.seconds().is_finite() {
                start
            } else {
                CMTime::new(0, 600)
            };
            let end = if end.seconds().is_finite() {
                end
            } else {
                duration
            };
            if !duration.seconds().is_finite()
                || start.seconds() < 0.
                || end.seconds() <= start.seconds()
                || end.seconds() > duration.seconds() + 0.0001
            {
                return Err("Invalid trim bounds".into());
            }
            self.export = Some(Export::start(
                &item.asset(),
                CMTimeRange::from_time_to_time(start, end),
            )?);
        }
        Ok(())
    }
    fn poll(&mut self, p: &Prefs) -> Result<Option<PathBuf>> {
        if !self.ready
            && !self.failed
            && let Some(item) = unsafe { self.player.currentItem() }
        {
            let status = unsafe { item.status() };
            if status == AVPlayerItemStatus::Failed {
                self.failed = true;
                self.render(p);
                return Err("Could not play movie".into());
            }
            if status == AVPlayerItemStatus::ReadyToPlay {
                self.ready = true;
                self.render(p)
            }
        }
        if let Some(confirm) = self.trimming.as_ref().and_then(|r| r.try_recv().ok()) {
            self.trimming = None;
            let result = if confirm { self.export() } else { Ok(()) };
            self.render(p);
            result?;
        }
        if self
            .export
            .as_ref()
            .is_some_and(|e| e.done.try_recv().is_ok())
        {
            let e = self.export.take().unwrap();
            self.render(p);
            if unsafe { e.session.status() } == AVAssetExportSessionStatus::Completed {
                return Ok(Some(e.destination));
            }
            let _ = std::fs::remove_file(e.destination);
            return Err(unsafe { e.session.error() }
                .map(|e| e.localizedDescription().to_string())
                .unwrap_or_else(|| "Movie export cancelled".into())
                .into());
        }
        Ok(None)
    }
}
impl App {
    pub fn open_movie(&mut self, file: &Path, floating: bool) -> Result<()> {
        let n = self.next();
        let screen = rr(ui::active_screen().visibleFrame());
        let max_width: f64 = if floating { 520. } else { 760. };
        let w = max_width
            .min(screen.w - 2. * MEDIA_INSET)
            .min((screen.h - HEADER - MEDIA_INSET) * 16. / 9.);
        let r = rect(
            0.,
            0.,
            w + 2. * MEDIA_INSET,
            (w * 9. / 16.).floor() + HEADER + MEDIA_INSET,
        )
        .at(screen.center());
        let win = Window::new(Id::Movie(n), r);
        let f = player_frame(win.bounds());
        let (player, view) = unsafe {
            let player = AVPlayer::playerWithURL(&url(file), mt());
            let view = AVPlayerView::initWithFrame(AVPlayerView::alloc(mt()), nr(f));
            view.setPlayer(Some(&player));
            view.setControlsStyle(if floating {
                AVPlayerViewControlsStyle::Floating
            } else {
                AVPlayerViewControlsStyle::Inline
            });
            (player, view)
        };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(17.);
            layer.setMasksToBounds(true);
        }
        win.view.addSubview(&view);
        let m = Movie {
            win,
            player,
            view,
            floating,
            trimming: None,
            export: None,
            ready: false,
            failed: false,
        };
        m.render(&self.prefs);
        if !self.prefs.isolated {
            if !floating {
                ui::activate()
            }
            m.win.show(!floating);
            unsafe { m.player.play() };
        }
        self.movies.insert(n, m);
        Ok(())
    }
    pub fn tick_movies(&mut self) {
        let mut results = vec![];
        for (i, m) in &mut self.movies {
            match m.poll(&self.prefs) {
                Ok(None) => {}
                r => results.push((*i, r)),
            }
        }
        for (i, r) in results {
            match r {
                Ok(Some(file)) => {
                    self.close_movie(i);
                    self.enable_shelf();
                    self.import_file(file, false, None, true)
                }
                Err(e) => {
                    if let Some(m) = self.movies.get(&i) {
                        m.render(&self.prefs)
                    }
                    self.error(e)
                }
                _ => {}
            }
        }
    }
    pub fn movie_input(&mut self, n: u64, k: Mouse, p: Point, e: &NSEvent) -> Result<()> {
        if k == Mouse::Down
            && let Some(m) = self.movies.get(&n)
        {
            if let Some(cmd) = m.win.view.hit(p) {
                return self.command(Id::Movie(n), cmd);
            }
            m.win.panel.performWindowDragWithEvent(e)
        }
        Ok(())
    }
    pub fn movie_command(&mut self, n: u64, c: Cmd) -> Result<()> {
        if c == Cmd::Trim
            && let Some(m) = self.movies.get_mut(&n)
        {
            m.trim()?;
            m.render(&self.prefs)
        }
        Ok(())
    }
    pub fn close_movie(&mut self, n: u64) {
        self.movies.remove(&n);
    }
}
/// Exercise the system decoder, thumbnail generator and the production export
/// session on a two-second synthetic greyscale clip. No capture or playback.
#[allow(deprecated)]
pub fn check(source: &Path) -> Result<PathBuf> {
    assert!(playable(source));
    let bitmap = board::decode(&thumbnail(source)?)?;
    assert_eq!((bitmap.pixelsWide(), bitmap.pixelsHigh()), (64, 64));
    // Only this test owns the source asset and waits on the completion channel.
    let asset = unsafe { AVURLAsset::assetWithURL(&url(source)) };
    let range = unsafe { CMTimeRange::from_time_to_time(CMTime::new(3, 10), CMTime::new(13, 10)) };
    let e = Export::start(&asset, range)?;
    e.done.recv_timeout(std::time::Duration::from_secs(20))?;
    if unsafe { e.session.status() } != AVAssetExportSessionStatus::Completed {
        let _ = std::fs::remove_file(e.destination);
        return Err("Synthetic movie export failed".into());
    }
    let seconds = unsafe {
        AVURLAsset::assetWithURL(&url(&e.destination))
            .duration()
            .seconds()
    };
    assert!(
        playable(&e.destination) && (seconds - 1.).abs() < 0.11,
        "Unexpected trim duration {seconds}"
    );
    Ok(e.destination)
}
