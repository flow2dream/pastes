use pastes::{
    Result,
    history::{History, Payload},
    id,
    library::{Library, Limit, Remove, Target},
    storage::Storage,
};
use rusqlite::Connection;
use std::{fs, path::PathBuf};
struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("PastesTest-{}", id())))
    }
    fn db(&self) -> PathBuf {
        self.0.join("clipboard.sqlite")
    }
    fn store(&self) -> Storage {
        Storage::open(&self.0, Limit::default()).unwrap()
    }
    fn lib(&self) -> PathBuf {
        self.0.join("CaptureLibrary")
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn text_dedup_and_blobs() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    let key = "中\0文 🦀";
    let rtf = b"{\x00\xff}";
    h.add_text(&format!(" \n{key}\t"), Some(rtf), 0)?;
    let a = h.list()?[0].id.clone();
    h.pin(&a)?;
    h.add_text("b", None, 0)?;
    h.add_text(key, None, 0)?;
    assert!(h.list()?[0].pinned);
    assert_eq!(h.detail(&a)?, Payload::Text(key.into(), Some(rtf.to_vec())));
    h.add_text(key, Some(&[]), 0)?;
    h.add_text("  \r\n", None, 0)?;
    drop(h);
    let h = History::open(&s.db())?;
    assert_eq!(h.list()?.len(), 2);
    assert_eq!(h.detail(&a)?, Payload::Text(key.into(), Some(vec![])));
    Ok(())
}
#[test]
fn image_dedup_pinned_and_empty() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    let id = h.add_image(&[], 0, false)?;
    h.pin(&id)?;
    let data = [0, 1, 2, 255, 0];
    let other = h.add_image(&data, -1, false)?;
    assert_eq!(h.add_image(&[], 0, false)?, id);
    assert_ne!(h.add_image(&[], 0, true)?, id);
    drop(h);
    let h = History::open(&s.db())?;
    assert_eq!(h.list()?.len(), 3);
    assert_eq!(h.detail(&other)?, Payload::Image(data.to_vec()));
    assert_eq!(h.detail(&id)?, Payload::Image(vec![]));
    Ok(())
}
#[test]
fn pins_outlive_limits() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    for t in ["a", "b"] {
        h.add_text(t, None, 2)?;
        h.pin(&h.list()?[0].id)?;
    }
    h.add_text("c", None, 1)?;
    assert_eq!(h.list()?.len(), 2);
    assert!(h.list()?.iter().all(|i| i.pinned));
    let old = h.list()?[1].id.clone();
    h.pin(&old)?;
    h.add_text("d", None, 2)?;
    assert!(!h.contains(&old)?);
    h.clear()?;
    assert_eq!(h.list()?.len(), 1);
    h.delete(&h.list()?[0].id)?;
    assert!(History::open(&s.db())?.list()?.is_empty());
    Ok(())
}
#[test]
fn corrupt_db_is_preserved() -> Result<()> {
    let s = Sandbox::new();
    fs::create_dir_all(&s.0)?;
    fs::write(s.db(), b"Invalid data\0")?;
    assert!(History::open(&s.db()).is_err());
    assert_eq!(fs::read(s.db())?, b"Invalid data\0");
    Ok(())
}
#[test]
fn failed_prune_rolls_back() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    h.add_text("old", None, 1)?;
    let before = h.list()?;
    Connection::open(s.db())?.execute_batch("CREATE TRIGGER blocked BEFORE DELETE ON clipboard_items BEGIN SELECT RAISE(ABORT,'fail'); END;")?;
    assert!(h.add_text("new", None, 1).is_err());
    assert_eq!(h.list()?, before);
    Ok(())
}
fn put(store: &mut Storage, bytes: &[u8]) -> String {
    store
        .save_image(bytes, "image.png", Target::Copy, false, 0)
        .unwrap()
}
#[test]
fn single_writer_and_file_isolation() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    assert!(Storage::open(&s.0, Limit::default()).is_err());
    let key = put(&mut st, b"a");
    assert_eq!(put(&mut st, b"a"), key);
    let file = st.library.path(&key)?;
    st.library.remove(&key, Remove::One)?;
    assert!(file.exists());
    assert!(st.library.visible().is_empty());
    st.library.undo()?;
    assert_eq!(st.library.visible()[0].id, key);
    st.library.remove(&key, Remove::One)?;
    st.library.purge()?;
    assert!(!file.exists());
    assert_eq!(st.history.list()?.len(), 1);
    assert!(!st.library.can_undo());
    Ok(())
}
#[test]
fn directional_delete_includes_pins_and_undo_is_grouped() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let a = put(&mut st, b"a");
    let b = put(&mut st, b"b");
    let c = put(&mut st, b"c");
    st.library.pin(&c)?;
    assert_eq!(st.library.visible()[0].id, c);
    st.library.remove(&b, Remove::Left)?;
    assert_eq!(st.library.visible().len(), 1);
    st.library.undo()?;
    assert_eq!(st.library.visible().len(), 3);
    assert!(st.library.get(&c)?.pinned);
    assert!(!st.library.get(&a)?.hidden);
    Ok(())
}
#[test]
fn held_images_do_not_count_and_repeated_imports_are_independent() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let a = put(&mut st, b"a");
    st.library.take(&a)?;
    assert!(st.library.take(&a).is_err());
    let b = put(&mut st, b"a");
    assert_ne!(a, b);
    st.library.set_limit(Limit {
        count: 1,
        including_pins: true,
    })?;
    assert!(!st.library.get(&b)?.hidden);
    st.library.give_back(&a)?;
    assert!(st.library.get(&b)?.hidden);
    assert_eq!(st.library.visible()[0].id, a);
    Ok(())
}
#[test]
fn adaptive_limits_count_pins() -> Result<()> {
    for adaptive in [false, true] {
        let s = Sandbox::new();
        let mut st = s.store();
        let a = put(&mut st, b"a");
        st.library.pin(&a)?;
        put(&mut st, b"b");
        put(&mut st, b"c");
        st.library.set_limit(Limit {
            count: 1,
            including_pins: adaptive,
        })?;
        assert_eq!(st.library.visible().len(), if adaptive { 1 } else { 2 });
        assert!(st.library.get(&a)?.pinned);
    }
    Ok(())
}
#[test]
fn overwrite_retains_pin_and_detects_conflict() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let a = put(&mut st, b"a");
    st.library.pin(&a)?;
    let original = st.library.path(&a)?;
    let t = Target::Overwrite {
        key: a.clone(),
        expected: st.library.get(&a)?.digest.clone(),
        returning: false,
    };
    st.save_image(b"b", "new", t.clone(), false, 0)?;
    assert!(st.save_image(b"c", "new", t, false, 0).is_err());
    assert_eq!(fs::read(original)?, b"a");
    assert_eq!(fs::read(st.library.path(&a)?)?, b"b");
    assert!(st.library.get(&a)?.pinned);
    assert_eq!(st.history.list()?.len(), 2);
    Ok(())
}
#[test]
fn malformed_manifest_is_not_replaced() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    put(&mut st, b"a");
    drop(st);
    let path = s.lib().join("library.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
    for name in ["../out.png", "/absolute.png", ".hidden", "library.json", ""] {
        value[0]["filename"] = name.into();
        let bytes = serde_json::to_vec(&value)?;
        fs::write(&path, &bytes)?;
        assert!(Library::open(s.lib(), None).is_err());
        assert_eq!(fs::read(&path)?, bytes);
    }
    Ok(())
}
#[test]
fn failed_manifest_and_late_sqlite_failure_leave_no_orphans() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let path = s.lib().join("library.json");
    fs::create_dir(&path)?;
    assert!(
        st.save_image(b"X", "abc", Target::Snapshot, false, 0)
            .is_err()
    );
    assert!(st.history.list()?.is_empty());
    assert_eq!(fs::read_dir(s.lib())?.count(), 1);
    fs::remove_dir(path)?;
    let k = put(&mut st, b"a");
    let before = st.library.items().to_vec();
    let conn = Connection::open(s.db())?;
    conn.execute_batch("CREATE TRIGGER late AFTER INSERT ON clipboard_items BEGIN UPDATE clipboard_items SET timestamp='bad' WHERE id=NEW.id; END;")?;
    assert!(
        st.save_image(b"b", "a", Target::Snapshot, false, 0)
            .is_err()
    );
    drop(st);
    let mut st = s.store();
    assert_eq!(st.library.items(), before);
    assert_eq!(st.history.list()?.len(), 1);
    assert!(st.library.get(&k).is_ok());
    conn.execute_batch("DROP TRIGGER late")?;
    put(&mut st, b"b");
    assert_eq!(st.library.items().len(), 2);
    Ok(())
}
#[test]
fn crash_recovery_resolves_both_sides_of_commit() -> Result<()> {
    for committed in [true, false] {
        let s = Sandbox::new();
        let mut st = s.store();
        put(&mut st, b"1");
        let before = st.library.items().to_vec();
        put(&mut st, b"2");
        let after = st.library.items().to_vec();
        let token = if committed {
            st.history.committed_media_token()?.unwrap()
        } else {
            id()
        };
        drop(st);
        fs::write(
            s.lib().join(".pastes-operation.json"),
            serde_json::to_vec(&serde_json::json!({"token":token,"before":before,"after":after}))?,
        )?;
        let st = s.store();
        assert_eq!(st.library.items().len(), if committed { 2 } else { 1 });
        assert!(!s.lib().join(".pastes-operation.json").exists());
    }
    Ok(())
}
#[test]
fn movie_copies_preserve_original() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let file = s.0.join("sample.mov");
    fs::write(&file, b"media")?;
    let key = st.library.import_movie(&file, false)?;
    assert_eq!(st.library.import_movie(&file, true)?, key);
    assert!(st.library.get(&key)?.pinned);
    st.library.remove(&key, Remove::One)?;
    st.library.purge()?;
    assert_eq!(fs::read(file)?, b"media");
    Ok(())
}

