//! One writer serializes the two stores. Only values, never Objective-C objects, cross this boundary.
use crate::{
    Result,
    history::{History, Summary},
    library::{Item, Library, Limit, Target},
};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

pub struct Storage {
    pub history: History,
    pub library: Library,
    _lock: File,
}
#[derive(Default, Clone)]
pub struct Snapshot {
    pub history: Vec<Summary>,
    pub shelf: Vec<Item>,
    pub hidden: usize,
    pub can_undo: bool,
    pub library_error: Option<String>,
}
impl Storage {
    pub fn open(folder: &Path, limit: Limit) -> Result<Self> {
        Self::open_inner(folder, limit, false)
    }
    fn open_inner(folder: &Path, limit: Limit, allow_history_only: bool) -> Result<Self> {
        crate::ensure_private_folder(folder)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join(".pastes.lock"))?;
        lock.try_lock()
            .map_err(|_| "Pastes is already using this data directory")?;
        let history = History::open(&folder.join("clipboard.sqlite"))?;
        let dir = folder.join("CaptureLibrary");
        let open_library = || -> Result<Library> {
            let mut library =
                Library::open(dir.clone(), history.committed_media_token()?.as_deref())?;
            library.set_limit(limit)?;
            Ok(library)
        };
        let library = match open_library() {
            Ok(library) => library,
            Err(e) if allow_history_only => Library::unavailable(dir, e),
            Err(e) => return Err(e),
        };
        Ok(Self {
            history,
            library,
            _lock: lock,
        })
    }
    pub fn snapshot(&mut self) -> Result<Snapshot> {
        Ok(Snapshot {
            history: self.history.take_summary()?,
            shelf: self.library.visible(),
            hidden: self.library.items().iter().filter(|x| x.hidden).count(),
            can_undo: self.library.can_undo(),
            library_error: self.library.error().map(str::to_owned),
        })
    }
    /// Writes are serialized. A failed SQLite commit restores the prior manifest.
    pub fn save_image(
        &mut self,
        bytes: &[u8],
        title: &str,
        target: Target,
        pin: bool,
        limit: i64,
    ) -> Result<String> {
        self.library.writable()?;
        let token = crate::id();
        let mut staged = None;
        let r = self.history.coordinated_image(
            bytes,
            limit,
            !matches!(target, Target::Copy),
            Some(&token),
            |hid| {
                staged = Some(
                    self.library
                        .stage(bytes, title, &target, pin, hid, &token)?,
                );
                Ok(())
            },
        );
        if let Some(state) = staged {
            let key = state.key.clone();
            self.library.complete(state, r.is_ok())?;
            r?;
            Ok(key)
        } else {
            Err(r.err().unwrap_or_else(|| "Failed to stage media".into()))
        }
    }
}

/// A FIFO worker. Each reply is paired with its callback on the UI thread. On exit
/// the sender is closed and all accepted writes drain before the process returns.
type Job = Box<dyn FnOnce(&mut Storage) + Send>;
pub struct Worker {
    send: Option<mpsc::Sender<Job>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn start(folder: PathBuf, limit: Limit) -> Result<(Self, Snapshot)> {
        let mut store = Storage::open_inner(&folder, limit, true)?;
        let snap = store.snapshot()?;
        let (send, rx) = mpsc::channel::<Job>();
        let thread = thread::Builder::new()
            .name("Pastes storage".into())
            .spawn(move || {
                for action in rx {
                    action(&mut store)
                }
            })?;
        Ok((
            Self {
                send: Some(send),
                thread: Some(thread),
            },
            snap,
        ))
    }
    pub fn submit(&self, action: impl FnOnce(&mut Storage) + Send + 'static) -> Result<()> {
        self.send
            .as_ref()
            .ok_or("Storage closed")?
            .send(Box::new(action))
            .map_err(|_| "Storage worker stopped".into())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.send.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
