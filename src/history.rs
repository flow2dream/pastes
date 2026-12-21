//! v1.1+ SQLite layout. List refreshes never materialize image or RTF payloads.
use crate::formats::{self, Flavor, Info, Packet};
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
    pub info: Info,
    pub ocr: Option<String>,
    pub files: Option<FileSelection>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Text(String, Option<Vec<u8>>),
    Rich(Packet),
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
        tx.execute_batch("CREATE TABLE IF NOT EXISTS pastes_formats(
            parent TEXT PRIMARY KEY NOT NULL,digest BLOB NOT NULL,tabular INTEGER NOT NULL,
            partial INTEGER NOT NULL,combinable INTEGER NOT NULL,size INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS pastes_representations(
              parent TEXT NOT NULL,item INTEGER NOT NULL,slot INTEGER NOT NULL,kind TEXT NOT NULL,data BLOB NOT NULL,PRIMARY KEY(parent,item,slot)) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS pastes_ocr(parent TEXT PRIMARY KEY NOT NULL,words TEXT NOT NULL);
            CREATE TRIGGER IF NOT EXISTS pastes_drop_data AFTER DELETE ON clipboard_items BEGIN
                DELETE FROM pastes_representations WHERE parent=OLD.id;
                DELETE FROM pastes_formats WHERE parent=OLD.id;
                DELETE FROM pastes_ocr WHERE parent=OLD.id;
            END;
            CREATE TRIGGER IF NOT EXISTS pastes_drop_stale AFTER UPDATE OF content,rtf_data,image_data,file_refs ON clipboard_items
              WHEN NEW.content IS NOT OLD.content OR NEW.rtf_data IS NOT OLD.rtf_data OR NEW.image_data IS NOT OLD.image_data OR NEW.file_refs IS NOT OLD.file_refs BEGIN
                DELETE FROM pastes_representations WHERE parent=OLD.id;
                DELETE FROM pastes_formats WHERE parent=OLD.id;
                DELETE FROM pastes_ocr WHERE parent=OLD.id;
            END;")?;
        let validated = Some(Self::select(&tx)?);
        tx.commit()?;
        Ok(Self { db, validated })
    }
    fn select(conn: &Connection) -> Result<Vec<Summary>> {
        let mut st = conn.prepare(
            "SELECT id, content, timestamp, is_pinned, is_image,
            rtf_data IS NOT NULL OR f.parent IS NOT NULL, typeof(image_data), typeof(rtf_data), file_refs,
            coalesce(f.tabular,0),coalesce(f.partial,0),coalesce(f.combinable,rtf_data IS NOT NULL),o.words
            FROM clipboard_items c LEFT JOIN pastes_formats f ON c.id=f.parent LEFT JOIN pastes_ocr o ON c.id=o.parent ORDER BY timestamp DESC,c.rowid DESC",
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
                info: Info {
                    table: row.get(9)?,
                    partial: row.get(10)?,
                    combinable: row.get(11)?,
                },
                ocr: row.get(12)?,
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
            "SELECT content,image_data,rtf_data,is_image,file_refs,EXISTS(SELECT 1 FROM pastes_formats WHERE parent=?1) FROM clipboard_items WHERE id=?1",
        )?;
        let mut rows = stmt.query([key])?;
        let row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if let Some(data) = row.get_ref(4)?.as_str_or_null()? {
            return Ok(Payload::Files(FileSelection::decode(data)?));
        }
        if row.get::<_, bool>(3)? {
            Ok(Payload::Image(row.get(1)?))
        } else if row.get::<_, bool>(5)? {
            Ok(Payload::Rich(self.packet(key, row.get(0)?)?))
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
        if text.is_empty() {
            return Ok(());
        }
        self.save_text(text, rtf, None, limit).map(|_| ())
    }
    pub fn remember(&mut self, value: &Payload, limit: i64) -> Result<String> {
        match value {
            Payload::Text(s, r) => self.save_text(s, r.as_deref(), None, limit),
            Payload::Rich(p) => {
                p.validate()?;
                self.save_text(&p.text, None, Some(p), limit)
            }
            _ => Err("Expected text or rich clipboard data".into()),
        }
    }
    fn save_text(
        &mut self,
        text: &str,
        rtf: Option<&[u8]>,
        packet: Option<&Packet>,
        limit: i64,
    ) -> Result<String> {
        if packet.is_none() && text.is_empty()
            || text.len() > formats::MAX_TEXT
            || rtf.is_some_and(|r| r.len() > formats::MAX_FLAVOR)
        {
            return Err("Invalid clipboard text length".into());
        }
        let digest = packet.map(Packet::fingerprint);
        self.write(|tx| {
            let existing:Option<String>=tx.query_row(
                "SELECT id FROM clipboard_items WHERE content=?1 AND is_image=0 AND file_refs IS NULL AND rtf_data IS ?2 AND (SELECT digest FROM pastes_formats WHERE parent=id) IS ?3 ORDER BY timestamp DESC,rowid DESC LIMIT 1",
                params![text,rtf,digest.as_ref().map(|d|d.as_slice())],|r|r.get(0)).optional()?;
            let key=if let Some(k)=existing {
                tx.execute("UPDATE clipboard_items SET timestamp=?1 WHERE id=?2",params![now(),k])?;k
            } else {
                let key=id();
                tx.execute("INSERT INTO clipboard_items(id,content,rtf_data,timestamp,is_pinned,is_image) VALUES(?1,?2,?3,?4,0,0)",params![key,text,rtf,now()])?;
                if let (Some(p),Some(hash))=(packet,digest){
                    let info=p.info();
                    tx.execute("INSERT INTO pastes_formats(parent,digest,tabular,partial,combinable,size) VALUES(?1,?2,?3,?4,?5,?6)",params![key,hash.as_slice(),info.table,info.partial,info.combinable,p.size() as i64])?;
                    let mut insert=tx.prepare("INSERT INTO pastes_representations(parent,item,slot,kind,data) VALUES(?1,?2,?3,?4,?5)")?;
                    for (i,v) in p.items.iter().enumerate(){
                        for (j,f) in v.iter().enumerate(){insert.execute(params![key,i as i64,j as i64,f.ty,f.data])?;}
                    }
                }
                key
            };
            Self::prune(tx,limit)?;
            if packet.is_some(){
                // Evict only unfixed rich history, never strip the original formats
                // off surviving entries. Manually pinned representations are exempt.
                tx.execute_batch("DELETE FROM clipboard_items WHERE id IN (
                  SELECT parent FROM (SELECT parent,sum(size) OVER (ORDER BY timestamp DESC,c.rowid DESC) used
                  FROM pastes_formats f JOIN clipboard_items c ON c.id=f.parent WHERE c.is_pinned=0)
                  WHERE used>536870912)")?;
            }
            Ok(key)
        })
    }
    fn packet(&self, key: &str, text: String) -> Result<Packet> {
        let (partial, hash): (bool, Vec<u8>) = self.db.query_row(
            "SELECT partial,digest FROM pastes_formats WHERE parent=?1",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut st=self.db.prepare("SELECT item,slot,kind,data FROM pastes_representations WHERE parent=?1 ORDER BY item,slot")?;
        let mut rows = st.query([key])?;
        let mut items = Vec::<Vec<Flavor>>::new();
        let mut size = 0;
        while let Some(row) = rows.next()? {
            let i: usize = row.get::<_, i64>(0)?.try_into()?;
            let j: usize = row.get::<_, i64>(1)?.try_into()?;
            let data = row.get_ref(3)?.as_blob()?;
            size += data.len();
            if size > formats::MAX_PACKET
                || i >= formats::MAX_ITEMS
                || j >= formats::MAX_TYPES
                || i > items.len()
            {
                return Err("Invalid format data".into());
            }
            if i == items.len() {
                items.push(vec![])
            }
            if j != items[i].len() {
                return Err("Missing clipboard representation".into());
            }
            items[i].push(Flavor {
                ty: row.get(2)?,
                data: data.to_vec(),
            });
        }
        let p = Packet {
            text,
            items,
            partial,
        };
        p.validate()?;
        if hash != p.fingerprint() {
            return Err("Clipboard content changed".into());
        }
        Ok(p)
    }
    pub fn set_recognition(&mut self, key: &str, text: &str) -> Result<()> {
        if text.len() > 1024 * 1024 {
            return Err("Recognized text too long".into());
        }
        self.write(|tx|{tx.execute("INSERT OR REPLACE INTO pastes_ocr(parent,words) SELECT id,?2 FROM clipboard_items WHERE id=?1 AND is_image=1",params![key,text])?;Ok(())})
    }
    pub fn forget_recognition(&mut self) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM pastes_ocr", [])?;
            Ok(())
        })
    }
    /// A click may copy only the part of a saved group outside the shelf.
    /// Move the original record up without saving a second, partial group.
    pub fn touch_files(&mut self, key: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE clipboard_items SET timestamp=?1 WHERE id=?2 AND file_refs IS NOT NULL",
                params![now(), key],
            )?;
            Ok(())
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