#[test]
fn damaged_manifest_keeps_history_usable_without_replacing_it() -> Result<()> {
    let s = Sandbox::new();
    fs::create_dir_all(s.lib())?;
    let original = b"[damaged-media-manifest";
    let path = s.lib().join("library.json");
    fs::write(&path, original)?;
    assert!(Storage::open(&s.0, Limit::default()).is_err());
    let (worker, snap) = pastes::storage::Worker::start(s.0.clone(), Limit::default())?;
    assert!(snap.library_error.is_some());
    let (tx, rx) = std::sync::mpsc::channel();
    worker.submit(move |store| {
        let job = || -> Result<()> {
            store.history.add_text("history still works", None, 20)?;
            assert!(store.library.purge().is_err());
            assert!(store.library.set_limit(Limit::default()).is_err());
            assert!(
                store
                    .save_image(b"x", "bad", Target::Copy, false, 0)
                    .is_err()
            );
            assert!(store.snapshot()?.library_error.is_some());
            Ok(())
        };
        tx.send({
            let mut job = job;
            job()
        })
        .unwrap();
    })?;
    drop(worker);
    rx.recv()??;
    assert_eq!(fs::read(&path)?, original);
    assert_eq!(fs::read_dir(s.lib())?.count(), 1);
    assert_eq!(
        History::open(&s.db())?.list()?[0].content,
        "history still works"
    );
    Ok(())
}
#[test]
fn bad_uuid_or_content_in_trigger_rolls_back_both_stores() -> Result<()> {
    for set in [
        "id='XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX'",
        "content=CAST(x'FE' AS TEXT)",
        "image_data=NULL",
    ] {
        let s = Sandbox::new();
        let mut store = s.store();
        let before = put(&mut store, b"before");
        Connection::open(s.db())?.execute_batch(&format!("CREATE TRIGGER invalidate AFTER INSERT ON clipboard_items BEGIN UPDATE clipboard_items SET {set} WHERE id=NEW.id; END;"))?;
        assert!(
            store
                .save_image(b"bad", "bad", Target::Snapshot, false, 0)
                .is_err()
        );
        assert_eq!(store.history.list()?.len(), 1);
        assert_eq!(store.library.items().len(), 1);
        assert_eq!(store.library.items()[0].id, before);
        assert_eq!(fs::read_dir(s.lib())?.count(), 2);
    }
    Ok(())
}
#[test]
fn dropping_a_worker_finishes_accepted_writes() -> Result<()> {
    let s = Sandbox::new();
    let (worker, _) = pastes::storage::Worker::start(s.0.clone(), Limit::default())?;
    for i in 0..25 {
        worker.submit(move |s| s.history.add_text(&format!("row-{i}"), None, 0).unwrap())?;
    }
    drop(worker);
    let rows = s.store().history.list()?;
    assert_eq!(rows.len(), 25);
    assert_eq!(rows[0].content, "row-24");
    Ok(())
}

