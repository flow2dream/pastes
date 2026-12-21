//! Assemble off the UI thread where possible, and post at most one paste.
use super::*;
use board::Prepared;
use pastes::{formats, history::History, selection::Action};

pub(super) enum Output {
    Ready(Prepared),
    Lines(Vec<(String, Option<Vec<u8>>)>),
    Pictures(Vec<Vec<u8>>),
}
impl Output {
    pub(super) fn load(
        h: &History,
        keys: &[String],
        action: Action,
        plain: bool,
        shelf_paths: &std::collections::HashSet<PathBuf>,
    ) -> Result<Self> {
        if keys.is_empty() {
            return Err("Empty selection".into());
        }
        // Reapply the exact filter from the clicked snapshot. SQLite retains
        // the original group, including links already shown on the shelf.
        let detail = |key: &str| -> Result<Payload> {
            match h.detail(key)? {
                Payload::Files(files) => files
                    .excluding(shelf_paths)
                    .map(Payload::Files)
                    .ok_or_else(|| "Selection changed".into()),
                payload => Ok(payload),
            }
        };
        if keys.len() == 1 && !plain {
            return Ok(Self::Ready(Prepared::new(detail(&keys[0])?)?));
        }
        let mut pictures = Vec::new();
        let mut files = Vec::new();
        let mut lines = Vec::new();
        let mut size = 0;
        for key in keys {
            match detail(key)? {
                Payload::Files(f) if matches!(action, Action::Files(_)) => files.push(f),
                Payload::Image(b) if action == Action::Images => {
                    size += b.len();
                    pictures.push(b)
                }
                Payload::Text(text, rich) => {
                    size += text.len() + rich.as_ref().map_or(0, Vec::len);
                    lines.push((text, if plain { None } else { rich }))
                }
                Payload::Rich(p) => {
                    let rtf = if plain {
                        None
                    } else {
                        p.first(formats::RTF).map(<[u8]>::to_vec)
                    };
                    size += p.text.len() + rtf.as_ref().map_or(0, Vec::len);
                    lines.push((p.text, rtf));
                }
                _ => return Err("Selection changed".into()),
            }
            if size > formats::MAX_PACKET {
                return Err("选择内容过大 · Selection too large".into());
            }
        }
        if pictures.len() == keys.len() {
            return Ok(Self::Pictures(pictures));
        }
        if files.len() == keys.len() {
            return Ok(Self::Ready(Prepared::Files(FileSelection::merge(files)?)));
        }
        if lines.len() != keys.len() {
            return Err("不同类型请分开选择 · Select compatible items".into());
        }
        Ok(Self::Lines(lines))
    }
    pub(super) fn finish(self) -> Result<Prepared> {
        match self {
            Self::Ready(p) => Ok(p),
            Self::Pictures(pictures) => {
                let mut total = 0.;
                let mut width = 0.0f64;
                let mut height = 0.;
                let mut layers = Vec::new();
                for bytes in pictures {
                    let rep = board::decode(&bytes)?;
                    let w = rep.pixelsWide() as f64;
                    let h = rep.pixelsHigh() as f64;
                    total += w * h;
                    width = width.max(w);
                    height += h;
                    if total > 48_000_000.
                        || width * height > 48_000_000.
                        || height > 32768.
                        || width > 32768.
                    {
                        return Err("拼图过大 · Image too large".into());
                    }
                    let cg = rep.CGImage().ok_or("Missing pixels")?;
                    layers.push((
                        NSImage::initWithCGImage_size(NSImage::alloc(), &cg, NSSize::new(w, h)),
                        w,
                        h,
                    ));
                }
                let mut s = Scene::default();
                let mut y = height;
                for (image, w, h) in layers {
                    y -= h;
                    s.image(rect(((width - w) / 2.).floor(), y, w, h), &image, 0.)
                }
                Ok(Prepared::rendered(editor::raster(pt(width, height), &s)?))
            }
            Self::Lines(lines) => {
                let text = formats::combine(lines.iter().map(|v| v.0.as_str()))?;
                if lines.iter().all(|v| v.1.is_none()) {
                    return Ok(Prepared::Text(text, None));
                }
                let joined = NSMutableAttributedString::initWithString(
                    NSMutableAttributedString::alloc(),
                    &ns(""),
                );
                let mut previous = "";
                for (s, rtf) in &lines {
                    if formats::needs_break(previous, s) {
                        joined.appendAttributedString(&NSAttributedString::initWithString(
                            NSAttributedString::alloc(),
                            &ns("\n"),
                        ))
                    }
                    let part = if let Some(bytes) = rtf {
                        board::decoded_rtf(bytes, false)
                            .ok_or("格式无法合并，请用纯文本粘贴 · Use plain text")?
                    } else {
                        NSAttributedString::initWithString(NSAttributedString::alloc(), &ns(s))
                    };
                    joined.appendAttributedString(&part);
                    previous = s;
                }
                // Never join incompatible RTF byte streams, or return a formatted
                // representation missing content from the exact text fallback.
                if joined.string().to_string().replace("\r\n", "\n") != text.replace("\r\n", "\n") {
                    return Err("样式与原文不一致，请以纯文本合并 · Choose plain text".into());
                }
                let r = unsafe {
                    joined.RTFFromRange_documentAttributes(
                        NSRange::new(0, joined.length()),
                        &NSDictionary::new(),
                    )
                }
                .ok_or("Cannot create rich text")?;
                Ok(Prepared::Text(text, Some(r.to_vec())))
            }
        }
    }
}
