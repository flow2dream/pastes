//! v1.1+ SQLite layout. List refreshes never materialize image or RTF payloads.
use crate::{Result, files::FileSelection, id, now};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::{path::Path, time::Duration};

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub id: String,
    pub content: String,
    pub timestamp: f64,
    pub pinned: bool,
    pub image: bool,
    pub rich: bool,
    pub files: Option<FileSelection>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Text(String, Option<Vec<u8>>),
    Image(Vec<u8>),
    Files(FileSelection),
}

pub struct History {
    db: Connection,
    validated: Option<Vec<Summary>>,
}
impl History {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            crate::ensure_private_folder(folder)?;
        }
        // macOS uses /var -> /private/var for temporary directories. Resolve the parent
        // first so NOFOLLOW still protects the final database path.
        let folder = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let absolute = folder
            .canonicalize()?
            .join(path.file_name().ok_or("Missing database name")?);
        let db = Connection::open_with_flags(
            absolute,
            OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        let tx = db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS clipboard_items(
            id TEXT PRIMARY KEY NOT NULL, content TEXT NOT NULL, image_data BLOB, rtf_data BLOB,
            timestamp REAL NOT NULL, is_pinned INTEGER NOT NULL CHECK(is_pinned IN (0,1)),
            is_image INTEGER NOT NULL CHECK(is_image IN (0,1)));
            CREATE INDEX IF NOT EXISTS clipboard_items_timestamp ON clipboard_items(timestamp);",
        )?;
        // Existing text, image and RTF rows remain untouched. Avoid treating a
        // plain path (or an old row containing JSON) as a file selection.
        let has_files: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('clipboard_items') WHERE name='file_refs')",
            [], |r| r.get(0),
        )?;
        if !has_files {
            tx.execute_batch("ALTER TABLE clipboard_items ADD COLUMN file_refs TEXT")?;
        }
        let validated = Some(Self::select(&tx)?);
        tx.commit()?;
        Ok(Self { db, validated })
    }
    fn select(conn: &Connection) -> Result<Vec<Summary>> {
        let mut st = conn.prepare(
            "SELECT id, content, timestamp, is_pinned, is_image,
            rtf_data IS NOT NULL, typeof(image_data), typeof(rtf_data), file_refs
            FROM clipboard_items ORDER BY timestamp DESC,rowid DESC",
        )?;
        let mut rows = st.query([])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let timestamp: f64 = row.get(2)?;
            let pin: i64 = row.get(3)?;
            let image: i64 = row.get(4)?;
            if id.len() != 36
                || uuid::Uuid::try_parse(&id).is_err()
                || !timestamp.is_finite()
                || !matches!(pin, 0 | 1)
                || !matches!(image, 0 | 1)
                || row.get_ref(6)?.as_str()? != if image == 1 { "blob" } else { "null" }
                || !matches!(row.get_ref(7)?.as_str()?, "null" | "blob")
            {
                return Err("Invalid history record".into());
            }
            let content: String = row.get(1)?;
            let rich: bool = row.get(5)?;
            let files = row
                .get_ref(8)?
                .as_str_or_null()?
                .map(FileSelection::decode)
                .transpose()?;
            if let Some(ref selection) = files
                && (image == 1 || rich || selection.path_text() != content)
            {
                return Err("Inconsistent file selection in history".into());
            }
            result.push(Summary {
                id,
                content,
                timestamp,
                pinned: pin == 1,
                image: image == 1,
                rich,
                files,
            });
        }
        Ok(result)
    }
    /// Reuse the exact summary validated inside the last transaction. Direct
    /// reads through list() always reflect the current connection contents.
    pub(crate) fn take_summary(&mut self) -> Result<Vec<Summary>> {
        self.validated.take().map_or_else(|| self.list(), Ok)
    }
    pub fn list(&self) -> Result<Vec<Summary>> {
        Self::select(&self.db)
    }
    pub fn detail(&self, key: &str) -> Result<Payload> {
        let mut stmt = self.db.prepare(
            "SELECT content,image_data,rtf_data,is_image,file_refs FROM clipboard_items WHERE id=?1",
        )?;
        let mut rows = stmt.query([key])?;
        let row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if let Some(data) = row.get_ref(4)?.as_str_or_null()? {
            return Ok(Payload::Files(FileSelection::decode(data)?));
        }
        if row.get::<_, bool>(3)? {
            Ok(Payload::Image(row.get(1)?))
        } else {
            Ok(Payload::Text(row.get(0)?, row.get(2)?))
        }
    }
    pub fn contains(&self, key: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM clipboard_items WHERE id=?1)",
            [key],
            |r| r.get(0),
        )?)
    }
    fn write<T>(&mut self, action: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = action(&tx)?;
        // Validate the complete visible state, including UUIDs, UTF-8 and
        // trigger changes, before either the history or shelf is published.
        let summary = Self::select(&tx)?;
        tx.commit()?;
        self.validated = Some(summary);
        Ok(result)
    }
    fn prune(tx: &Transaction, limit: i64) -> Result<()> {
        if limit > 0 {
            tx.execute(
                "DELETE FROM clipboard_items WHERE id IN (
            SELECT id FROM clipboard_items WHERE is_pinned=0 ORDER BY timestamp ASC,rowid ASC
            LIMIT MAX((SELECT COUNT(*) FROM clipboard_items)-?1,0))",
                [limit],
            )?;
        }
        Ok(())
    }
    pub fn add_text(&mut self, text: &str, rtf: Option<&[u8]>, limit: i64) -> Result<()> {
        let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{200b}');
        if text.is_empty() {
            return Ok(());
        }
        self.write(|tx| {
            let time = now();
            let changed = tx.execute(
                "UPDATE clipboard_items SET timestamp=?1, rtf_data=coalesce(?2,rtf_data)
                 WHERE id=(SELECT id FROM clipboard_items WHERE content=?3 AND is_image=0 AND file_refs IS NULL
                           ORDER BY timestamp DESC, rowid DESC LIMIT 1)",
                params![time, rtf, text],
            )?;
            if changed == 0 {
                tx.execute(
                    "INSERT INTO clipboard_items(id, content, rtf_data, timestamp, is_pinned, is_image)
                     VALUES(?1, ?2, ?3, ?4, 0, 0)",
                    params![id(), text, rtf, time],
                )?;
            }
            Self::prune(tx, limit)
        })
    }
    pub fn add_files(&mut self, selection: &FileSelection, limit: i64) -> Result<String> {
        let content = selection.path_text();
        let data = selection.encode()?;
        self.write(|tx| {
            let mut stmt = tx.prepare(
                "SELECT id,file_refs FROM clipboard_items WHERE file_refs IS NOT NULL AND content=?1",
            )?;
            let mut rows = stmt.query([&content])?;
            let mut existing = None;
            // The same paths can be recopied after editing. Refresh metadata
            // and keep pins. A newline inside a filename must not merge groups.
            while let Some(row) = rows.next()? {
                if FileSelection::decode(row.get_ref(1)?.as_str()?)?.same_paths(selection) {
                    existing = Some(row.get::<_, String>(0)?);
                    break;
                }
            }
            drop(rows);
            let key = if let Some(key) = existing {
                tx.execute("UPDATE clipboard_items SET timestamp=?1,file_refs=?2 WHERE id=?3",
                    params![now(), data, key])?;
                key
            } else {
                let key = id();
                tx.execute(
                    "INSERT INTO clipboard_items(id,content,file_refs,timestamp,is_pinned,is_image)
                     VALUES(?1,?2,?3,?4,0,0)",params![key,content,data,now()],
                )?;
                key
            };
            Self::prune(tx, limit)?;
            Ok(key)
        })
    }
    /// Ordinary copies deduplicate on exact bytes. Edited snapshots intentionally keep independent identities.
    pub fn add_image(&mut self, data: &[u8], limit: i64, force_new: bool) -> Result<String> {
        self.coordinated_image(data, limit, force_new, None, |_| Ok(()))
    }
    pub fn committed_media_token(&self) -> Result<Option<String>> {
        let present: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
             WHERE type='table' AND name='pastes_last_media')",
            [],
            |r| r.get(0),
        )?;
        if !present {
            return Ok(None);
        }
        Ok(self
            .db
            .query_row(
                "SELECT token FROM pastes_last_media WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub(crate) fn coordinated_image(
        &mut self,
        data: &[u8],
        limit: i64,
        force_new: bool,
        token: Option<&str>,
        prepare: impl FnOnce(&str) -> Result<()>,
    ) -> Result<String> {
        self.write(|tx| {
            let existing: Option<String> = if force_new {
                None
            } else {
                tx.query_row(
                    "SELECT id FROM clipboard_items
                     WHERE is_image=1 AND length(image_data)=?1 AND image_data=?2
                     ORDER BY timestamp DESC, rowid DESC LIMIT 1",
                    params![data.len() as i64, data], |r| r.get(0),
                ).optional()?
            };
            let key = match existing {
                Some(key) => {
                    tx.execute("UPDATE clipboard_items SET timestamp=?1 WHERE id=?2", params![now(), key])?;
                    key
                }
                None => {
                    let key = id();
                    tx.execute(
                        "INSERT INTO clipboard_items(id, content, image_data, timestamp, is_pinned, is_image)
                         VALUES(?1, '[Image]', ?2, ?3, 0, 1)",
                        params![key, data, now()],
                    )?;
                    key
                }
            };
            Self::prune(tx, limit)?;
            if let Some(token) = token {
                tx.execute_batch(
                    "CREATE TABLE IF NOT EXISTS pastes_last_media(
                        singleton INTEGER PRIMARY KEY CHECK(singleton=1), token TEXT NOT NULL
                     )",
                )?;
                tx.execute("INSERT OR REPLACE INTO pastes_last_media VALUES(1,?1)", [token])?;
            }
            prepare(&key)?;
            Ok(key)
        })
    }
    pub fn pin(&mut self, key: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE clipboard_items SET is_pinned=1-is_pinned WHERE id=?1",
                [key],
            )?;
            Ok(())
        })
    }
    pub fn delete(&mut self, key: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM clipboard_items WHERE id=?1", [key])?;
            Ok(())
        })
    }
    pub fn clear(&mut self) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM clipboard_items WHERE is_pinned=0", [])?;
            Ok(())
        })
    }
    pub fn limit(&mut self, limit: i64) -> Result<()> {
        self.write(|tx| Self::prune(tx, limit))
    }
}
