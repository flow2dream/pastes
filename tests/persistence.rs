use pastes::{
    Result,
    files::{FileKind, FileSelection},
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
fn shelf_history_projection_follows_live_paths_without_changing_the_saved_group() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let paths = [
        s.0.join("album"),
        s.0.join("keep\nme.txt"),
        s.0.join("other.mov"),
    ];
    fs::create_dir(&paths[0])?;
    fs::write(&paths[1], "Data")?;
    fs::write(&paths[2], "Movie")?;
    let all = FileSelection::capture(paths.to_vec())?;
    let key = st.history.add_files(&all, 0)?;
    st.history.pin(&key)?;
    st.history.add_text(&all.path_text(), None, 0)?;
    let folder = st.library.link_files(&all.items()[..1], false)?.unwrap();
    let mut partial = st.snapshot()?;
    partial.hide_shelved_files();
    let visible = FileSelection::capture(paths[1..].to_vec())?;
    assert_eq!(partial.files(&key), Some(&visible));
    let pinned = partial.history.iter().find(|i| i.pinned).unwrap();
    assert_eq!(pinned.content, visible.path_text());
    st.history.touch_files(&key)?;
    st.library.link_files(all.items(), false)?;
    let mut full = st.snapshot()?;
    full.hide_shelved_files();
    assert_eq!(full.history.len(), 1);
    assert_eq!(full.history[0].content, all.path_text());
    assert!(full.history[0].files.is_none());
    assert_eq!(st.history.detail(&key)?, Payload::Files(all.clone()));
    st.library.remove(&folder, Remove::One)?;
    let mut removed = st.snapshot()?;
    removed.hide_shelved_files();
    assert_eq!(removed.files(&key).unwrap().items(), &all.items()[..1]);
    st.library.undo()?;
    let mut restored = st.snapshot()?;
    restored.hide_shelved_files();
    assert!(restored.files(&key).is_none());
    st.library.set_limit(Limit {
        count: 1,
        including_pins: false,
    })?;
    let mut limited = st.snapshot()?;
    limited.hide_shelved_files();
    assert_eq!(limited.files(&key).unwrap().items().len(), 2);
    let mut unavailable = st.snapshot()?;
    unavailable.library_error = Some("offline".into());
    unavailable.hide_shelved_files();
    assert_eq!(unavailable.files(&key), Some(&all));
    Ok(())
}
#[test]
fn text_dedup_and_blobs() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    let key = "中\0文 🦀";
    let rtf = b"{\x00\xff}";
    let exact = format!(" \n{key}\t");
    h.add_text(&exact, Some(rtf), 0)?;
    let a = h.list()?[0].id.clone();
    h.pin(&a)?;
    h.add_text(key, None, 0)?;
    assert!(!h.list()?[0].rich);
    h.add_text(&exact, Some(rtf), 0)?;
    assert!(h.list()?[0].pinned);
    assert_eq!(
        h.detail(&a)?,
        Payload::Text(exact.clone(), Some(rtf.to_vec()))
    );
    h.add_text(&exact, None, 0)?;
    h.add_text("  \r\n", None, 0)?;
    drop(h);
    let h = History::open(&s.db())?;
    assert_eq!(h.list()?.len(), 4);
    assert_eq!(h.list()?[0].content, "  \r\n");
    assert!(!h.list()?[1].rich);
    assert_eq!(h.detail(&a)?, Payload::Text(exact, Some(rtf.to_vec())));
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
fn file_history_migrates_a_legacy_database_without_rewriting_its_rows() -> Result<()> {
    let s = Sandbox::new();
    fs::create_dir_all(&s.0)?;
    let db = Connection::open(s.db())?;
    db.execute_batch("CREATE TABLE clipboard_items(id TEXT PRIMARY KEY NOT NULL, content TEXT NOT NULL, image_data BLOB,rtf_data BLOB,timestamp REAL NOT NULL,is_pinned INTEGER NOT NULL,is_image INTEGER NOT NULL)")?;
    let text = id();
    let image = id();
    db.execute(
        "INSERT INTO clipboard_items VALUES(?1,'old',NULL,x'0001',10,1,0)",
        [&text],
    )?;
    db.execute(
        "INSERT INTO clipboard_items VALUES(?1,'[Image]',x'8081',NULL,11,0,1)",
        [&image],
    )?;
    drop(db);
    let mut history = History::open(&s.db())?;
    let folder = FileSelection::capture(vec![s.0.clone()])?;
    let key = history.add_files(&folder, 0)?;
    drop(history);
    let history = History::open(&s.db())?;
    assert_eq!(history.detail(&key)?, Payload::Files(folder));
    assert_eq!(
        history.detail(&text)?,
        Payload::Text("old".into(), Some(vec![0, 1]))
    );
    assert_eq!(history.detail(&image)?, Payload::Image(vec![128, 129]));
    let list = history.list()?;
    assert_eq!(list.len(), 3);
    assert!(list[2].pinned && list[2].files.is_none() && list[1].image);
    Ok(())
}

