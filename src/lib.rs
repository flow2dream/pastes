//! Shared rules and persistence. No AppKit objects enter this crate.
pub mod annotation;
pub mod files;
#[cfg(target_os = "macos")]
pub mod finder_switch;
pub mod formats;
pub mod geometry;
pub mod history;
pub mod library;
pub mod newfile;
pub mod policy;
pub mod recognition;
pub mod selection;
pub mod storage;
pub mod text_selection;
pub mod watcher;
use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string().to_uppercase()
}
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
/// Swift JSONEncoder Date.deferredToDate uses the Cocoa reference date.
pub fn cocoa_now() -> f64 {
    now() - 978_307_200.0
}

/// Stage in the destination directory. Never truncate a user file before data is complete.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    atomic_replace(path, |file| {
        file.write_all(bytes)?;
        Ok(())
    })
}
pub fn atomic_replace(path: &Path, fill: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<()> {
    let parent = path.parent().ok_or("Invalid output path")?;
    let temp = parent.join(format!(".pastes-{}", id()));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let r = (|| -> Result<()> {
        fill(&mut f)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_file(temp);
    }
    r
}

pub fn ensure_private_folder(path: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    if !path.symlink_metadata()?.is_dir() {
        return Err("The library must be a local directory".into());
    }
    Ok(())
}
