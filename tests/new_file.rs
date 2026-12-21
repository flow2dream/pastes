use pastes::{Result, newfile::*};
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(pastes::id());
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn reject_unsafe_names() {
    for name in [
        "",
        "  ",
        ".private",
        "..",
        "/a",
        "name/child",
        "a:b",
        "abc\\def",
        "x\0x",
        "x\ry",
        "x\ny",
    ] {
        assert!(!validate_name(name))
    }
    assert!(!validate_name(&"中".repeat(85)));
}
#[test]
fn safe_requests_and_paths() {
    let path = Path::new("/Users/Test/演示 12#&?/📷.folder");
    for &ext in TYPES {
        assert_eq!(
            parse_request(&request_url(ext, path)),
            Some((ext, path.to_owned()))
        );
    }
    for legacy in ["clip", "template", "choose", "png", "jpg"] {
        assert!(parse_request(&request_url(legacy, path)).is_none());
    }
    for p in [
        "relative",
        "/tmp/../Desktop",
        "/tmp/./Desktop",
        "/a\0b",
        "/home/tab\there",
        "/a\nb",
    ] {
        assert!(parse_request(&request_url("txt", Path::new(p))).is_none())
    }
    for u in [
        "pastes-new://compose/txt/",
        "pastes-new://compose/txt/f",
        "pastes-new://compose/txt/2f?write=true",
        "pastes-new://compose/txt/ff",
        "pastes-new://compose/doc/2f",
        "pastes-new://compose/sh/",
        "pastes-new://create/py/2f",
        "pastes-new://compose/clip/--",
        "https://compose/clip/",
    ] {
        assert!(parse_request(u).is_none(), "{u}")
    }
}
#[test]
fn concurrent_creation_does_not_replace_or_follow_any_entry() -> Result<()> {
    let tmp = Scratch::new();
    let dir = &tmp.0;
    let old = create(dir, "工作记录", "md", b"keep")?;
    symlink(&old, dir.join("工作记录 2.md"))?;
    let paths = std::thread::scope(|scope| {
        (0..12)
            .map(|n| {
                scope.spawn(move || {
                    create(dir, "工作记录", "md", format!("\t{n}\n").as_bytes()).unwrap()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(paths.iter().collect::<HashSet<_>>().len(), 12);
    assert_eq!(fs::read(old)?, b"keep");
    for (n, file) in paths.iter().enumerate() {
        assert_eq!(fs::read_to_string(file)?, format!("\t{n}\n"))
    }
    assert!(create(dir, "../invalid", "md", b"").is_err());
    assert!(create(dir, "ok", "../md", b"").is_err());
    let alias = dir.join("symlink");
    symlink(dir, &alias)?;
    assert!(create(&alias, "ok", "md", b"").is_err());
    Ok(())
}
#[test]
fn ready_for_rename_means_already_created_and_numbered() -> Result<()> {
    let tmp = Scratch::new();
    let first = create_for_rename(&tmp.0, "未命名", "docx", blank("docx")?)?;
    let next = create_for_rename(&tmp.0, "未命名", "docx", blank("docx")?)?;
    assert!(first.current() && next.current());
    assert_eq!(next.path(), tmp.0.join("未命名 2.docx"));
    assert_eq!(fs::read(next.path())?, blank("docx")?);
    drop(next);
    assert!(tmp.0.join("未命名 2.docx").is_file());
    Ok(())
}
#[test]
fn finder_target_must_still_be_the_exact_file_created() -> Result<()> {
    let tmp = Scratch::new();
    let file = create_for_rename(&tmp.0, "未命名", "xlsx", b"original")?;
    let moved = tmp.0.join("moved.xlsx");
    assert!(file.current());
    fs::rename(file.path(), &moved)?;
    assert!(!file.current());
    symlink(&moved, file.path())?;
    assert!(!file.current());
    fs::remove_file(file.path())?;
    fs::write(file.path(), b"replacement")?;
    assert!(!file.current());
    drop(file);
    assert_eq!(fs::read(&moved)?, b"original");
    assert_eq!(fs::read(tmp.0.join("未命名.xlsx"))?, b"replacement");
    Ok(())
}
#[test]
fn every_listed_format_has_an_openable_blank_document() -> Result<()> {
    for ext in TYPES {
        let bytes = blank(ext)?;
        match *ext {
            "docx" | "xlsx" => {
                assert!(bytes.starts_with(b"PK\x03\x04"));
                assert!(bytes.windows(19).any(|x| x == b"[Content_Types].xml"))
            }
            "json" => assert!(serde_json::from_slice::<serde_json::Value>(bytes).is_ok()),
            "rtf" => assert!(bytes.starts_with(br"{\rtf")),
            _ => (),
        }
    }
    assert!(blank("nonsense").is_err());
    Ok(())
}
#[test]
fn finder_offers_quick_and_nested_formats_once_each() {
    assert_eq!(&TYPES[..QUICK_COUNT], &["txt", "md", "docx", "xlsx"]);
    assert_eq!(TYPES.len(), 21);
    assert_eq!(TYPES.iter().collect::<HashSet<_>>().len(), TYPES.len());
    assert!(!separator_before(TYPES[0]) && !separator_before(TYPES[QUICK_COUNT]));
    for en in [false, true] {
        let mut labels = HashSet::new();
        for &ext in TYPES {
            let title = label(ext, en);
            assert!(!title.is_empty() && !title.ends_with('…'));
            assert!(labels.insert(title));
            assert!(!symbol(ext).is_empty());
        }
    }
}
