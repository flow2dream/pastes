//! A copy operation can consist of several items, each with several ordered
//! representations. The visible plain text is never used to reconstruct them.
use crate::Result;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const TEXT: &str = "public.utf8-plain-text";
pub const TSV: &str = "public.utf8-tab-separated-values-text";
pub const HTML: &str = "public.html";
pub const RTF: &str = "public.rtf";
pub const RTFD: &str = "com.apple.flat-rtfd";
pub const MAX_FLAVOR: usize = 32 * 1024 * 1024;
pub const MAX_PACKET: usize = 64 * 1024 * 1024;
pub const MAX_TEXT: usize = 8 * 1024 * 1024;
pub const MAX_ITEMS: usize = 128;
pub const MAX_TYPES: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flavor {
    pub ty: String,
    pub data: Vec<u8>,
}
impl Flavor {
    pub fn new(ty: &str, data: Vec<u8>) -> Self {
        Self {
            ty: ty.into(),
            data,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub text: String,
    pub items: Vec<Vec<Flavor>>,
    pub partial: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub table: bool,
    pub partial: bool,
    pub combinable: bool,
}

// Persist data, not delivery promises, filenames, source identities or
// application-local links. Recheck the allow list on retrieval as well.
pub fn permitted(t: &str) -> bool {
    if t.len() > 180
        || !t
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return false;
    }
    let key = t.to_ascii_lowercase();
    if matches!(
        key.as_str(),
        TEXT | TSV
            | HTML
            | RTF
            | RTFD
            | "public.utf16-external-plain-text"
            | "public.utf16-plain-text"
            | "public.plain-text"
            | "public.tab-separated-values-text"
            | "public.comma-separated-values-text"
            | "public.url"
            | "public.url-name"
            | "public.png"
            | "public.tiff"
            | "public.jpeg"
            | "com.adobe.pdf"
            | "public.xhtml"
            | "public.source-code"
            | "net.daringfireball.markdown"
            | "org.openxmlformats.spreadsheetml.sheet"
            | "org.openxmlformats.wordprocessingml.document"
            | "com.apple.traditional-mac-plain-text"
    ) {
        return true;
    }
    if [
        "promise",
        "password",
        "concealed",
        "transient",
        "private",
        "security",
        "credential",
        "bookmark",
        "source",
        "owner",
        "opaque",
        "reference",
        "link",
        "token",
        "session",
        "identity",
        "paste-location",
        "file-url",
        "filepath",
    ]
    .iter()
    .any(|v| key.contains(v))
    {
        return false;
    }
    [
        "com.microsoft.excel.",
        "com.microsoft.word.",
        "com.microsoft.office.",
        "com.microsoft.powerpoint.",
        "com.apple.iwork.",
        "com.apple.numbers.",
        "com.kingsoft.wpsoffice.",
        "org.libreoffice.",
    ]
    .iter()
    .any(|v| key.starts_with(v))
        || matches!(
            key.as_str(),
            "com.microsoft.excel"
                | "com.microsoft.word"
                | "com.microsoft.biff8"
                | "com.microsoft.biff12"
                | "com.microsoft.xml-spreadsheet"
                | "com.microsoft.ooxml"
                | "com.microsoft.object-descriptor"
        )
}
pub fn tabular(t: &str) -> bool {
    let k = t.to_ascii_lowercase();
    k.contains("spreadsheet")
        || k.contains("excel")
        || k.contains("biff")
        || k.contains(".numbers.")
        || k.contains("separated-values")
}
pub fn preview(t: &str) -> bool {
    matches!(
        t,
        "public.png" | "public.tiff" | "public.jpeg" | "com.adobe.pdf"
    )
}
impl Packet {
    pub fn first(&self, t: &str) -> Option<&[u8]> {
        self.items
            .first()?
            .iter()
            .find(|f| f.ty == t)
            .map(|f| f.data.as_slice())
    }
    pub fn info(&self) -> Info {
        let table = (self.text.contains('\t')
            && self.items.iter().flatten().any(|f| preview(&f.ty)))
            || self.items.iter().flatten().any(|f| {
                tabular(&f.ty)
                    || f.ty == HTML && f.data.windows(6).any(|w| w.eq_ignore_ascii_case(b"<table"))
            });
        Info {
            table,
            partial: self.partial,
            combinable: !table
                && self.items.len() == 1
                && self.first(RTF).is_some()
                && self.first(RTFD).is_none(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        if self.items.is_empty() || self.items.len() > MAX_ITEMS || self.text.len() > MAX_TEXT {
            return Err("Invalid clipboard content size".into());
        }
        let mut total = 0;
        for fields in &self.items {
            if fields.is_empty() || fields.len() > MAX_TYPES {
                return Err("Invalid clipboard item".into());
            }
            let mut names = HashSet::new();
            for f in fields {
                total += f.data.len();
                if !permitted(&f.ty)
                    || f.data.len() > MAX_FLAVOR
                    || total > MAX_PACKET
                    || !names.insert(&f.ty)
                {
                    return Err("Invalid clipboard representation".into());
                }
                if f.ty == "public.url" && !std::str::from_utf8(&f.data).is_ok_and(web) {
                    return Err("Unsupported URL".into());
                }
            }
        }
        Ok(())
    }
    pub fn fingerprint(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        digest.update([self.partial as u8]);
        digest.update((self.text.len() as u64).to_be_bytes());
        digest.update(self.text.as_bytes());
        for item in &self.items {
            digest.update((item.len() as u64).to_be_bytes());
            for f in item {
                for v in [f.ty.as_bytes(), f.data.as_slice()] {
                    digest.update((v.len() as u64).to_be_bytes());
                    digest.update(v)
                }
            }
        }
        digest.finalize().into()
    }
    pub fn size(&self) -> usize {
        self.items.iter().flatten().map(|f| f.data.len()).sum()
    }
}
pub fn web(s: &str) -> bool {
    let s = s.trim().as_bytes();
    ["http://", "https://", "mailto:"].iter().any(|p| {
        s.get(..p.len())
            .is_some_and(|v| v.eq_ignore_ascii_case(p.as_bytes()))
    })
}
pub fn utf16(raw: &[u8]) -> Option<String> {
    if !raw.len().is_multiple_of(2) {
        return None;
    }
    let (bytes, decode) = match raw {
        [0xff, 0xfe, rest @ ..] => (rest, u16::from_le_bytes as fn([u8; 2]) -> u16),
        [0xfe, 0xff, rest @ ..] => (rest, u16::from_be_bytes as fn([u8; 2]) -> u16),
        other => (other, u16::from_ne_bytes as fn([u8; 2]) -> u16),
    };
    char::decode_utf16(bytes.chunks_exact(2).map(|v| decode([v[0], v[1]])))
        .collect::<std::result::Result<_, _>>()
        .ok()
}
/// Join boundaries, never trim a fragment (especially tabs, code and final LF).
pub fn needs_break(left: &str, right: &str) -> bool {
    !left.is_empty()
        && !right.is_empty()
        && !left.ends_with(['\r', '\n'])
        && !right.starts_with(['\r', '\n'])
}
pub fn combine<'a>(parts: impl IntoIterator<Item = &'a str>) -> Result<String> {
    let mut s = String::new();
    for p in parts {
        if p.is_empty() {
            return Err("An item has no text representation".into());
        }
        if needs_break(&s, p) {
            s.push('\n')
        }
        if s.len() + p.len() > MAX_TEXT {
            return Err("Selection is too large".into());
        }
        s.push_str(p);
    }
    Ok(s)
}

/// Text preview for a fragment which has *only* HTML. Keep source bytes for
/// paste. Never start a WebView or load a URL to generate the preview.
pub fn html_text(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    let mut hidden = None::<String>;
    let mut cell = false;
    loop {
        let (part, more) = match rest.split_once('<') {
            Some((t, r)) => (t, Some(r)),
            None => (rest, None),
        };
        if hidden.is_none() {
            let mut t = part;
            while let Some((a, b)) = t.split_once('&') {
                out.push_str(a);
                t = b;
                let Some(code) = b
                    .as_bytes()
                    .iter()
                    .take(18)
                    .position(|v| *v == b';')
                    .map(|i| &b[..i])
                else {
                    out.push('&');
                    continue;
                };
                let value = match code {
                    "amp" => Some('&'),
                    "nbsp" => Some('\u{a0}'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    x if x.starts_with("#x") => u32::from_str_radix(&x[2..], 16)
                        .ok()
                        .and_then(char::from_u32),
                    x if x.starts_with('#') => x[1..].parse().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(c) = value {
                    out.push(c);
                    t = &b[code.len() + 1..]
                } else {
                    out.push('&')
                }
            }
            out.push_str(t);
        }
        let Some(m) = more else { break };
        let Some((tag, r)) = m.split_once('>') else {
            break;
        };
        rest = r;
        let key = tag
            .split_ascii_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        if let Some(h) = &hidden {
            if key.strip_prefix('/') == Some(h) {
                hidden = None
            }
            continue;
        }
        match key.as_str() {
            "head" | "script" | "style" => hidden = Some(key),
            "td" | "th" => {
                if cell {
                    out.push('\t')
                }
                cell = true
            }
            "br" => out.push('\n'),
            "/tr" | "/p" | "/div" | "/li" => {
                if !out.ends_with('\n') {
                    out.push('\n')
                }
                cell = false
            }
            _ => {}
        }
    }
    out
}
