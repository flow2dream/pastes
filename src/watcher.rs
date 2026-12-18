//! Passive screenshot watcher. No directory takeover. A file is delivered only
//! after two matching scans and is retried until the importer acknowledges it.
use crate::Result;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub modified: SystemTime,
}
#[derive(Default)]
pub struct Tracker {
    pending: HashMap<PathBuf, Stamp>,
    delivered: HashMap<PathBuf, Stamp>,
}
impl Tracker {
    pub fn scan(&mut self, files: HashMap<PathBuf, Stamp>) -> Vec<(PathBuf, Stamp)> {
        self.delivered.retain(|k, _| files.contains_key(k));
        let mut ready: Vec<_> = files
            .iter()
            .filter(|(p, s)| {
                s.size != 0 && self.pending.get(*p) == Some(s) && self.delivered.get(*p) != Some(s)
            })
            .map(|(p, s)| (p.clone(), *s))
            .collect();
        ready.sort_by_key(|(_, s)| s.modified);
        self.pending = files;
        ready
    }
    pub fn ack(&mut self, path: PathBuf, stamp: Stamp) {
        if self.pending.get(&path) == Some(&stamp) {
            self.delivered.insert(path, stamp);
        }
    }
}
#[cfg(target_os = "macos")]
fn screenshot(path: &Path) -> bool {
    use std::{
        ffi::{CString, c_char, c_void},
        os::unix::ffi::OsStrExt,
    };
    unsafe extern "C" {
        fn getxattr(
            path: *const c_char,
            name: *const c_char,
            buf: *mut c_void,
            size: usize,
            pos: u32,
            options: i32,
        ) -> isize;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // Query the attribute size only. Never follow a symlink.
    unsafe {
        getxattr(
            path.as_ptr(),
            c"com.apple.metadata:kMDItemIsScreenCapture".as_ptr(),
            std::ptr::null_mut(),
            0,
            0,
            1,
        ) > 0
    }
}
#[cfg(not(target_os = "macos"))]
fn screenshot(_: &Path) -> bool {
    false
}
pub fn permitted(folder: &Path, legacy: &Path) -> bool {
    !folder
        .join("_")
        .to_string_lossy()
        .contains("/Library/Application Support/")
        || folder.starts_with(legacy)
}
pub fn scan(folder: &Path, since: SystemTime, legacy: &Path) -> Result<HashMap<PathBuf, Stamp>> {
    let mut files = HashMap::new();
    let folder = folder.canonicalize()?;
    if !permitted(&folder, legacy) {
        return Err("截图位于其他应用的私有目录，请手动导入。 Use manual import for another app's private inbox.".into());
    }
    for f in fs::read_dir(folder)?.flatten() {
        let p = f.path();
        if !crate::policy::image_path(&p) || f.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(m) = p.symlink_metadata() else {
            continue;
        };
        if !m.is_file() || !m.created().is_ok_and(|t| t >= since) || !screenshot(&p) {
            continue;
        }
        if let Ok(modified) = m.modified() {
            files.insert(
                p,
                Stamp {
                    size: m.len(),
                    modified,
                },
            );
        }
    }
    Ok(files)
}
