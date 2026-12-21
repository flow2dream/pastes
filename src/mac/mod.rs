//! Native macOS frontend. All view state is confined to the AppKit thread.
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained as R,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;
use pastes::{
    Result,
    files::{FileKind, FileSelection},
    geometry::*,
    history::Payload,
    policy::*,
};
use std::path::{Path, PathBuf};
mod board;
mod hotkeys;
mod source;
fn mt() -> MainThreadMarker {
    MainThreadMarker::new().expect("AppKit main thread")
}
fn ns(s: &str) -> R<NSString> {
    NSString::from_str(s)
}
fn url(path: &Path) -> R<NSURL> {
    NSURL::fileURLWithPath(&ns(&path.to_string_lossy()))
}
fn path(url: &NSURL) -> Option<PathBuf> {
    if !url.isFileURL() {
        return None;
    }
    url.path().map(|s| PathBuf::from(s.to_string()))
}
fn nr(r: Rect) -> NSRect {
    NSRect::new(NSPoint::new(r.x, r.y), NSSize::new(r.w, r.h))
}
fn rr(r: NSRect) -> Rect {
    rect(r.origin.x, r.origin.y, r.size.width, r.size.height)
}
fn np(p: Point) -> NSPoint {
    NSPoint::new(p.x, p.y)
}
fn rp(p: NSPoint) -> Point {
    pt(p.x, p.y)
}
fn hotkey_pressed(serial: u32) {
    dispatch(Event::Shortcut(serial))
}
mod access;
mod diagnostics;
mod trace;
pub fn run() -> Result<()> {
    let mode = std::env::args_os().nth(1);
    let mode = mode.as_deref().and_then(|s| s.to_str());
    if mode == Some("--permission-status") {
        return access::report();
    }
    if matches!(mode, Some("--version" | "-V")) {
        println!("Pastes {} (Rust)", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if matches!(mode, Some("--help" | "-h")) {
        println!(
            "Pastes — macOS menu bar clipboard and capture shelf\n\n  pastes                     Run the menu bar app\n  pastes --self-test [DIR]   Run offline checks and render sample panels\n  pastes --integration-test  Test the isolated AppKit event loop\n  pastes --permission-status Print this bundle's live permission checks\n  pastes --version           Print the version"
        );
        return Ok(());
    }
    if mode == Some("--dev-iconset") {
        let src = std::env::args_os().nth(2).ok_or("Missing icon directory")?;
        let dest = std::env::args_os().nth(3).ok_or("Missing staging path")?;
        return diagnostics::dev_iconset(Path::new(&src), Path::new(&dest));
    } else if mode == Some("--self-test") {
        let app = NSApplication::sharedApplication(mt());
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        system::Updater::verify_bundle()?;
        hotkeys::check()?;
        board::check()?;
        let dir = std::env::args_os()
            .nth(2)
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(pastes::id()));
        diagnostics::panels(&dir)?;
        diagnostics::app(&dir)?;
        println!("Pastes checks passed. {}", dir.display());
    } else {
        runtime::run(mode == Some("--integration-test"))
    }
    Ok(())
}
mod draw;
mod duck;
use duck::{Duck, NAVY, SUN};
mod glass;
use draw::{BLACK, BLUE, Color, RED, Scene, Theme, WHITE};
#[derive(Debug, Clone, PartialEq)]
enum Cmd {
    History,
    SearchHistory,
    Settings,
    SettingsPage(panels::Page),
    Shelf,
    Shot,
    Quit,
    Close,
    KeepPanel,
    Clear,
    Paste(String),
    ReadHistory(String),
    ReadShelf(String),
    ReadAll,
    ReadMode(bool),
    CopyRead,
    IndexText,
    PastePlain(String),
    NewAt(PathBuf, &'static str),
    FinderSettings,
    TogglePicks,
    Pick(String, bool),
    SubmitPicks,
    SubmitPlain,
    CopyPicks,
    PinHistory(String),
    DeleteHistory(String),
    CopyHistory(String),
    AddFilesToShelf(String),
    CopyPaths(String),
    RevealFiles(String),
    FocusSearch,
    ClearSearch,
    Toggle(&'static str),
    Record(usize),
    SetHistory,
    CommitHistory(String),
    SetShelf,
    CommitShelf(String),
    ShelfMode,
    ChooseShelfMode(bool),
    ImageVisibility,
    ChooseImageVisibility(system::ImageVisibility),
    FinderHelp,
    RenameHelp,
    Import,
    Purge,
    AutoPaste,
    CapturePermission,
    RevealApp,
    Login,
    Update,
    Project,
    Language,
    ChooseLanguage(system::Language),
    SolidPanels,
    ResetKeys,
    AutoUpdate,
    Page(i32),
    Media(String),
    MediaCopy(String),
    RevealMedia(String),
    Float(String),
    MediaPin(String),
    Remove(String, pastes::library::Remove),
    Open(String),
    Edit(String),
    Export(String),
    Undo,
    Return,
    Destroy,
    CopyFloat,
    EditFloat,
    Tool(usize),
    MoreTools,
    AddRegion,
    RegionAxis,
    LastRegion,
    ReadPicture,
    ScreenText,
    SelectTextAll,
    CopyScreenText,
    ReviewText,
    EndText,
    Swatch(usize),
    Size(usize),
    TextAccept,
    TextCancel,
    TextSize(i8),
    TextChanged,
    TextFocus,
    Finish,
    Save,
    SaveCopy,
    Hold,
    Reselect,
    Delete,
    Redo,
    Trim,
    LogShow,
    LogClear,
    LogCopy,
    Noop,
}
mod create;
mod memo;
mod reader;
mod ui;
mod vision;
use ui::{Event, Id, Mouse, Window};
mod runtime;
use runtime::dispatch;
mod app;
use app::App;
mod system;
use system::Prefs;
mod batch;
mod panels;
mod paste;
mod shelf;
use shelf::Shelf;
mod floating;
use floating::Float;
mod movie;
use movie::Movie;
mod editor;
use editor::Editor;
mod capture;