#[test]
fn interrupted_purge_resumes_only_after_manifest_commit() -> Result<()> {
    for committed in [false, true] {
        let s = Sandbox::new();
        let mut st = s.store();
        let a = put(&mut st, b"A");
        let b = put(&mut st, b"B");
        let kept = put(&mut st, b"keep");
        let a_file = st.library.path(&a)?;
        let b_file = st.library.path(&b)?;
        st.library.remove(&a, Remove::One)?;
        st.library.remove(&b, Remove::One)?;
        let before = st.library.items().to_vec();
        let after = st.library.visible();
        drop(st);
        let journal = s.lib().join(".pastes-purge.json");
        fs::write(
            &journal,
            serde_json::to_vec(&serde_json::json!({"before":before}))?,
        )?;
        if committed {
            fs::write(s.lib().join("library.json"), serde_json::to_vec(&after)?)?;
            fs::remove_file(&a_file)?;
        }
        let st = s.store();
        assert!(!journal.exists());
        assert_eq!(st.library.items().len(), if committed { 1 } else { 3 });
        assert_eq!(a_file.exists(), !committed);
        assert_eq!(b_file.exists(), !committed);
        assert_eq!(fs::read(st.library.path(&kept)?)?, b"keep");
        assert_eq!(st.history.list()?.len(), 3);
    }
    Ok(())
}

