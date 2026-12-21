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
    pub paste_pending: bool,
    pub capture: bool,
    pub finder: create::FinderState,
}
impl Status {
    pub fn read(isolated: bool) -> Self {
        if isolated {
            return Self::default();
        }
        let paste = CGPreflightPostEventAccess();
        Self {
            paste,
            // Accessibility may already be granted while event posting is still
            // unavailable to this process. Do not report a working paste yet.
            paste_pending: !paste && source::accessibility_trusted(),
            capture: CGPreflightScreenCaptureAccess(),
            finder: create::finder_state(),
        }
    }
}

pub fn request(p: &Prefs, capture: bool) {
    if p.isolated {
        return;
    }
    // Access checks for inspecting accessibility elements and for sending
    // Cmd+V are different. Use the latter for automatic paste.
    let (open_settings, url) = if capture {
        (
            CGPreflightScreenCaptureAccess() || !CGRequestScreenCaptureAccess(),
            SCREEN_SETTINGS,
        )
    } else {
        (
            CGPreflightPostEventAccess()
                || source::accessibility_trusted()
                || !CGRequestPostEventAccess(),
            ACCESSIBILITY_SETTINGS,
        )
    };
    // An already granted card links directly to its system controls.
    if open_settings {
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
        "automaticPastePending": s.paste_pending,
        "screenCapture": s.capture,
        "finderExtension": match s.finder {
            create::FinderState::Running => "running",
            create::FinderState::Enabled => "enabled",
            create::FinderState::Disabled => "disabled",
            create::FinderState::Unknown => "unknown",
        },
        "finderExtensionEnabled": s.finder.enabled(),
    });
    println!("{output}");
    Ok(())
}
