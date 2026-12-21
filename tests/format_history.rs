use pastes::{
    Result,
    formats::{self, Flavor, Packet},
    history::{History, Payload},
    selection::{Action, Picks},
};
use std::path::PathBuf;
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("Pastes-{}", pastes::id())))
    }
    fn file(&self) -> PathBuf {
        self.0.join("history.db")
    }
    fn open(&self) -> History {
        History::open(&self.file()).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn sample(s: &str) -> Packet {
    Packet {
        text: s.into(),
        items: vec![vec![
            Flavor::new("public.html", format!("<b>{s}</b>").into_bytes()),
            Flavor::new(formats::TEXT, s.as_bytes().to_vec()),
        ]],
        partial: false,
    }
}
#[test]
fn formats_survive_reopen_and_dedup_only_exact_copies() -> Result<()> {
    let s = Scratch::new();
    let mut h = s.open();
    let value = Payload::Rich(sample("  A\tB\r\n"));
    let id = h.remember(&value, 0)?;
    h.pin(&id)?;
    let p = h.remember(&Payload::Text("  A\tB\r\n".into(), None), 0)?;
    assert_ne!(p, id);
    assert!(!h.list()?[0].rich);
    assert_eq!(h.remember(&value, 0)?, id);
    let mut changed = sample("  A\tB\r\n");
    changed.items[0].reverse();
    assert_ne!(h.remember(&Payload::Rich(changed), 0)?, id);
    assert_eq!(h.list()?.len(), 3);
    h.clear()?;
    drop(h);
    let mut h = s.open();
    assert_eq!(h.detail(&id)?, value);
    assert_eq!(h.list()?.len(), 1);
    h.delete(&id)?;
    let c = rusqlite::Connection::open(s.file())?;
    for table in ["pastes_formats", "pastes_representations"] {
        assert_eq!(
            c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))?,
            0
        );
    }
    Ok(())
}
#[test]
fn table_preview_is_not_the_document_and_lost_slots_are_rejected() -> Result<()> {
    let s = Scratch::new();
    let mut h = s.open();
    let mut a = sample("\t费用\r\n\t24\r\n");
    a.items[0].push(Flavor::new(formats::TSV, a.text.as_bytes().to_vec()));
    a.items[0].push(Flavor::new("public.png", vec![0, 1, 2]));
    let id = h.remember(&Payload::Rich(a), 0)?;
    let item = &h.list()?[0];
    assert!(!item.image && item.info.table && !item.info.combinable);
    rusqlite::Connection::open(s.file())?
        .execute("DELETE FROM pastes_representations WHERE slot=1", [])?;
    assert!(h.detail(&id).is_err());
    h.add_text("new", None, 1)?;
    assert!(!h.contains(&id)?);
    Ok(())
}
#[test]
fn multilingual_url_and_unicode_text() {
    assert!(formats::web("http://例子.测试"));
    assert!(formats::web("HTTPS://中文"));
    assert!(!formats::web("file:///some/path"));
    for data in [
        "\u{feff}\t你好😀\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
        "\u{feff}\t你好😀\n"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect(),
    ] {
        assert_eq!(formats::utf16(&data).unwrap(), "\t你好😀\n");
    }
    assert!(formats::utf16(&[0]).is_none());
}
#[test]
fn block_private_and_unsafe_formats() {
    for bad in [
        "public.file-url",
        "com.apple.pasteboard.promised-file-url",
        "com.microsoft.excel.session",
        "org.nspasteboard.ConcealedType",
        "com.microsoft.word.security-token",
        "dyn.unknown",
        "com.microsoft.office.identity",
        "bad\nname",
    ] {
        assert!(!formats::permitted(bad), "{bad}")
    }
    for ok in [
        formats::TSV,
        formats::RTFD,
        "com.microsoft.excel.xls.biff8",
        "public.html",
    ] {
        assert!(formats::permitted(ok))
    }
    let mut a = sample("text");
    a.items[0].push(Flavor::new("public.url", b"file:///tmp/path".to_vec()));
    assert!(a.validate().is_err());
}
#[test]
fn ocr_text_follows_its_image_lifetime() -> Result<()> {
    let s = Scratch::new();
    let mut h = s.open();
    let id = h.add_image(b"fake", 0, false)?;
    h.set_recognition(&id, "日报")?;
    assert_eq!(h.list()?[0].ocr.as_deref(), Some("日报"));
    h.forget_recognition()?;
    assert!(h.list()?[0].ocr.is_none());
    h.set_recognition(&id, "ok")?;
    h.delete(&id)?;
    h.set_recognition(&id, "stale")?;
    let c = rusqlite::Connection::open(s.file())?;
    assert_eq!(
        c.query_row("SELECT count(*) FROM pastes_ocr", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}
#[test]
fn order_is_stable_across_changes_and_reselects() -> Result<()> {
    let mut p = Picks::default();
    let visible = ["c", "b", "a"];
    p.select("a", false, &visible)?;
    p.select("c", true, &visible)?;
    assert_eq!(p.ids(), ["a", "b", "c"]);
    p.select("b", false, &visible)?;
    p.select("b", false, &visible)?;
    assert_eq!(p.ids(), ["a", "c", "b"]);
    assert_eq!(p.action(&[]), Action::Missing);
    let s = Scratch::new();
    let mut h = s.open();
    h.add_text("a", None, 0)?;
    let key = h.list()?[0].id.clone();
    let i = h.add_image(b"image", 0, false)?;
    p.start();
    p.select(&key, false, &[])?;
    p.select(&i, false, &[])?;
    assert_eq!(p.action(&h.list()?), Action::Mixed);
    h.delete(&i)?;
    assert_eq!(p.action(&h.list()?), Action::Missing);
    Ok(())
}
#[test]
fn boundaries() {
    assert_eq!(
        formats::combine(["  a\r\n", "\tb", "c\n"]).unwrap(),
        "  a\r\n\tb\nc\n"
    );
    assert!(formats::combine(["a", ""]).is_err());
    assert_eq!(
        formats::html_text("<head>private</head><b>中&amp;文</b><script>ignored()</script>"),
        "中&文"
    );
}
