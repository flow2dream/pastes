//! ScreenCaptureKit freezes the pointer display for text selection or every
//! display for the capture editor before ordering any selection window.
//! Only a confirmed crop can leave memory. Framework callbacks return immutable
//! images through a channel without borrowing UI state or blocking the main loop.
use super::*;
use block2::RcBlock;
use objc2_core_foundation::{CFRetained, Type};
use objc2_core_graphics::{CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_screen_capture_kit::*;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
#[derive(Clone, Copy)]
struct Display {
    number: u32,
    rect: Rect,
    w: usize,
    h: usize,
}
pub struct Frame {
    pub rect: Rect,
    pub bitmap: R<NSBitmapImageRep>,
}
type Message = std::result::Result<(Rect, CFRetained<CGImage>), String>;
pub struct Capture {
    started: Instant,
    expected: usize,
    rx: mpsc::Receiver<Message>,
    frames: Vec<Frame>,
}
impl Capture {
    pub fn begin(pointer_display_only: bool) -> Result<Self> {
        if !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
            return Err(
                "请在系统设置中允许屏幕录制。 Allow screen recording in System Settings.".into(),
            );
        }
        let mut displays = vec![];
        let screens = if pointer_display_only {
            vec![ui::active_screen()]
        } else {
            ui::screens()
        };
        for s in screens {
            let display = s
                .deviceDescription()
                .objectForKey(&ns("NSScreenNumber"))
                .and_then(|n| n.downcast_ref::<NSNumber>().map(|n| n.unsignedIntValue()))
                .ok_or("No display ID")?;
            let rect = rr(s.frame());
            let scale = s.backingScaleFactor();
            displays.push(Display {
                number: display,
                rect,
                w: (rect.w * scale).round() as usize,
                h: (rect.h * scale).round() as usize,
            });
        }
        let expected = displays.len();
        if expected == 0 {
            return Err("Display unavailable".into());
        }
        let (tx, rx) = mpsc::channel::<Message>();
        // ScreenCaptureKit supplies borrowed objects to these blocks. Only owned
        // immutable image references and coordinates go back to the AppKit run loop.
        let completion = RcBlock::new(
            move |content: *mut SCShareableContent, error: *mut NSError| unsafe {
                let Some(content) = content.as_ref() else {
                    let _ = tx.send(Err(message(error)));
                    return;
                };
                for d in displays.iter().copied() {
                    let Some(display) = content
                        .displays()
                        .iter()
                        .find(|display| display.displayID() == d.number)
                    else {
                        let _ = tx.send(Err("Display configuration changed".to_string()));
                        return;
                    };
                    let config = SCStreamConfiguration::new();
                    config.setWidth(d.w);
                    config.setHeight(d.h);
                    config.setShowsCursor(false);
                    let filter = SCContentFilter::initWithDisplay_excludingWindows(
                        SCContentFilter::alloc(),
                        &display,
                        &NSArray::new(),
                    );
                    let tx = tx.clone();
                    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
                        let result = objc2::rc::autoreleasepool(|_| match image.as_ref() {
                            // CGImage is immutable and Send. Retain it across the callback,
                            // avoiding a full display encode/decode before the user selects a crop.
                            Some(i) => Ok((d.rect, i.retain())),
                            None => Err(message(error)),
                        });
                        let _ = tx.send(result);
                    });
                    SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
                        &filter,
                        &config,
                        Some(&handler),
                    );
                }
            },
        );
        unsafe {
            SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false,true,&completion)
        };
        Ok(Self {
            started: Instant::now(),
            expected,
            rx,
            frames: vec![],
        })
    }
    /// Drive the real capture receiver with synthetic screen images only.
    pub fn simulated(frames: Vec<Frame>) -> Result<Vec<Frame>> {
        let (tx, rx) = mpsc::channel();
        let expected = frames.len();
        for f in frames {
            let image = f.bitmap.CGImage().ok_or("Lost simulated display image")?;
            let image = Type::retain(&*image);
            let rect = f.rect;
            let sender = tx.clone();
            std::thread::spawn(move || sender.send(Ok((rect, image))))
                .join()
                .map_err(|_| "Simulated display callback stopped")?
                .map_err(|_| "Simulated display disconnected")?;
        }
        Self {
            started: Instant::now(),
            expected,
            rx,
            frames: Vec::new(),
        }
        .poll()?
        .ok_or_else(|| "Missing simulated display".into())
    }
    pub fn poll(&mut self) -> Result<Option<Vec<Frame>>> {
        while let Ok(result) = self.rx.try_recv() {
            let (rect, image) = result?;
            let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
            self.frames.push(Frame { rect, bitmap });
        }
        if self.frames.len() == self.expected {
            return Ok(Some(std::mem::take(&mut self.frames)));
        }
        if self.started.elapsed() > Duration::from_secs(15) {
            return Err("Screen capture timed out".into());
        }
        Ok(None)
    }
}
unsafe fn message(error: *mut NSError) -> String {
    unsafe { error.as_ref() }
        .map(|e| e.localizedDescription().to_string())
        .unwrap_or_else(|| "Unable to capture display".into())
}
