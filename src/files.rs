//! A Finder selection is one ordered group of references, never a byte archive.
//! Only the worker touches the filesystem. Reading history uses saved metadata.
use crate::{Result, policy};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    File,
    Folder,
    Video,
    Audio,
    Image,
    Pdf,
    Archive,
    Symlink,
}
impl FileKind {
    fn classify(path: &Path, meta: &fs::Metadata) -> Result<Self> {
        if meta.is_dir() {
            return Ok(Self::Folder);
        }
        // Keep the original link, even if its target is a folder or an image.
        if meta.is_symlink() {
            return Ok(Self::Symlink);
        }
        if !meta.is_file() {
            return Err("Unsupported file type".into());
        }
        if policy::image_path(path) {
            return Ok(Self::Image);
        }
        if policy::movie_path(path) {
            return Ok(Self::Video);
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        Ok(match ext.to_ascii_lowercase().as_str() {
            "mp3" | "wav" | "aif" | "aiff" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "caf"
            | "wma" | "alac" => Self::Audio,
            "zip" | "rar" | "7z" | "gz" | "tar" | "tgz" | "bz2" | "xz" | "zst" => Self::Archive,
            "pdf" => Self::Pdf,
            "flv" | "wmv" | "m2ts" | "ogv" | "vob" => Self::Video,
            _ => Self::File,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    pub path: PathBuf,
    pub kind: FileKind,
    pub bytes: Option<u64>,
}
impl FileRef {
    pub fn check_available(&self) -> Result<()> {
        if !FileSelection::valid_path(&self.path)
            || FileKind::classify(&self.path, &self.path.symlink_metadata()?)? != self.kind
        {
            return Err("The file type changed".into());
        }
        Ok(())
    }
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("/")
    }
}

/// Construction and decoding both enforce the nonempty, absolute path invariant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileSelection(Vec<FileRef>);
impl FileSelection {
    pub fn valid_path(path: &Path) -> bool {
        path.is_absolute()
            && path.to_str().is_some_and(|s| !s.contains('\0'))
            && !path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
    }
    pub fn capture(paths: Vec<PathBuf>) -> Result<Self> {
        if paths.is_empty() || paths.iter().any(|p| !Self::valid_path(p)) {
            return Err("Invalid file selection".into());
        }
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            let meta = path.symlink_metadata()?;
            let kind = FileKind::classify(&path, &meta)?;
            let bytes = meta.is_file().then_some(meta.len());
            items.push(FileRef { path, kind, bytes });
        }
        Ok(Self(items))
    }
    pub fn merge(groups: impl IntoIterator<Item = Self>) -> Result<Self> {
        let mut items = vec![];
        for group in groups {
            group.check_available()?;
            items.extend(group.0);
        }
        if items.is_empty() {
            return Err("No files selected".into());
        }
        Ok(Self(items))
    }
    pub fn items(&self) -> &[FileRef] {
        &self.0
    }
    /// Filter saved references without resolving paths or reading the originals.
    pub fn excluding(mut self, paths: &std::collections::HashSet<PathBuf>) -> Option<Self> {
        self.0.retain(|file| !paths.contains(&file.path));
        (!self.0.is_empty()).then_some(self)
    }
    /// Do this before clearing the pasteboard. Never paste a partial selection.
    pub fn check_available(&self) -> Result<()> {
        self.items().iter().try_for_each(FileRef::check_available)
    }
    /// This human-readable form is for search, explicit Copy Paths and older
    /// clients only. Never split on newlines to reconstruct a selection.
    pub fn path_text(&self) -> String {
        self.items()
            .iter()
            .map(|f| f.path.to_str().expect("validated file path"))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub(crate) fn same_paths(&self, other: &Self) -> bool {
        self.0
            .iter()
            .map(|f| &f.path)
            .eq(other.0.iter().map(|f| &f.path))
    }
    pub(crate) fn encode(&self) -> Result<String> {
        Ok(serde_json::to_string(&self.0)?)
    }
    pub(crate) fn decode(data: &str) -> Result<Self> {
        let items: Vec<FileRef> = serde_json::from_str(data)?;
        if items.is_empty() || items.iter().any(|f| !Self::valid_path(&f.path)) {
            return Err("Invalid file selection in history".into());
        }
        Ok(Self(items))
    }
}