#[test]
fn finder_group_round_trips_in_order_and_stays_distinct_from_path_text() -> Result<()> {
    let s = Sandbox::new();
    let mut history = History::open(&s.db())?;
    let paths: Vec<_> = [
        "脚本 50% #1.PDF",
        "外景.mp4",
        "一镜到底🎬.MOV",
        "notes\n草稿.docx",
        "转场.m4a",
        "素材.zip",
        "封面.png",
    ]
    .map(|name| s.0.join(name))
    .into();
    for (i, p) in paths.iter().enumerate() {
        if i == 1 {
            fs::create_dir(p)?;
        } else {
            fs::write(p, b"a")?;
        }
    }
    let group = FileSelection::capture(paths.clone())?;
    assert_eq!(
        group.items().iter().map(|x| x.kind).collect::<Vec<_>>(),
        [
            FileKind::Pdf,
            FileKind::Folder,
            FileKind::Video,
            FileKind::File,
            FileKind::Audio,
            FileKind::Archive,
            FileKind::Image
        ]
    );
    let key = history.add_files(&group, 0)?;
    history.pin(&key)?;
    let text = group.path_text();
    history.add_text(&text, Some(b"rtf"), 0)?;
    let text_id = history.list()?[0].id.clone();
    assert_ne!(text_id, key);
    assert_eq!(
        history.detail(&text_id)?,
        Payload::Text(text.clone(), Some(b"rtf".to_vec()))
    );
    let reversed = FileSelection::capture(paths.iter().rev().cloned().collect())?;
    assert_ne!(history.add_files(&reversed, 0)?, key);
    fs::write(&paths[0], b"new data")?;
    let refreshed = FileSelection::capture(paths)?;
    assert_eq!(history.add_files(&refreshed, 0)?, key);
    drop(history);
    let mut history = History::open(&s.db())?;
    let list = history.list()?;
    assert_eq!(list.len(), 3);
    assert!(list[0].pinned && !list[0].rich && !list[0].image);
    assert_eq!(list[0].content, text);
    assert_eq!(list[0].files.as_ref().unwrap().items()[0].bytes, Some(8));
    assert_eq!(history.detail(&key)?, Payload::Files(refreshed.clone()));
    history.clear()?;
    assert_eq!(history.list()?.len(), 1);
    history.delete(&key)?;
    refreshed.check_available()?;
    assert_eq!(fs::read(&refreshed.items()[0].path)?, b"new data");
    Ok(())
}

#[test]
fn files_are_references_even_for_large_movies_folders_and_links() -> Result<()> {
    let s = Sandbox::new();
    let mut store = s.store();
    let dir = s.0.join("素材");
    fs::create_dir(&dir)?;
    let video = dir.join("长视频.mp4");
    let size = 8_u64 * 1024 * 1024 * 1024;
    fs::File::create(&video)?.set_len(size)?;
    let link = s.0.join("Shortcut.png");
    std::os::unix::fs::symlink(&video, &link)?;
    let group = FileSelection::capture(vec![video.clone(), dir.clone(), link.clone()])?;
    assert_eq!(group.items()[0].bytes, Some(size));
    assert_eq!(group.items()[1].bytes, None);
    assert_eq!(group.items()[2].kind, FileKind::Symlink);
    let key = store.history.add_files(&group, 2)?;
    assert!(store.snapshot()?.shelf.is_empty());
    assert!(fs::metadata(s.db())?.len() < 128 * 1024);
    fs::rename(&video, dir.join("moved.mp4"))?;
    assert!(group.check_available().is_err());
    // Neither a missing item nor one replaced by a folder may partially paste.
    fs::create_dir(&video)?;
    assert!(group.check_available().is_err());
    drop(store);
    let mut history = History::open(&s.db())?;
    assert_eq!(history.detail(&key)?, Payload::Files(group));
    history.add_text("newer", None, 1)?;
    assert!(!history.contains(&key)?);
    assert!(link.is_symlink() && video.is_dir());
    assert_eq!(fs::metadata(dir.join("moved.mp4"))?.len(), size);
    Ok(())
}

