//! The host verifies the origin and creates the file. Finder owns renaming.
use super::*;
use objc2::runtime::AnyClass;
use pastes::newfile as files;
mod origin;
mod rename;
pub(super) use origin::trusted_sender;
pub(super) use rename::FinderRename;

#[link(name = "FinderSync", kind = "framework")]
unsafe extern "C" {}

fn finder_controller() -> Option<&'static AnyClass> {
    AnyClass::get(c"FIFinderSyncController").or_else(|| {
        // The linker can discard an optional framework referenced by name.
        let bundle =
            NSBundle::bundleWithPath(&ns("/System/Library/Frameworks/FinderSync.framework"))?;
        unsafe { bundle.loadAndReturnError() }.ok()?;
        AnyClass::get(c"FIFinderSyncController")
    })
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FinderState {
    #[default]
    Unknown,
    Disabled,
    Enabled,
    Running,
}
impl FinderState {
    pub fn enabled(self) -> bool {
        matches!(self, Self::Enabled | Self::Running)
    }
}
pub(super) fn finder_state() -> FinderState {
    let bundle = NSBundle::mainBundle();
    let Some(id) = bundle.bundleIdentifier() else {
        return FinderState::Unknown;
    };
    let plugin =
        PathBuf::from(bundle.bundlePath().to_string()).join("Contents/PlugIns/PastesFinder.appex");
    if !plugin.is_dir() {
        return FinderState::Unknown;
    }
    // The switch can return false during a URL launch, even for a live
    // extension. Match the bundle path too, since a trial may have copies.
    if NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns(&format!("{id}.finder")))
        .iter()
        .any(|app| {
            !app.isTerminated() && app.bundleURL().and_then(|u| path(&u)).as_ref() == Some(&plugin)
        })
    {
        return FinderState::Running;
    }
    match finder_controller() {
        Some(c) if unsafe { msg_send![c, isExtensionEnabled] } => FinderState::Enabled,
        Some(_) => FinderState::Disabled,
        None => FinderState::Unknown,
    }
}
pub fn management() {
    if let Some(c) = finder_controller() {
        unsafe {
            let _: () = msg_send![c, showExtensionManagementInterface];
        }
    } else {
        system::open_url("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
    }
}
impl App {
    /// A separate macOS Service receives only a folder. Let the user select a
    /// format from a native menu. The Finder extension already sends a format.
    pub(super) fn folder_service(&mut self, dir: PathBuf) {
        if self.capturing || !self.prefs.new_files {
            return;
        }
        let mut entries = Vec::new();
        for (index, &ext) in files::TYPES.iter().enumerate() {
            if index == files::QUICK_COUNT || files::separator_before(ext) {
                entries.push(("", Cmd::Noop));
            }
            entries.push((
                files::label(ext, self.prefs.english()),
                Cmd::NewAt(dir.clone(), ext),
            ));
        }
        self.file_menu(entries);
    }
    pub(super) fn new_file(&mut self, ext: &str, dir: PathBuf) -> Result<()> {
        if self.capturing || !self.prefs.new_files || !files::TYPES.contains(&ext) {
            return Ok(());
        }
        self.cancel_rename();
        self.focus.cancel();
        self.board.cancel_pending();
        if self.settings.recording.is_some() {
            self.record(None);
        }
        let p = &self.prefs;
        if !dir.is_absolute()
            || !dir.symlink_metadata().is_ok_and(|m| m.is_dir())
            || !self.external_destination(&dir.join("new"))
        {
            return Err(p
                .l(
                    "无法在此文件夹中新建文件，请选择其他位置。",
                    "Cannot create a file in this folder. Choose another location.",
                )
                .into());
        }
        let file =
            files::create_for_rename(&dir, p.l("未命名", "Untitled"), ext, files::blank(ext)?)
                .map_err(|err| -> pastes::Error {
                    if err
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
                    {
                        p.l(
                            "无法写入此文件夹，请检查目录权限。",
                            "No write access. Check folder permissions.",
                        )
                        .into()
                    } else {
                        err
                    }
                })?;
        self.begin_rename(file);
        Ok(())
    }
}
