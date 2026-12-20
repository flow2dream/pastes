//! Platform preferences, system panels, login service and release-only Sparkle.
use super::*;
use objc2::runtime::AnyClass;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use pastes::library::Limit;
use std::ffi::c_void;
const SOLID_PANELS: &str = "solidPanels";
pub const ENABLED: &str = "captureShelfEnabled";
pub const WATCH: &str = "captureWatchScreenshots";
pub const COPIED: &str = "captureCopiedImages";
pub const VIDEOS: &str = "captureCopiedVideos";
pub const FILES: &str = "captureCopiedFiles";
pub const HIDE: &str = "captureHideImagesInHistory";
pub const ADAPT: &str = "captureAdaptiveRetention";
pub const PRODUCTION: &str = "com.pastes.app.pastes";
pub const DEV: &str = "com.pastes.app.pastes.dev";
pub const RUST_TRIAL: &str = "com.pastes.app.pastes.rust";
pub const RUST_DEBUG: &str = "com.pastes.app.pastes.rust.debug";
const VERSIONED_TRIAL: &str = "com.pastes.app.pastes.rust.trial.";

/// Trial releases have distinct privacy entries but one preference domain.
/// Never open that domain from tests, debug builds or the production app.
fn defaults(isolated: bool) -> R<NSUserDefaults> {
    if !isolated
        && NSBundle::mainBundle()
            .bundleIdentifier()
            .is_some_and(|id| id.to_string().starts_with(VERSIONED_TRIAL))
    {
        let shared =
            NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&ns(RUST_TRIAL)))
                .unwrap_or_else(NSUserDefaults::standardUserDefaults);
        shared.addSuiteNamed(&ns(DEV));
        return shared;
    }
    NSUserDefaults::standardUserDefaults()
}

pub fn other_trial_running() -> bool {
    let own = std::process::id() as i32;
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .any(|app| {
            app.processIdentifier() != own
                && !app.isTerminated()
                && app.bundleIdentifier().is_some_and(|id| {
                    let id = id.to_string();
                    id == DEV || id == RUST_TRIAL || id.starts_with(VERSIONED_TRIAL)
                })
        })
}

