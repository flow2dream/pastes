//! Only the running bundle can preflight its own grants. A same-named app in
//! System Settings can be a different signed executable.
use super::*;
use objc2_core_graphics::{
    CGPreflightPostEventAccess, CGPreflightScreenCaptureAccess, CGRequestPostEventAccess,
    CGRequestScreenCaptureAccess,
};

pub const SCREEN_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const ACCESSIBILITY_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    pub paste: bool,
    pub capture: bool,
}
impl Status {
    pub fn read(isolated: bool) -> Self {
        if isolated {
            return Self::default();
        }
        Self {
            paste: CGPreflightPostEventAccess(),
            capture: CGPreflightScreenCaptureAccess(),
        }
    }
}

pub fn request(p: &Prefs, capture: bool) {
    if p.isolated {
        return;
    }
    // Access checks for inspecting accessibility elements and for sending
    // Cmd+V are different. Use the latter for automatic paste.
    let (allowed, url) = if capture {
        (
            CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess(),
            SCREEN_SETTINGS,
        )
    } else {
        (
            CGPreflightPostEventAccess() || CGRequestPostEventAccess(),
            ACCESSIBILITY_SETTINGS,
        )
    };
    if !allowed {
        system::open_url(url);
    }
}
pub fn reveal(p: &Prefs) {
    if !p.isolated {
        let app = NSBundle::mainBundle().bundleURL();
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_slice(&[&*app]));
    }
}
/// For a LaunchServices launch with --permission-status only. No database,
/// clipboard, hotkey, permission request, input event or capture is opened.
pub fn report() -> Result<()> {
    let bundle = NSBundle::mainBundle();
    let identifier = bundle
        .bundleIdentifier()
        .ok_or("Use the signed .app through LaunchServices")?;
    let s = Status::read(false);
    let output = serde_json::json!({
        "bundle": identifier.to_string(),
        "path": bundle.bundlePath().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "automaticPaste": s.paste,
        "screenCapture": s.capture,
    });
    println!("{output}");
    Ok(())
}
