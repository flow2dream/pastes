//! File-backed media and display-order rules. Modelled after Pastes/Tendedero (MIT).
use crate::{
    Result, atomic_write, cocoa_now, ensure_private_folder,
    files::{FileKind, FileRef},
    id,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Movie,
    File,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    // Owned media has a real filename. A reference reserves an inert basename
    // in the manifest only. It is never created, exported, or unlinked.
    pub filename: String,
    #[serde(
        rename = "fileReference",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub source: Option<FileRef>,
    pub title: String,
    pub kind: Kind,
    pub created: f64,
    pub digest: String,
    #[serde(rename = "isPinned")]
    pub pinned: bool,
    #[serde(rename = "isHidden")]
    pub hidden: bool,
    #[serde(rename = "historyID", skip_serializing_if = "Option::is_none")]
    pub history: Option<String>,
    #[serde(flatten)]
    pub extensions: std::collections::BTreeMap<String, serde_json::Value>,
}
impl Item {
    pub fn path(&self, dir: &Path) -> Result<PathBuf> {
        if let Some(file) = &self.source {
            file.check_available()?;
            return Ok(file.path.clone());
        }
        let path = dir.join(&self.filename);
        if !path.symlink_metadata()?.is_file() {
            return Err("Missing or invalid media file".into());
        }
        Ok(path)
    }
    pub fn export_name(&self) -> String {
        if let Some(file) = &self.source {
            return file.name().to_owned();
        }
        let base = Path::new(&self.title)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && !s.starts_with('.') && !s.contains('\0'))
            .unwrap_or("Capture");
        let ext = Path::new(&self.filename)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png");
        format!("{base}.{ext}")
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limit {
    pub count: usize,
    pub including_pins: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Remove {
    One,
    Left,
    Right,
}
#[derive(Debug, Clone)]
pub enum Target {
    Copy,
    Snapshot,
    Overwrite {
        key: String,
        expected: String,
        returning: bool,
    },
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn reference_kind(file: &FileRef) -> Kind {
    if file.kind == FileKind::Video {
        Kind::Movie
    } else {
        Kind::File
    }
}
fn validate(items: &[Item]) -> Result<()> {
    let mut seen = HashSet::new();
    let mut files = HashSet::new();
    let mut sources = HashSet::new();
    for x in items {
        if let Some(file) = &x.source {
            if !crate::files::FileSelection::valid_path(&file.path)
                || !sources.insert(&file.path)
                || x.filename != format!("{}.reference", x.id)
                || x.kind != reference_kind(file)
                || x.history.is_some()
            {
                return Err("Invalid shelf reference".into());
            }
        } else if x.kind == Kind::File || x.filename.ends_with(".reference") {
            return Err("Missing shelf reference".into());
        }
        if !x.created.is_finite()
            || !seen.insert(uuid::Uuid::try_parse(&x.id)?)
            || x.filename.is_empty()
            || x.filename.starts_with('.')
            || x.filename.contains(['/', '\0'])
            || x.filename.eq_ignore_ascii_case("library.json")
            || !files.insert(x.filename.to_lowercase())
            || x.history
                .as_ref()
                .is_some_and(|s| uuid::Uuid::try_parse(s).is_err())
        {
            return Err("Invalid media manifest. Existing files were left untouched.".into());
        }
    }
    Ok(())
}
pub fn prune(items: &mut [Item], held: &HashSet<String>, limit: Limit) {
    if limit.count == 0 {
        return;
    }
    let available = |i: &&Item| !i.hidden && !held.contains(&i.id);
    let pins = if limit.including_pins {
        items.iter().filter(available).filter(|i| i.pinned).count()
    } else {
        0
    };
    let mut candidates: Vec<_> = items
        .iter_mut()
        .filter(|i| !i.pinned && !i.hidden && !held.contains(&i.id))
        .collect();
    candidates.sort_by(|a, b| b.created.total_cmp(&a.created).then(a.id.cmp(&b.id)));
    for i in candidates
        .into_iter()
        .skip(limit.count.saturating_sub(pins))
    {
        i.hidden = true;
    }
}
/// Stored only while a SQLite + media update is in flight. A token in the
/// same SQLite transaction disambiguates a crash immediately after COMMIT.
#[derive(Serialize, Deserialize)]
struct Journal {
    token: String,
    before: Vec<Item>,
    after: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<String>,
}

// A purge is committed by replacing library.json. Before that point, recovery
// leaves every file in place. Afterwards it can finish an interrupted deletion.
#[derive(Serialize, Deserialize)]
struct Purge {
    before: Vec<Item>,
}
fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(format!("Expected a regular file at {}", path.display()).into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
impl Purge {
    const FILE: &'static str = ".pastes-purge.json";
    fn recover(dir: &Path, current: &[Item]) -> Result<()> {
        let path = dir.join(Self::FILE);
        if !regular(&path)? {
            return Ok(());
        }
        let state: Self = serde_json::from_slice(&fs::read(&path)?)?;
        validate(&state.before)?;
        if !regular(&dir.join("library.json"))? {
            return Err("Cannot recover a purge without the media manifest".into());
        }
        if state.before != current {
            if !state.before.iter().filter(|x| !x.hidden).eq(current.iter()) {
                return Err("The media manifest changed during purge recovery".into());
            }
            for i in state
                .before
                .iter()
                .filter(|i| i.hidden && i.source.is_none())
            {
                let file = dir.join(&i.filename);
                if regular(&file)? {
                    fs::remove_file(file)?;
                }
            }
        }
        fs::remove_file(path)?;
        Ok(())
    }
}

pub struct Library {
    pub dir: PathBuf,
    startup_error: Option<String>,
    entries: Vec<Item>,
    held: HashSet<String>,
    undo: Vec<Vec<String>>,
    limit: Limit,
}
impl Library {
    pub fn open(dir: PathBuf, committed: Option<&str>) -> Result<Self> {
        ensure_private_folder(&dir)?;
        let manifest = dir.join("library.json");
        let mut entries: Vec<Item> = if regular(&manifest)? {
            serde_json::from_slice(&fs::read(&manifest)?)?
        } else {
            Vec::new()
        };
        validate(&entries)?;
        let path = dir.join(".pastes-operation.json");
        if regular(&path)? {
            let j: Journal = serde_json::from_slice(&fs::read(&path)?)?;
            validate(&j.before)?;
            validate(&j.after)?;
            if entries != j.before && entries != j.after {
                return Err("The media manifest changed during recovery".into());
            }
            let applied = Some(j.token.as_str()) == committed;
            let target = if applied { &j.after } else { &j.before };
            if &entries != target {
                atomic_write(&manifest, &serde_json::to_vec(target)?)?;
                entries.clone_from(target);
            }
            // Only discard a file explicitly created by this interrupted operation.
            // Old snapshots, missing-file repairs and externally replaced data survive.
            if !applied
                && let Some(file) = j.created
                && !j
                    .before
                    .iter()
                    .any(|i| i.filename.eq_ignore_ascii_case(&file))
                && let Some(i) = j
                    .after
                    .iter()
                    .find(|i| i.filename == file && i.kind == Kind::Image)
                && file
                    .strip_suffix(".png")
                    .is_some_and(|s| uuid::Uuid::try_parse(s).is_ok())
            {
                let p = dir.join(file);
                if regular(&p)? && digest(&fs::read(&p)?) == i.digest {
                    fs::remove_file(p)?;
                }
            }
            fs::remove_file(path)?;
        }
        Purge::recover(&dir, &entries)?;
        Ok(Self {
            dir,
            startup_error: None,
            entries,
            held: HashSet::new(),
            undo: Vec::new(),
            limit: Limit::default(),
        })
    }
    /// The app can still operate as a clipboard manager if its media manifest
    /// cannot be opened. This mode never writes an empty replacement manifest.
    pub(crate) fn unavailable(dir: PathBuf, error: crate::Error) -> Self {
        Self {
            dir,
            startup_error: Some(error.to_string()),
            entries: Vec::new(),
            held: HashSet::new(),
            undo: Vec::new(),
            limit: Limit::default(),
        }
    }
    pub fn error(&self) -> Option<&str> {
        self.startup_error.as_deref()
    }
    pub(crate) fn writable(&self) -> Result<()> {
        if let Some(reason) = self.error() {
            return Err(format!("Media library unavailable: {reason}").into());
        }
        if regular(&self.dir.join(Purge::FILE))? {
            return Err("Pending media cleanup. Retry cleanup or relaunch Pastes.".into());
        }
        Ok(())
    }
    pub fn items(&self) -> &[Item] {
        &self.entries
    }
    pub fn get(&self, key: &str) -> Result<&Item> {
        self.entries
            .iter()
            .find(|x| x.id == key)
            .ok_or_else(|| "Unknown media item".into())
    }
    pub fn path(&self, key: &str) -> Result<PathBuf> {
        self.get(key)?.path(&self.dir)
    }
    /// One card per original path, one manifest commit for the entire selection.
    /// Only metadata is accessed, even for a folder or a very large movie.
    pub fn link_files<'a>(
        &mut self,
        files: impl IntoIterator<Item = &'a FileRef>,
        pin: bool,
    ) -> Result<Option<String>> {
        let mut files = files.into_iter().peekable();
        if files.peek().is_none() {
            return Ok(None);
        }
        self.writable()?;
        let mut entries = self.entries.clone();
        let mut positions: HashMap<_, _> = entries
            .iter()
            .enumerate()
            .filter_map(|(n, i)| i.source.as_ref().map(|file| (file.path.clone(), n)))
            .collect();
        let now = cocoa_now();
        let mut last = None;
        for (offset, file) in files.enumerate() {
            file.check_available()?;
            let created = now + offset as f64 * 1e-6;
            let kind = reference_kind(file);
            // A fresh thumbnail key also invalidates a cached frame after a re-copy.
            let cache = format!("ref-{}", id());
            let key = if let Some(&n) = positions.get(&file.path) {
                let entry = &mut entries[n];
                entry.hidden = false;
                entry.pinned |= pin;
                entry.created = created;
                entry.digest = cache;
                entry.kind = kind;
                entry.source = Some(file.clone());
                entry.id.clone()
            } else {
                let key = id();
                positions.insert(file.path.clone(), entries.len());
                entries.push(Item {
                    id: key.clone(),
                    filename: format!("{key}.reference"),
                    source: Some(file.clone()),
                    title: file.name().to_owned(),
                    kind,
                    created,
                    digest: cache,
                    pinned: pin,
                    hidden: false,
                    history: None,
                    extensions: Default::default(),
                });
                key
            };
            last = Some(key);
        }
        self.commit(entries)?;
        Ok(last)
    }
    pub fn visible(&self) -> Vec<Item> {
        let mut v: Vec<_> = self
            .entries
            .iter()
            .filter(|x| !x.hidden && !self.held.contains(&x.id))
            .cloned()
            .collect();
        v.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(a.created.total_cmp(&b.created))
                .then(a.id.cmp(&b.id))
        });
        v
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    fn save(&self, items: &[Item]) -> Result<()> {
        validate(items)?;
        atomic_write(&self.dir.join("library.json"), &serde_json::to_vec(items)?)
    }
    fn commit(&mut self, mut items: Vec<Item>) -> Result<()> {
        self.writable()?;
        if self.journal().try_exists()? {
            return Err("Media recovery required. Relaunch Pastes.".into());
        }
        prune(&mut items, &self.held, self.limit);
        self.save(&items)?;
        self.entries = items;
        Ok(())
    }
    pub fn set_limit(&mut self, limit: Limit) -> Result<()> {
        self.writable()?;
        let previous = self.limit;
        self.limit = limit;
        let mut proposed = self.entries.clone();
        prune(&mut proposed, &self.held, self.limit);
        if proposed != self.entries
            && let Err(e) = self.commit(proposed)
        {
            self.limit = previous;
            return Err(e);
        }
        Ok(())
    }
    pub fn take(&mut self, key: &str) -> Result<()> {
        if self.get(key)?.hidden || !self.held.insert(key.into()) {
            return Err("Image is no longer on the shelf".into());
        }
        Ok(())
    }
    pub fn give_back(&mut self, key: &str) -> Result<()> {
        if !self.held.remove(key) {
            return Ok(());
        }
        let mut v = self.entries.clone();
        if let Some(i) = v.iter_mut().find(|i| i.id == key) {
            i.created = cocoa_now()
        }
        if let Err(e) = self.commit(v) {
            self.held.insert(key.into());
            return Err(e);
        }
        Ok(())
    }
    pub fn pin(&mut self, key: &str) -> Result<()> {
        let mut v = self.entries.clone();
        let i = v.iter_mut().find(|i| i.id == key).ok_or("Unknown item")?;
        i.pinned = !i.pinned;
        self.commit(v)
    }
    pub fn remove(&mut self, key: &str, side: Remove) -> Result<()> {
        let list = self.visible();
        let ids: Vec<String> = if side == Remove::One {
            vec![key.to_owned()]
        } else {
            let p = list
                .iter()
                .position(|i| i.id == key)
                .ok_or("Unknown shelf position")?;
            let range = if side == Remove::Left {
                &list[..p]
            } else {
                &list[p + 1..]
            };
            range.iter().map(|i| i.id.clone()).collect()
        };
        let mut v = self.entries.clone();
        let mut group = Vec::new();
        for i in &mut v {
            if ids.contains(&i.id) && !i.hidden {
                i.hidden = true;
                group.push(i.id.clone());
            }
        }
        if group.is_empty() {
            return Ok(());
        }
        self.commit(v)?;
        for key in &group {
            self.held.remove(key);
        }
        self.undo.push(group);
        Ok(())
    }
    pub fn undo(&mut self) -> Result<()> {
        let Some(ids) = self.undo.last() else {
            return Ok(());
        };
        let mut v = self.entries.clone();
        let mut restore: Vec<_> = v
            .iter_mut()
            .filter(|i| i.hidden && ids.contains(&i.id))
            .collect();
        restore.sort_by(|a, b| a.created.total_cmp(&b.created));
        let now = cocoa_now();
        for (n, i) in restore.into_iter().enumerate() {
            i.hidden = false;
            i.created = now + n as f64 * 1e-6;
        }
        self.commit(v)?;
        self.undo.pop();
        Ok(())
    }
    pub fn purge(&mut self) -> Result<()> {
        if self.error().is_some() {
            return self.writable();
        }
        if self.journal().try_exists()? {
            return Err("Media recovery required. Relaunch Pastes.".into());
        }
        let journal = self.dir.join(Purge::FILE);
        let manifest = self.dir.join("library.json");
        if regular(&journal)? || self.entries.iter().any(|i| i.hidden) {
            if !regular(&manifest)?
                || serde_json::from_slice::<Vec<Item>>(&fs::read(&manifest)?)? != self.entries
            {
                return Err("The media manifest changed. Relaunch before cleanup.".into());
            }
            Purge::recover(&self.dir, &self.entries)?;
        }
        self.writable()?;
        let mut keep = Vec::new();
        for item in &self.entries {
            if !item.hidden {
                keep.push(item.clone());
                continue;
            }
            if self.held.contains(&item.id) {
                return Err("A hidden item is still in use".into());
            }
            if item.source.is_none() {
                regular(&self.dir.join(&item.filename))?;
            }
        }
        if keep.len() == self.entries.len() {
            return Ok(());
        }
        let purge = Purge {
            before: self.entries.clone(),
        };
        atomic_write(&journal, &serde_json::to_vec(&purge)?)?;
        if let Err(e) = self.save(&keep) {
            let _ = fs::remove_file(journal);
            return Err(e);
        }
        self.entries = keep;
        self.undo.clear();
        Purge::recover(&self.dir, &self.entries)
    }
    fn journal(&self) -> PathBuf {
        self.dir.join(".pastes-operation.json")
    }
    pub(crate) fn stage(
        &self,
        data: &[u8],
        title: &str,
        target: &Target,
        pin: bool,
        history: &str,
        token: &str,
    ) -> Result<Staged> {
        self.writable()?;
        if self.journal().try_exists()? {
            return Err("Media recovery required. Relaunch Pastes.".into());
        }
        let hash = digest(data);
        let mut v = self.entries.clone();
        let mut held = self.held.clone();
        let mut write_data = true;
        let item = match target {
            Target::Overwrite {
                key,
                expected,
                returning,
            } => {
                let i = v
                    .iter_mut()
                    .find(|i| i.id == *key && i.kind == Kind::Image)
                    .ok_or("Image no longer available")?;
                if &i.digest != expected {
                    return Err("Image changed in another editor. Save a copy instead.".into());
                }
                if *returning {
                    held.remove(key);
                    i.created = cocoa_now();
                }
                i.filename = format!("{}.png", id());
                i.digest = hash;
                i
            }
            _ => {
                let pos = if matches!(target, Target::Copy) {
                    v.iter().position(|x| {
                        x.kind == Kind::Image && x.digest == hash && !held.contains(&x.id)
                    })
                } else {
                    None
                };
                if let Some(pos) = pos {
                    let i = &mut v[pos];
                    i.hidden = false;
                    i.created = cocoa_now();
                    write_data = !regular(&self.dir.join(&i.filename))?;
                    i
                } else {
                    let key = id();
                    v.push(Item {
                        id: key.clone(),
                        filename: format!("{key}.png"),
                        source: None,
                        title: title.into(),
                        kind: Kind::Image,
                        created: cocoa_now(),
                        digest: hash,
                        pinned: false,
                        hidden: false,
                        history: None,
                        extensions: Default::default(),
                    });
                    v.last_mut().unwrap()
                }
            }
        };
        item.history = Some(history.into());
        item.pinned |= pin;
        let key = item.id.clone();
        let file = self.dir.join(&item.filename);
        prune(&mut v, &held, self.limit);
        let created = write_data
            && !self
                .entries
                .iter()
                .any(|i| self.dir.join(&i.filename) == file);
        if write_data && regular(&file)? {
            return Err("Media destination is already in use".into());
        }
        let j = Journal {
            token: token.to_string(),
            before: self.entries.clone(),
            after: v,
            created: if created {
                file.file_name().map(|s| s.to_string_lossy().into_owned())
            } else {
                None
            },
        };
        atomic_write(&self.journal(), &serde_json::to_vec(&j)?)?;
        let outcome = (|| -> Result<()> {
            if write_data {
                atomic_write(&file, data)?;
            }
            self.save(&j.after)
        })();
        if let Err(e) = outcome {
            if created && regular(&file)? {
                fs::remove_file(&file)?;
            }
            let _ = fs::remove_file(self.journal());
            return Err(e);
        }
        Ok(Staged {
            key,
            held,
            entries: j.after,
            new_file: created.then_some(file),
        })
    }
    pub(crate) fn complete(&mut self, staged: Staged, committed: bool) -> Result<()> {
        if committed {
            self.entries = staged.entries;
            self.held = staged.held;
        } else {
            self.save(&self.entries)?;
            if let Some(file) = staged.new_file
                && regular(&file)?
            {
                fs::remove_file(file)?;
            }
        }
        // A cleanup error is recoverable at next launch. Never report a successful commit as failed.
        let _ = fs::remove_file(self.journal());
        Ok(())
    }
    /// Retain the output of our own video editor before the temporary file is
    /// removed. User-supplied movies go through link_files instead.
    pub fn store_rendered_movie(&mut self, source: &Path, pin: bool) -> Result<String> {
        self.writable()?;
        let before = source.symlink_metadata()?;
        if !before.is_file() {
            return Err("Select a regular movie file".into());
        }
        let key = id();
        let ext = source
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("mov")
            .to_ascii_lowercase();
        let filename = format!("{key}.{ext}");
        let path = self.dir.join(&filename);
        let mut hash = Sha256::new();
        crate::atomic_replace(&path, |to| {
            let mut from = File::open(source)?;
            let mut buf = vec![0; 1024 * 1024];
            loop {
                let n = from.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                to.write_all(&buf[..n])?;
            }
            let after = source.symlink_metadata()?;
            if before.len() != after.len() || before.modified()? != after.modified()? {
                return Err("Movie changed during import".into());
            }
            Ok(())
        })?;
        let digest = format!("{:x}", hash.finalize());
        let mut v = self.entries.clone();
        if let Some(i) = v.iter_mut().find(|i| {
            i.kind == Kind::Movie
                && i.source.is_none()
                && i.digest == digest
                && self.dir.join(&i.filename).is_file()
        }) {
            fs::remove_file(&path)?;
            i.created = cocoa_now();
            i.hidden = false;
            i.pinned |= pin;
            let existing = i.id.clone();
            self.commit(v)?;
            return Ok(existing);
        }
        v.push(Item {
            id: key.clone(),
            filename,
            source: None,
            title: source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            kind: Kind::Movie,
            created: cocoa_now(),
            digest,
            pinned: pin,
            hidden: false,
            history: None,
            extensions: Default::default(),
        });
        if let Err(e) = self.commit(v) {
            let _ = fs::remove_file(path);
            return Err(e);
        }
        Ok(key)
    }
}
pub(crate) struct Staged {
    pub key: String,
    entries: Vec<Item>,
    held: HashSet<String>,
    new_file: Option<PathBuf>,
}
