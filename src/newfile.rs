//! Creation is intentionally separate from atomic_replace (which replaces
//! a destination). The final filename is always opened exclusively.
use crate::Result;
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
/// Finder and the macOS folder Service share the same ordered format list.
/// Only the first four appear directly under New File in Finder.
pub const QUICK_COUNT: usize = 4;
pub const TYPES: &[&str] = &[
    "txt", "md", "docx", "xlsx", "rtf", "csv", "tsv", "json", "xml", "yaml", "toml", "html", "css",
    "py", "js", "ts", "rs", "swift", "java", "go", "cpp",
];
pub fn separator_before(ext: &str) -> bool {
    matches!(ext, "docx" | "json" | "py")
}
pub fn label(ext: &str, en: bool) -> &str {
    match ext {
        "txt" => {
            if en {
                "Text File"
            } else {
                "文本文档"
            }
        }
        "md" => "Markdown",
        "docx" => {
            if en {
                "Word Document"
            } else {
                "Word 文档"
            }
        }
        "xlsx" => {
            if en {
                "Excel Workbook"
            } else {
                "Excel 工作簿"
            }
        }
        "rtf" => {
            if en {
                "Rich Text (.rtf)"
            } else {
                "富文本 (.rtf)"
            }
        }
        "csv" => "CSV",
        "tsv" => "TSV",
        "json" => "JSON",
        "xml" => "XML",
        "yaml" => "YAML",
        "toml" => "TOML",
        "html" => "HTML",
        "css" => "CSS",
        "py" => "Python (.py)",
        "js" => "JavaScript (.js)",
        "ts" => "TypeScript (.ts)",
        "rs" => "Rust (.rs)",
        "swift" => "Swift",
        "java" => "Java",
        "go" => "Go",
        "cpp" => "C++ (.cpp)",
        _ => ext,
    }
}
pub fn symbol(ext: &str) -> &'static str {
    match ext {
        "txt" => "doc.text",
        "md" => "textformat",
        "docx" | "rtf" => "doc.richtext",
        "xlsx" | "csv" | "tsv" => "tablecells",
        "json" | "xml" | "yaml" | "toml" => "curlybraces",
        _ => "chevron.left.forwardslash.chevron.right",
    }
}
pub fn blank(ext: &str) -> Result<&'static [u8]> {
    Ok(match ext{
        "docx"=>include_bytes!("../assets/Templates/Blank.docx"),
        "xlsx"=>include_bytes!("../assets/Templates/Blank.xlsx"),
        "rtf"=>br"{\rtf1\ansi\deff0{\fonttbl{\f0 Helvetica;}}\f0\fs24\par}",
        "json"=>b"{}\n",
        "html"=>b"<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n  <meta charset=\"utf-8\">\n  <title></title>\n</head>\n<body>\n\n</body>\n</html>\n",
        "xml"=>b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<root/>\n",
        t if TYPES.contains(&t)=>b"",
        _=>return Err("Unsupported document type".into()),
    })
}
pub fn validate_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.trim() == s
        && !s.starts_with('.')
        && !s.contains(['/', ':', '\\'])
        && !s.chars().any(|c| c.is_control())
        && s.len() <= 230
}
pub fn create(parent: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    Ok(create_for_rename(parent, stem, ext, bytes)?.path)
}

/// Keep the original descriptor while waiting for Finder to select this file.
/// A file moved or replaced at the same path must not receive a late Return.
#[derive(Debug)]
pub struct CreatedFile {
    path: PathBuf,
    handle: fs::File,
}
impl CreatedFile {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn current(&self) -> bool {
        matches!((self.handle.metadata(), self.path.symlink_metadata()), (Ok(a), Ok(b))
            if b.is_file() && a.dev() == b.dev() && a.ino() == b.ino())
    }
}
pub fn create_for_rename(
    parent: &Path,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<CreatedFile> {
    if !parent.is_absolute()
        || !parent.symlink_metadata()?.is_dir()
        || !validate_name(stem)
        || ext.is_empty()
        || ext.len() > 16
        || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
        || stem.len() + ext.len() > 245
    {
        return Err("文件名或目标文件夹无效 · Invalid filename or folder".into());
    }
    for n in 1..=10_000 {
        let filename = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {n}.{ext}")
        };
        let file = parent.join(filename);
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&file)
        {
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
            Ok(mut f) => {
                if let Err(err) = f.write_all(bytes).and_then(|_| f.sync_all()) {
                    if let (Ok(a), Ok(b)) = (f.metadata(), file.symlink_metadata())
                        && a.dev() == b.dev()
                        && a.ino() == b.ino()
                    {
                        let _ = fs::remove_file(&file);
                    }
                    return Err(err.into());
                }
                return Ok(CreatedFile {
                    path: file,
                    handle: f,
                });
            }
        }
    }
    Err("No available filename".into())
}
/// Only a directory hint and a fixed menu choice cross the extension boundary.
/// Parsing does not establish trust. The host must verify the Apple event's
/// sender before dispatching any request.
pub fn request_url(ext: &str, path: &Path) -> String {
    use std::fmt::Write;
    let mut s = format!("pastes-new://compose/{ext}/");
    if let Some(p) = path.to_str() {
        for b in p.as_bytes() {
            write!(s, "{b:02x}").unwrap()
        }
    }
    s
}
pub fn parse_request(value: &str) -> Option<(&'static str, PathBuf)> {
    let (kind, body) = value
        .strip_prefix("pastes-new://compose/")?
        .split_once('/')?;
    let &ext = TYPES.iter().find(|&&ext| ext == kind)?;
    if body.is_empty() || body.len() > 8192 || body.len() % 2 != 0 || !body.is_ascii() {
        return None;
    }
    let raw = body
        .as_bytes()
        .chunks_exact(2)
        .map(|v| u8::from_str_radix(std::str::from_utf8(v).ok()?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let dir = String::from_utf8(raw).ok()?;
    if !dir.starts_with('/')
        || dir.chars().any(|c| c.is_control())
        || dir.split('/').any(|p| matches!(p, "." | ".."))
    {
        return None;
    }
    Some((ext, dir.into()))
}