#[test]
fn invalid_or_corrupt_file_records_cannot_replace_good_history() -> Result<()> {
    let s = Sandbox::new();
    let mut h = History::open(&s.db())?;
    assert!(FileSelection::capture(vec![]).is_err());
    for path in [
        "not/absolute",
        "file:///tmp/abc",
        "/tmp/../etc",
        "/tmp/a\0.png",
    ] {
        assert!(!FileSelection::valid_path(std::path::Path::new(path)));
    }
    h.add_text("preserve", None, 1)?;
    let before = h.list()?;
    Connection::open(s.db())?.execute_batch("CREATE TRIGGER invalid_refs AFTER INSERT ON clipboard_items BEGIN UPDATE clipboard_items SET file_refs='[]' WHERE id=NEW.id; END;")?;
    assert!(
        h.add_files(&FileSelection::capture(vec![s.0.clone()])?, 1)
            .is_err()
    );
    assert_eq!(h.list()?, before);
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
fn history_image_links_follow_visible_cards_without_touching_originals() -> Result<()> {
    let s = Sandbox::new();
    let mut store = s.store();
    let standalone = store.history.add_image(b"history only", 0, false)?;
    let key = put(&mut store, b"first");
    let first = store.library.get(&key)?.history.clone().unwrap();
    store.history.pin(&first)?;
    assert_eq!(put(&mut store, b"first"), key);
    let visible = store.snapshot()?;
    assert_eq!(visible.shelved_images(), [first.as_str()].into());
    assert!(!visible.shelved_images().contains(standalone.as_str()));
    store.library.remove(&key, Remove::One)?;
    assert!(store.snapshot()?.shelved_images().is_empty());
    assert!(
        store
            .snapshot()?
            .history
            .iter()
            .any(|row| row.id == first && row.pinned)
    );
    store.library.undo()?;
    assert!(store.snapshot()?.shelved_images().contains(first.as_str()));
    store.library.take(&key)?;
    assert!(store.snapshot()?.shelved_images().is_empty());
    store.library.give_back(&key)?;
    let mut offline = store.snapshot()?;
    assert!(offline.shelved_images().contains(first.as_str()));
    offline.library_error = Some("offline".into());
    assert!(offline.shelved_images().is_empty());
    drop(store);
    let mut store = s.store();
    assert!(store.snapshot()?.shelved_images().contains(first.as_str()));
    store.library.set_limit(Limit {
        count: 1,
        including_pins: false,
    })?;
    let second = put(&mut store, b"newest");
    let remaining = store.library.get(&second)?.history.clone().unwrap();
    assert_eq!(
        store.snapshot()?.shelved_images(),
        [remaining.as_str()].into()
    );
    assert_eq!(
        store.history.detail(&first)?,
        Payload::Image(b"first".to_vec())
    );
    assert_eq!(
        store.history.detail(&standalone)?,
        Payload::Image(b"history only".to_vec())
    );
    Ok(())
}
#[test]
fn editing_a_card_does_not_hide_an_independent_identical_history_row() -> Result<()> {
    let s = Sandbox::new();
    let mut store = s.store();
    let key = put(&mut store, b"original");
    let original = store.library.get(&key)?.clone();
    let other = store.history.add_image(b"original", 0, true)?;
    let linked = original.history.unwrap();
    assert_eq!(store.snapshot()?.shelved_images(), [linked.as_str()].into());
    store.save_image(
        b"edited",
        "copy",
        Target::Overwrite {
            key: key.clone(),
            expected: original.digest,
            returning: false,
        },
        false,
        0,
    )?;
    let changed = store.library.get(&key)?.history.clone().unwrap();
    assert_ne!(changed, linked);
    assert_eq!(
        store.snapshot()?.shelved_images(),
        [changed.as_str()].into()
    );
    for id in [other, linked] {
        assert_eq!(
            store.history.detail(&id)?,
            Payload::Image(b"original".to_vec())
        );
    }
    Ok(())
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
fn shelf_references_survive_restart_without_copying_or_cleaning_up_originals() -> Result<()> {
    let sandbox = Sandbox::new();
    let mut st = sandbox.store();
    let original = sandbox.0.join("selection");
    fs::create_dir(&original)?;
    let paths = ["nested", "cut.mov", "notes.pdf", "folder.mp4"].map(|name| original.join(name));
    fs::create_dir(&paths[0])?;
    fs::write(paths[0].join("keep.txt"), b"kept")?;
    // A sparse video is intentionally much larger than the small manifest.
    fs::File::create(&paths[1])?.set_len(4_000_000_000)?;
    fs::write(&paths[2], b"first")?;
    fs::create_dir(&paths[3])?;
    let files = FileSelection::capture(paths.to_vec())?;
    let history = st.history.add_files(&files, 10)?;
    let id = st.library.link_files(files.items(), false)?.unwrap();
    assert_eq!(st.library.link_files(files.items(), true)?.unwrap(), id);
    assert!(st.library.items().iter().all(|i| i.pinned));
    assert_eq!(st.library.items().len(), 4);
    assert_eq!(st.library.items()[1].kind, pastes::library::Kind::Movie);
    let manifest = sandbox.lib().join("library.json");
    assert_eq!(fs::read_dir(sandbox.lib())?.count(), 1);
    assert!(fs::metadata(&manifest)?.len() < 8192);
    assert_eq!(fs::read_dir(&original)?.count(), 4);
    st.history.delete(&history)?;
    drop(st);
    let mut st = sandbox.store();
    assert_eq!(st.library.visible().len(), 4);
    for (row, path) in st.library.items().iter().zip(&paths) {
        assert_eq!(st.library.path(&row.id)?, *path);
        assert!(!sandbox.lib().join(&row.filename).exists());
    }
    fs::write(&paths[2], b"second revision")?;
    let refreshed = FileSelection::capture(vec![paths[2].clone()])?;
    let doc = st.library.link_files(refreshed.items(), false)?.unwrap();
    assert_eq!(
        st.library.get(&doc)?.source.as_ref().unwrap().bytes,
        Some(15)
    );
    st.library.remove(&doc, Remove::One)?;
    st.library.undo()?;
    for row in st.library.visible() {
        st.library.remove(&row.id, Remove::One)?;
    }
    st.library.purge()?;
    assert!(st.library.items().is_empty());
    assert_eq!(fs::read(paths[0].join("keep.txt"))?, b"kept");
    assert_eq!(fs::metadata(&paths[1])?.len(), 4_000_000_000);
    assert_eq!(fs::read(&paths[2])?, b"second revision");
    assert!(paths[3].is_dir());
    assert_eq!(fs::read_dir(&original)?.count(), 4);
    Ok(())
}

#[test]
fn shelf_reference_batch_failure_leaves_no_partial_cards_and_no_recovery_deletion() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let a = s.0.join("a");
    let b = s.0.join("b");
    fs::write(&a, b"keep")?;
    fs::create_dir(&b)?;
    let files = FileSelection::capture(vec![a.clone(), b.clone()])?;
    fs::rename(&b, s.0.join("moved"))?;
    assert!(st.library.link_files(files.items(), false).is_err());
    assert!(st.library.visible().is_empty());
    assert_eq!(fs::read_dir(s.lib())?.count(), 0);
    let key = st.library.link_files(&files.items()[..1], false)?.unwrap();
    let sentinel = s.lib().join(&st.library.get(&key)?.filename);
    fs::write(&sentinel, b"unmanaged")?;
    st.library.remove(&key, Remove::One)?;
    let before = st.library.items().to_vec();
    drop(st);
    fs::write(
        s.lib().join(".pastes-purge.json"),
        serde_json::to_vec(&serde_json::json!({"before":before}))?,
    )?;
    fs::write(s.lib().join("library.json"), b"[]")?;
    let st = s.store();
    assert!(st.library.items().is_empty());
    assert_eq!(fs::read(&a)?, b"keep");
    assert_eq!(fs::read(sentinel)?, b"unmanaged");
    Ok(())
}

#[test]
fn shelf_reference_rejects_malformed_paths_on_reopen() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let path = s.0.join("movie.mov");
    fs::write(&path, b"clip")?;
    let files = FileSelection::capture(vec![path.clone()])?;
    st.library.link_files(files.items(), false)?;
    let mut saved = serde_json::to_value(st.library.items())?;
    drop(st);
    saved[0]["fileReference"]["path"] = serde_json::json!("../../not-an-absolute-path");
    let bytes = serde_json::to_vec(&saved)?;
    let manifest = s.lib().join("library.json");
    fs::write(&manifest, &bytes)?;
    assert!(Storage::open(&s.0, Limit::default()).is_err());
    assert_eq!(fs::read(manifest)?, bytes);
    assert_eq!(fs::read(path)?, b"clip");
    Ok(())
}

#[test]
fn rendered_movie_storage_preserves_original() -> Result<()> {
    let s = Sandbox::new();
    let mut st = s.store();
    let file = s.0.join("sample.mov");
    fs::write(&file, b"media")?;
    let key = st.library.store_rendered_movie(&file, false)?;
    assert_eq!(st.library.store_rendered_movie(&file, true)?, key);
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