#[test]
fn purge_preserves_conflicting_manifest_and_invalid_files() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let k = put(&mut st, b"hidden");
    let media = st.library.path(&k)?;
    st.library.remove(&k, Remove::One)?;
    let manifest = s.lib().join("library.json");
    let saved = fs::read(&manifest)?;
    fs::write(&manifest, b"[]")?;
    assert!(st.library.purge().is_err());
    assert_eq!(fs::read(&manifest)?, b"[]");
    assert_eq!(fs::read(&media)?, b"hidden");
    fs::write(&manifest, &saved)?;
    let outside = s.0.join("original.png");
    fs::rename(&media, &outside)?;
    std::os::unix::fs::symlink(&outside, &media)?;
    assert!(st.library.purge().is_err());
    assert!(st.library.can_undo());
    assert_eq!(fs::read(&manifest)?, saved);
    assert_eq!(fs::read(&outside)?, b"hidden");
    assert!(!s.lib().join(".pastes-purge.json").exists());
    Ok(())
}

#[test]
fn recovery_discards_only_the_staged_bytes_of_an_uncommitted_image() -> Result<()> {
    for changed in [false, true] {
        let s = Sandbox::new();
        let mut st = s.store();
        let old = put(&mut st, b"old");
        let original = st.library.path(&old)?;
        let before = st.library.items().to_vec();
        let new = put(&mut st, b"new");
        let file = st.library.path(&new)?;
        let after = st.library.items().to_vec();
        let filename = st.library.get(&new)?.filename.clone();
        drop(st);
        fs::write(
            s.lib().join(".pastes-operation.json"),
            serde_json::to_vec(&serde_json::json!({
                "token": id(), "before": before, "after": after, "created": filename
            }))?,
        )?;
        if changed {
            fs::write(&file, b"replacement")?;
        }
        let st = s.store();
        assert_eq!(st.library.items(), before);
        assert_eq!(fs::read(original)?, b"old");
        assert_eq!(file.exists(), changed);
        if changed {
            assert_eq!(fs::read(file)?, b"replacement");
        }
    }
    Ok(())
}