#[derive(Clone)]
pub struct Prefs {
    pub en: bool,
    pub solid_panels: bool,
    pub history: i64,
    pub shelf: usize,
    pub enabled: bool,
    pub watch: bool,
    pub copied: bool,
    pub videos: bool,
    pub files: bool,
    pub hide: bool,
    pub adaptive: bool,
    pub bindings: [Binding; 3],
    pub dev: bool,
    pub debug: bool,
    pub isolated: bool,
}
impl Prefs {
    pub fn load(isolated: bool) -> Self {
        let id = NSBundle::mainBundle()
            .bundleIdentifier()
            .map(|s| s.to_string());
        let dev = isolated || id.as_deref() != Some(PRODUCTION);
        let debug = id.as_deref() == Some(RUST_DEBUG) || (id.is_none() && cfg!(debug_assertions));
        let defaults = defaults(isolated);
        let int = |key: &str, d: isize| {
            if isolated || defaults.objectForKey(&ns(key)).is_none() {
                d
            } else {
                defaults.integerForKey(&ns(key))
            }
        };
        let flag = |key: &str, d: bool| int(key, d as isize) != 0;
        let mut bindings = Binding::defaults(dev);
        for (i, key) in bindings.iter_mut().enumerate() {
            key.code = int(&format!("{}_keyCode", PREFIX[i]), key.code as isize) as u32;
            key.mods = int(&format!("{}_modifiers", PREFIX[i]), key.mods as isize) as u32;
        }
        let en = !isolated
            && defaults
                .stringForKey(&ns("appLanguage"))
                .is_some_and(|s| s.to_string() == "en");
        Self {
            en,
            dev,
            debug,
            isolated,
            bindings,
            solid_panels: flag(SOLID_PANELS, false),
            history: int("maxClipboardItems", 20).max(0) as i64,
            shelf: int("captureMaximumItems", 20).max(0) as usize,
            enabled: flag(ENABLED, false),
            watch: flag(WATCH, false),
            copied: flag(COPIED, true),
            videos: flag(VIDEOS, false),
            files: flag(FILES, false),
            hide: flag(HIDE, true),
            adaptive: flag(ADAPT, false),
        }
    }
    pub fn save(&self) {
        if self.isolated {
            return;
        }
        let d = defaults(self.isolated);
        unsafe {
            d.setObject_forKey(
                Some(&*ns(if self.en { "en" } else { "zh_CN" })),
                &ns("appLanguage"),
            )
        };
        d.setInteger_forKey(self.history as isize, &ns("maxClipboardItems"));
        d.setInteger_forKey(self.shelf as isize, &ns("captureMaximumItems"));
        for (key, b) in [
            (SOLID_PANELS, self.solid_panels),
            (ENABLED, self.enabled),
            (WATCH, self.watch),
            (COPIED, self.copied),
            (VIDEOS, self.videos),
            (FILES, self.files),
            (HIDE, self.hide),
            (ADAPT, self.adaptive),
        ] {
            d.setBool_forKey(b, &ns(key))
        }
        for (i, b) in self.bindings.iter().enumerate() {
            d.setInteger_forKey(b.code as isize, &ns(&format!("{}_keyCode", PREFIX[i])));
            d.setInteger_forKey(b.mods as isize, &ns(&format!("{}_modifiers", PREFIX[i])));
        }
    }
    pub fn collect_file(&self, kind: FileKind) -> bool {
        self.enabled
            && match kind {
                FileKind::Video => self.videos,
                // Multiple Finder images are a file group. Never turn the group into bitmaps.
                _ => self.files,
            }
    }
    pub fn limit(&self, width: f64) -> Limit {
        Limit {
            count: if self.adaptive {
                ShelfLayout::capacity(width)
            } else {
                self.shelf
            },
            including_pins: self.adaptive,
        }
    }
    pub fn l<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        if self.en { en } else { zh }
    }
    pub fn display_name(&self) -> &'static str {
        if self.debug {
            "Pastes Rust Debug"
        } else if self.dev {
            concat!("Pastes Rust ", env!("CARGO_PKG_VERSION"))
        } else {
            "Pastes"
        }
    }
    pub fn folder(&self) -> Result<PathBuf> {
        let home = std::env::var_os("HOME").ok_or("Missing home directory")?;
        Ok(PathBuf::from(home)
            .join("Library/Application Support")
            .join(if self.debug {
                RUST_DEBUG
            } else if self.dev {
                DEV
            } else {
                PRODUCTION
            }))
    }
}
pub fn open_url(s: &str) {
    if let Some(u) = NSURL::URLWithString(&ns(s)) {
        NSWorkspace::sharedWorkspace().openURL(&u);
    }
}
fn duck_alert(pose: Duck) -> R<NSAlert> {
    let alert = NSAlert::new(mt());
    // SAFETY: NSAlert requires a non-null, retained AppKit image.
    unsafe {
        alert.setIcon(Some(&pose.image()));
    }
    alert
}
pub fn alert(title: &str, message: &str) {
    let a = duck_alert(Duck::Look);
    a.setMessageText(&ns(title));
    a.setInformativeText(&ns(message));
    a.runModal();
}
pub fn confirm(p: &Prefs, title: &str, message: &str, action: &str) -> bool {
    let a = duck_alert(Duck::Look);
    a.setMessageText(&ns(title));
    a.setInformativeText(&ns(message));
    a.addButtonWithTitle(&ns(p.l("取消", "Cancel")));
    a.addButtonWithTitle(&ns(action));
    a.runModal() == 1001
}
pub fn input(p: &Prefs, title: &str, initial: &str, level: NSWindowLevel) -> Option<String> {
    let a = duck_alert(Duck::Head);
    a.window().setLevel(level);
    a.setMessageText(&ns(title));
    let field = NSTextField::initWithFrame(NSTextField::alloc(mt()), nr(rect(0., 0., 320., 30.)));
    field.setBezeled(true);
    field.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
    field.setFont(Some(&NSFont::systemFontOfSize_weight(14., 0.12)));
    field.setAccessibilityLabel(Some(&ns(title)));
    field.setStringValue(&ns(initial));
    a.setAccessoryView(Some(&field));
    a.addButtonWithTitle(&ns(p.l("确定", "OK")));
    a.addButtonWithTitle(&ns(p.l("取消", "Cancel")));
    a.window().setInitialFirstResponder(Some(&field));
    unsafe { field.selectText(None) };
    (a.runModal() == 1000).then(|| field.stringValue().to_string())
}
pub fn choose_files() -> Vec<PathBuf> {
    ui::activate();
    let panel = NSOpenPanel::openPanel(mt());
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(true);
    panel.setAllowsMultipleSelection(true);
    panel.setCanChooseFiles(true);
    if panel.runModal() != 1 {
        return vec![];
    }
    panel.URLs().iter().filter_map(|u| path(&u)).collect()
}
pub fn destination(name: &str) -> Option<PathBuf> {
    ui::activate();
    let panel = NSSavePanel::savePanel(mt());
    panel.setNameFieldStringValue(&ns(name));
    panel.setCanCreateDirectories(true);
    if let Some(ext) = Path::new(name).extension().and_then(|x| x.to_str()) {
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[ns(ext)])));
    }
    if panel.runModal() != 1 {
        return None;
    }
    panel.URL().and_then(|u| path(&u))
}
pub fn login_status() -> (bool, bool) {
    let v = unsafe { SMAppService::mainAppService().status() };
    (
        v == SMAppServiceStatus::Enabled,
        v == SMAppServiceStatus::RequiresApproval,
    )
}
pub fn toggle_login(p: &Prefs) -> Result<()> {
    let (enabled, pending) = login_status();
    if pending {
        let alert = duck_alert(Duck::Look);
        alert.setMessageText(&ns(p.l("登录项等待批准", "Login item awaiting approval")));
        for title in [
            p.l("打开系统设置", "Open System Settings"),
            p.l("取消启动请求", "Withdraw request"),
            p.l("返回", "Back"),
        ] {
            alert.addButtonWithTitle(&ns(title));
        }
        match alert.runModal() {
            1000 => {
                unsafe { SMAppService::openSystemSettingsLoginItems() };
                return Ok(());
            }
            1001 => {}
            _ => return Ok(()),
        }
    }
    let s = unsafe { SMAppService::mainAppService() };
    let r = unsafe {
        if enabled || pending {
            s.unregisterAndReturnError()
        } else {
            s.registerAndReturnError()
        }
    };
    r.map_err(|e| e.localizedDescription().to_string().into())
}
/// The app's production bundle contains the pinned and signed framework. Never
/// load a framework from the current working directory, an env var, or user data.
pub struct Updater {
    controller: R<AnyObject>,
}
impl Updater {
    pub fn verify_bundle() -> Result<()> {
        let bundle = NSBundle::mainBundle();
        let Some(identifier) = bundle.bundleIdentifier() else {
            return Ok(());
        };
        if identifier.to_string() != PRODUCTION {
            return Ok(());
        }
        let class = Self::load_controller()?;
        for action in [
            sel!(initWithStartingUpdater:updaterDelegate:userDriverDelegate:),
            sel!(updater),
            sel!(checkForUpdates:),
        ] {
            if class.instance_method(action).is_none() {
                return Err("Sparkle controller interface mismatch".into());
            }
        }
        let updater = AnyClass::get(c"SPUUpdater").ok_or("Missing Sparkle updater")?;
        for action in [
            sel!(automaticallyChecksForUpdates),
            sel!(setAutomaticallyChecksForUpdates:),
        ] {
            if updater.instance_method(action).is_none() {
                return Err("Sparkle updater interface mismatch".into());
            }
        }
        println!(
            "Production Sparkle framework and selectors verified without starting update checks"
        );
        Ok(())
    }
    fn load_controller() -> Result<&'static AnyClass> {
        let b = NSBundle::mainBundle();
        let path = format!("{}/Contents/Frameworks/Sparkle.framework", b.bundlePath());
        let framework = NSBundle::bundleWithPath(&ns(&path)).ok_or("Sparkle is missing")?;
        unsafe { framework.loadAndReturnError() }
            .map_err(|e| e.localizedDescription().to_string())?;
        AnyClass::get(c"SPUStandardUpdaterController").ok_or_else(|| "Updater unavailable".into())
    }
    pub fn start() -> Result<Self> {
        let class = Self::load_controller()?;
        // Signatures mirror the public SPUStandardUpdaterController.h API.
        unsafe {
            let allocated: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            let controller: R<AnyObject> = msg_send![allocated,initWithStartingUpdater:true,updaterDelegate:None::<&AnyObject>,userDriverDelegate:None::<&AnyObject>];
            Ok(Self { controller })
        }
    }
    fn updater(&self) -> R<AnyObject> {
        unsafe { msg_send![&*self.controller, updater] }
    }
    pub fn auto(&self) -> bool {
        unsafe { msg_send![&*self.updater(), automaticallyChecksForUpdates] }
    }
    pub fn toggle(&self) {
        unsafe {
            let _: () = msg_send![&*self.updater(),setAutomaticallyChecksForUpdates:!self.auto()];
        }
    }
    pub fn check(&self) {
        unsafe {
            let _: () = msg_send![&*self.controller,checkForUpdates:None::<&AnyObject>];
        }
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFPreferencesCopyAppValue(key: *const NSString, domain: *const NSString) -> *mut AnyObject;
    fn CFPreferencesSetAppValue(
        key: *const NSString,
        value: *const c_void,
        domain: *const NSString,
    );
    fn CFPreferencesAppSynchronize(domain: *const NSString) -> u8;
}
fn sys_read(key: &str) -> Option<R<AnyObject>> {
    // Property lists are toll-free bridged to Foundation. Copy transfers +1.
    unsafe {
        R::from_raw(CFPreferencesCopyAppValue(
            &*ns(key),
            &*ns("com.apple.screencapture"),
        ))
    }
}
pub fn screenshot_folder() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    unsafe {
        CFPreferencesAppSynchronize(&*ns("com.apple.screencapture"));
    }
    let path = sys_read("location-screenshot")
        .or_else(|| sys_read("location"))
        .and_then(|x| x.downcast_ref::<NSString>().map(ToString::to_string));
    Some(match path {
        Some(s) if s.starts_with("~/") => home.join(&s[2..]),
        Some(s) => PathBuf::from(s),
        None => home.join("Desktop"),
    })
}
/// Recover only values still matching the retired capture-redirection journal.
pub fn recover_legacy(root: &Path) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = ns("captureInboxSnapshot.v1");
    let Some(journal) = defaults.dictionaryForKey(&key) else {
        return;
    };
    let folder = root.join("CaptureInbox");
    let inbox = folder.to_string_lossy();
    let domain = ns("com.apple.screencapture");
    let all = [
        "location",
        "location-screenshot",
        "location-screenrecording",
    ]
    .iter()
    .all(|k| {
        sys_read(k).is_some_and(|x| {
            x.downcast_ref::<NSString>()
                .is_some_and(|s| s.to_string() == inbox)
        })
    });
    for name in [
        "location",
        "location-screenshot",
        "location-screenrecording",
        "target",
        "target-screenshot",
        "target-screenrecording",
        "show-thumbnail",
    ] {
        if !name.starts_with("location") && !all {
            continue;
        }
        let Some(current) = sys_read(name) else {
            continue;
        };
        let matches = if name == "show-thumbnail" {
            current
                .downcast_ref::<NSNumber>()
                .is_some_and(|n| !n.boolValue())
        } else {
            current.downcast_ref::<NSString>().is_some_and(|s| {
                s.to_string()
                    == if name.starts_with("location") {
                        &*inbox
                    } else {
                        "file"
                    }
            })
        };
        if !matches {
            continue;
        }
        let Some(entry) = journal.objectForKey(&ns(name)) else {
            continue;
        };
        let Some(d) = entry.downcast_ref::<NSDictionary>() else {
            continue;
        };
        let exists = d
            .objectForKey(&ns("exists"))
            .and_then(|x| x.downcast_ref::<NSNumber>().map(|n| n.boolValue()));
        let old = match exists {
            Some(true) => {
                let Some(v) = d.objectForKey(&ns("value")) else {
                    continue;
                };
                Some(v)
            }
            Some(false) => None,
            None => continue,
        };
        unsafe {
            CFPreferencesSetAppValue(
                &*ns(name),
                old.as_ref()
                    .map_or(std::ptr::null(), |v| R::as_ptr(v).cast()),
                &*domain,
            )
        }
    }
    if unsafe { CFPreferencesAppSynchronize(&*domain) } != 0 {
        defaults.removeObjectForKey(&key);
    }
}
