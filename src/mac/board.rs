//! Poll once per generation. Never inspect content after a private marker.
use super::*;
use objc2::ClassType;
use objc2_core_graphics::{CGEvent, CGEventFlags, CGPreflightPostEventAccess};
use pastes::formats::{self, Flavor, Packet};
use pastes::policy;
use std::time::Instant;
const STRING: &str = "public.utf8-plain-text";
const RTF: &str = "public.rtf";
const TIFF: &str = "public.tiff";
const PNG: &str = "public.png";
const FILE: &str = "public.file-url";
const URL: &str = "public.url";
const NAMES: &str = "NSFilenamesPboardType";
pub fn image(data: &[u8]) -> Option<R<NSImage>> {
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(data))
}
pub fn as_png(bitmap: &NSBitmapImageRep) -> Result<Vec<u8>> {
    // Empty properties means use native lossless PNG defaults.
    unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .map(|d| d.to_vec())
    .ok_or_else(|| "Could not encode image".into())
}
pub fn decode(data: &[u8]) -> Result<R<NSBitmapImageRep>> {
    // ImageIO applies EXIF orientation. Use the original pixel extent when a
    // rotation or reflection is needed, never the embedded thumbnail.
    if data.starts_with(&[0xff, 0xd8])
        || data.get(4..8) == Some(b"ftyp")
        || data.starts_with(b"II")
        || data.starts_with(b"MM")
    {
        use objc2_core_foundation::{CFData, CFString};
        use objc2_image_io::{
            CGImageSource, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight,
            kCGImagePropertyPixelWidth,
        };
        // NSDictionary and CFDictionary are toll-free bridged. The owning
        // property dictionary remains alive throughout the lookups.
        unsafe {
            if let Some(src) = CGImageSource::with_data(&CFData::from_bytes(data), None)
                && let Some(props) = src.properties_at_index(0, None)
            {
                let dict = &*((&*props as *const objc2_core_foundation::CFDictionary)
                    .cast::<NSDictionary>());
                let number = |key: &CFString| {
                    dict.objectForKey(&*(key as *const CFString).cast::<NSString>())
                        .and_then(|n| n.downcast_ref::<NSNumber>().map(|n| n.integerValue()))
                        .unwrap_or(0)
                };
                let (w, h) = (
                    number(kCGImagePropertyPixelWidth),
                    number(kCGImagePropertyPixelHeight),
                );
                if w.saturating_mul(h) > 160_000_000 {
                    return Err("Image too large to decode".into());
                }
                if (2..=8).contains(&number(kCGImagePropertyOrientation)) && w > 0 && h > 0 {
                    return scaled(data, w.max(h));
                }
            }
        }
    }
    let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(data))
        .or_else(|| {
            image(data)?
                .TIFFRepresentation()
                .and_then(|t| NSBitmapImageRep::imageRepWithData(&t))
        })
        .ok_or("Invalid image")?;
    if rep.pixelsWide() <= 0 || rep.pixelsHigh() <= 0 || rep.CGImage().is_none() {
        return Err("Invalid image size".into());
    }
    Ok(rep)
}
pub fn png(data: &[u8]) -> Result<Vec<u8>> {
    as_png(&*decode(data)?)
}
/// A snapshot of the user's intent. The serial distinguishes two commands that
/// are still waiting on the same pasteboard generation.
#[derive(Clone, Copy)]
pub struct Request {
    serial: u64,
    generation: isize,
}
/// Image validation and format conversion may run on the storage worker.
/// No AppKit objects are transferred to the main thread.
pub enum Prepared {
    Text(String, Option<Vec<u8>>),
    Image(&'static str, Vec<u8>),
    Rich(Packet),
    Files(FileSelection),
}
impl Prepared {
    pub fn new(payload: Payload) -> Result<Self> {
        let bytes = match payload {
            Payload::Text(text, rich) => return Ok(Self::Text(text, rich)),
            Payload::Rich(p) => {
                p.validate()?;
                return Ok(Self::Rich(p));
            }
            Payload::Files(files) => {
                files.check_available()?;
                return Ok(Self::Files(files));
            }
            Payload::Image(bytes) => bytes,
        };
        let rep = decode(&bytes)?;
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Ok(Self::Image(PNG, bytes))
        } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
            Ok(Self::Image(TIFF, bytes))
        } else {
            Ok(Self::Image(
                TIFF,
                rep.TIFFRepresentation()
                    .ok_or("Unsupported image format")?
                    .to_vec(),
            ))
        }
    }
    /// Only for data produced by the editor's PNG encoder.
    pub fn rendered(bytes: Vec<u8>) -> Self {
        Self::Image(PNG, bytes)
    }
}
fn local_url(u: &NSURL) -> Option<PathBuf> {
    if !u.isFileURL()
        || u.host().is_some_and(|h| {
            let host = h.to_string();
            !host.is_empty() && !host.eq_ignore_ascii_case("localhost")
        })
    {
        return None;
    }
    let plain = if u.isFileReferenceURL() {
        path(&*u.filePathURL()?)
    } else {
        path(u)
    };
    plain.filter(|p| FileSelection::valid_path(p))
}

fn native_paths(pb: &NSPasteboard) -> Option<Vec<PathBuf>> {
    // SAFETY: NSURL conforms to NSPasteboardReading. Restrict the reader to
    // local file URLs. Never ask a file promise provider to create a file.
    let values = unsafe {
        let keys = [NSPasteboardURLReadingFileURLsOnlyKey];
        let yes = NSNumber::numberWithBool(true);
        let options = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[&*yes]);
        pb.readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), Some(&options))?
    };
    values
        .iter()
        .map(|object| local_url(object.downcast_ref::<NSURL>()?))
        .collect()
}

fn marked(items: &NSArray<NSPasteboardItem>) -> bool {
    items
        .iter()
        .any(|item| item.types().iter().any(|t| policy::private(&t.to_string())))
}

// A pending representation must be retried on the same changeCount. An invalid
// file or contradictory selection is rejected as a whole, never as a subset.
fn selection_paths(
    items: &NSArray<NSPasteboardItem>,
    modern: bool,
    legacy: impl FnOnce() -> Option<R<AnyObject>>,
    native: impl FnOnce() -> Option<Vec<PathBuf>>,
) -> Option<Vec<PathBuf>> {
    if marked(items) {
        return Some(vec![]);
    }
    // Keep the original indexes even for a delayed provider in the middle of
    // a group. Any fallback must agree with every address already available.
    let mut slots = Vec::new();
    if modern {
        for item in items.iter() {
            let types = item.types();
            let kind = if types.containsObject(&ns(FILE)) {
                ns(FILE)
            } else if types.containsObject(&ns(URL)) {
                ns(URL)
            } else {
                if !types.is_empty()
                    && types
                        .iter()
                        .all(|t| t.to_string().starts_with("com.apple.finder."))
                {
                    continue;
                }
                slots.push(None);
                continue;
            };
            let Some(value) = item.stringForType(&kind) else {
                slots.push(None);
                continue;
            };
            let Some(file) = NSURL::URLWithString(&value).and_then(|u| local_url(&u)) else {
                return Some(vec![]);
            };
            slots.push(Some(file));
        }
    }
    let pending = slots.is_empty() || slots.iter().any(Option::is_none);
    let reconcile = |paths: Vec<PathBuf>| {
        if paths.is_empty() || paths.len() < slots.len() {
            return None;
        }
        let agrees = slots
            .iter()
            .zip(&paths)
            .all(|(known, candidate)| known.as_ref().is_none_or(|p| p == candidate));
        Some(if agrees { paths } else { vec![] })
    };
    // Legacy applications sometimes publish just the first item as a URL.
    // Prefer a longer compatible list. For a fully resolved URL keep the
    // original path, including symlinks and non-normalized Unicode names.
    if (slots.len() <= 1 || pending)
        && let Some(value) = legacy()
        && let Some(list) = value.downcast_ref::<NSArray>()
        && (pending || list.len() > slots.len())
    {
        let mut old = Vec::with_capacity(list.len());
        for name in list.iter() {
            let Some(value) = name.downcast_ref::<NSString>() else {
                return Some(vec![]);
            };
            let path = PathBuf::from(value.to_string());
            if !FileSelection::valid_path(&path) {
                return Some(vec![]);
            }
            old.push(path);
        }
        if let Some(paths) = reconcile(old) {
            return Some(paths);
        }
    }
    if pending {
        return reconcile(native()?);
    }
    slots.into_iter().collect()
}

fn file_paths(
    pb: &NSPasteboard,
    items: &NSArray<NSPasteboardItem>,
    modern: bool,
    legacy: bool,
) -> Option<Vec<PathBuf>> {
    selection_paths(
        items,
        modern,
        || legacy.then(|| pb.propertyListForType(&ns(NAMES))).flatten(),
        || native_paths(pb),
    )
}

fn advertises(items: &NSArray<NSPasteboardItem>, types: &NSArray<NSString>, name: &str) -> bool {
    let name = ns(name);
    types.containsObject(&name) || items.iter().any(|item| item.types().containsObject(&name))
}

pub fn files(pb: &NSPasteboard) -> Vec<PathBuf> {
    let Some(types) = pb.types() else {
        return vec![];
    };
    if types.iter().any(|t| policy::private(&t.to_string())) {
        return vec![];
    }
    let items = pb.pasteboardItems().unwrap_or_default();
    let modern = advertises(&items, &types, FILE) || advertises(&items, &types, URL);
    let legacy = advertises(&items, &types, NAMES);
    if !(modern || legacy) {
        return vec![];
    }
    file_paths(pb, &items, modern, legacy).unwrap_or_default()
}

pub fn urls(files: &FileSelection) -> Vec<R<NSURL>> {
    files
        .items()
        .iter()
        .map(|f| {
            NSURL::fileURLWithPath_isDirectory(
                &ns(&f.path.to_string_lossy()),
                f.kind == FileKind::Folder,
            )
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum Input {
    Ready(Payload),
    Files(Vec<PathBuf>),
}
impl Input {
    pub fn may_be_image(&self) -> bool {
        match self {
            Self::Files(paths) => matches!(paths.as_slice(), [p] if policy::image_path(p)),
            Self::Ready(Payload::Image(_)) => true,
            _ => false,
        }
    }
    /// Keep the existing single-image import. A group (even one starting
    /// with an image) always stays intact, and no video or folder is read.
    pub fn resolve(self) -> Result<Payload> {
        match self {
            Self::Ready(p) => Ok(p),
            Self::Files(paths) => {
                let files = FileSelection::capture(paths)?;
                if let [file] = files.items()
                    && file.kind == FileKind::Image
                    && let Some(image) = file_image(&file.path)
                {
                    return Ok(image);
                }
                Ok(Payload::Files(files))
            }
        }
    }
}
fn file_image(path: &Path) -> Option<Payload> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    decode(&bytes).ok()?;
    Some(Payload::Image(bytes))
}
fn read(pb: &NSPasteboard, allow_partial: bool) -> Option<Option<Input>> {
    let types = pb.types()?;
    if types.iter().any(|t| policy::private(&t.to_string())) {
        return Some(None);
    }
    let items = pb.pasteboardItems().unwrap_or_default();
    if marked(&items) {
        return Some(None);
    }
    if types.is_empty() {
        return None;
    }
    let has = |s| types.containsObject(&ns(s));
    let file = advertises(&items, &types, FILE);
    let names = advertises(&items, &types, NAMES);
    let url = advertises(&items, &types, URL);
    if file || names || url {
        let files = file_paths(pb, &items, file || url, names)?;
        if !files.is_empty() {
            return Some(Some(Input::Files(files)));
        }
        // An ordinary web URL can still have a perfectly valid plain text form.
        if file || names {
            return Some(None);
        }
    }
    let text_and_preview = has(STRING)
        && [PNG, TIFF, "public.jpeg", "com.adobe.pdf"]
            .iter()
            .any(|ty| has(ty));
    let doc = text_and_preview
        || items.len() > 1
        || items.iter().any(|item| {
            item.types().iter().any(|ty| {
                let t = ty.to_string();
                formats::permitted(&t)
                    && !formats::preview(&t)
                    && !matches!(t.as_str(), STRING | "com.apple.traditional-mac-plain-text")
            })
        });
    if doc {
        return snapshot(&items, allow_partial).map(|p| p.map(|p| Input::Ready(Payload::Rich(p))));
    }
    for t in [PNG, TIFF, "public.jpeg"] {
        if has(t)
            && let Some(data) = pb.dataForType(&ns(t))
        {
            return Some(Some(Input::Ready(Payload::Image(data.to_vec()))));
        }
    }
    if has(PNG) || has(TIFF) {
        return None;
    }
    let Some(value) = pb.stringForType(&ns(STRING)) else {
        return if has(STRING) { None } else { Some(None) };
    };
    let text = value.to_string();
    if text.is_empty() || text.len() > formats::MAX_TEXT {
        return Some(None);
    }
    // A path copied from a terminal/editor is text. Only a real file URL
    // from Finder authorizes resolving a single local image.
    Some(Some(Input::Ready(Payload::Text(text, None))))
}
pub(super) fn decoded_rtf(bytes: &[u8], flat: bool) -> Option<R<NSAttributedString>> {
    let data = NSData::with_bytes(bytes);
    // Native RTF(D) decoder. No HTML importer, remote resources or file URLs.
    unsafe {
        if flat {
            NSAttributedString::initWithRTFD_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        } else {
            NSAttributedString::initWithRTF_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        }
    }
}
fn plain_item(fields: &[Flavor]) -> Option<String> {
    let field = |t: &str| fields.iter().find(|f| f.ty == t).map(|f| f.data.as_slice());
    for t in [
        STRING,
        formats::TSV,
        "public.tab-separated-values-text",
        "public.comma-separated-values-text",
        "public.plain-text",
        "public.source-code",
        "net.daringfireball.markdown",
        URL,
    ] {
        if let Some(bytes) = field(t)
            && let Ok(s) = std::str::from_utf8(bytes)
            && !s.is_empty()
        {
            return Some(s.to_owned());
        }
    }
    for k in [
        "public.utf16-external-plain-text",
        "public.utf16-plain-text",
    ] {
        if let Some(raw) = field(k)
            && let Some(value) = formats::utf16(raw)
        {
            return Some(value);
        }
    }
    for k in [RTF, formats::RTFD] {
        if let Some(bytes) = field(k)
            && let Some(s) = decoded_rtf(bytes, k == formats::RTFD)
        {
            return Some(s.string().to_string());
        }
    }
    for k in [formats::HTML, "public.xhtml"] {
        if let Some(bytes) = field(k) {
            return Some(formats::html_text(&String::from_utf8_lossy(bytes)));
        }
    }
    None
}
fn snapshot(items: &NSArray<NSPasteboardItem>, allow_partial: bool) -> Option<Option<Packet>> {
    if items.is_empty() || items.len() > formats::MAX_ITEMS || marked(items) {
        return Some(None);
    }
    let mut packet = Packet {
        text: String::new(),
        items: Vec::new(),
        partial: false,
    };
    let mut total = 0;
    let mut all_text = true;
    for item in items.iter() {
        let mut fields = Vec::new();
        for ty in item.types().iter() {
            let name = ty.to_string();
            if !formats::permitted(&name) {
                continue;
            }
            if fields.len() >= formats::MAX_TYPES {
                packet.partial = true;
                break;
            }
            let Some(data) = item.dataForType(&ty) else {
                if !allow_partial {
                    return None;
                }
                packet.partial = true;
                continue;
            };
            if data.length() > formats::MAX_FLAVOR || total + data.length() > formats::MAX_PACKET {
                packet.partial = true;
                continue;
            }
            let data = data.to_vec();
            if name == URL && !std::str::from_utf8(&data).is_ok_and(formats::web) {
                continue;
            }
            total += data.len();
            fields.push(Flavor { ty: name, data });
        }
        if fields.is_empty() {
            return Some(None);
        } // no partial lists
        if let Some(text) = plain_item(&fields).filter(|s| !s.is_empty()) {
            if !packet.text.is_empty() {
                packet.text.push('\n')
            }
            if text.len() + packet.text.len() > formats::MAX_TEXT {
                return Some(None);
            }
            packet.text.push_str(&text);
        } else {
            all_text = false;
        }
        packet.items.push(fields);
    }
    // No text-only conversion may silently drop a non-text member.
    if !all_text {
        packet.text.clear()
    }
    packet.validate().ok().map(|_| Some(packet))
}
fn build_items(packet: &Packet) -> Result<Vec<R<NSPasteboardItem>>> {
    packet.validate()?;
    packet
        .items
        .iter()
        .map(|fields| {
            let item = NSPasteboardItem::new();
            for f in fields {
                if !item.setData_forType(&NSData::with_bytes(&f.data), &ns(&f.ty)) {
                    return Err("Cannot restore clipboard format".into());
                }
            }
            Ok(item)
        })
        .collect()
}
pub struct Board {
    pub raw: R<NSPasteboard>,
    generation: Generation,
    serial: u64,
    delay: Option<(isize, Instant)>,
    pub live: Option<(String, isize)>,
    isolated: bool,
}
impl Board {
    pub fn new(isolated: bool) -> Self {
        Self::open(isolated, None)
    }
    pub fn open(isolated: bool, named: Option<&str>) -> Self {
        let raw = if isolated {
            NSPasteboard::pasteboardWithUniqueName()
        } else if let Some(name) = named {
            NSPasteboard::pasteboardWithName(&ns(name))
        } else {
            NSPasteboard::generalPasteboard()
        };
        let generation = Generation::new(raw.changeCount());
        Self {
            raw,
            generation,
            serial: 0,
            delay: None,
            live: None,
            isolated,
        }
    }
    pub fn poll(&mut self) -> Option<Input> {
        let n = self.raw.changeCount();
        if !self.generation.pending(n) {
            return None;
        }
        let delay = *self.delay.get_or_insert_with(|| (n, Instant::now()));
        if delay.0 != n {
            self.delay = Some((n, Instant::now()))
        }
        let value = read(
            &self.raw,
            delay.0 == n && delay.1.elapsed().as_millis() >= 750,
        )?;
        self.delay = None;
        if !self.generation.acknowledge(n, self.raw.changeCount(), true) {
            return None;
        }
        value
    }
    pub fn cancel_pending(&mut self) {
        self.serial = self.serial.wrapping_add(1);
    }
    pub fn request(&mut self) -> Request {
        self.cancel_pending();
        Request {
            serial: self.serial,
            generation: self.raw.changeCount(),
        }
    }
    pub(super) fn current(&self, request: Request) -> bool {
        request.serial == self.serial && request.generation == self.raw.changeCount()
    }
    pub fn write(&mut self, item: &Payload) -> Result<isize> {
        let request = self.request();
        self.commit(request, Prepared::new(item.clone()))?
            .ok_or_else(|| "Clipboard changed during copy".into())
    }
    pub fn commit(&mut self, request: Request, item: Result<Prepared>) -> Result<Option<isize>> {
        if !self.current(request) {
            return Ok(None);
        }
        let pb = &self.raw;
        let (generation, ok) = match item? {
            Prepared::Rich(p) => {
                let items = build_items(&p)?;
                let refs = items
                    .iter()
                    .map(|v| ProtocolObject::from_ref(&**v))
                    .collect::<Vec<_>>();
                let array = NSArray::from_slice(&refs);
                if !self.current(request) {
                    return Ok(None);
                }
                let n = pb.clearContents();
                self.generation.own(n);
                let ok = pb.writeObjects(&array);
                let written = pb.changeCount();
                if ok {
                    self.generation.own(written)
                }
                (written, ok)
            }
            Prepared::Text(text, rtf) => {
                let mut types = vec![ns(STRING)];
                let rich = rtf.as_deref().map(NSData::with_bytes);
                if rich.is_some() {
                    types.push(ns(RTF))
                }
                let types = NSArray::from_retained_slice(&types);
                let text = ns(&text);
                if !self.current(request) {
                    return Ok(None);
                }
                // All promised data is provided immediately. No deferred owner.
                let n = unsafe { pb.declareTypes_owner(&types, None) };
                self.generation.own(n);
                let ok = rich
                    .as_deref()
                    .is_none_or(|data| pb.setData_forType(Some(data), &ns(RTF)))
                    && pb.setString_forType(&text, &ns(STRING));
                (n, ok)
            }
            Prepared::Image(format, bytes) => {
                let t = ns(format);
                let types = NSArray::from_slice(&[&*t]);
                let data = NSData::with_bytes(&bytes);
                if !self.current(request) {
                    return Ok(None);
                }
                let n = unsafe { pb.declareTypes_owner(&types, None) };
                self.generation.own(n);
                (n, pb.setData_forType(Some(&data), &t))
            }
            Prepared::Files(files) => {
                let urls = urls(&files);
                let objects = urls
                    .iter()
                    .map(|u| ProtocolObject::from_ref(&**u))
                    .collect::<Vec<_>>();
                let array = NSArray::from_slice(&objects);
                if !self.current(request) {
                    return Ok(None);
                }
                let cleared = pb.clearContents();
                self.generation.own(cleared);
                if !pb.writeObjects(&array) {
                    return Err("Could not write the file selection".into());
                }
                let written = pb.changeCount();
                // writeObjects may advance changeCount after clearContents.
                // Verify the ordered URLs before adopting the new generation.
                let ok = self::files(pb)
                    .iter()
                    .eq(files.items().iter().map(|f| &f.path));
                if ok && pb.changeCount() == written {
                    self.generation.own(written);
                }
                (written, ok)
            }
        };
        if !ok || pb.changeCount() != generation {
            return Err("Clipboard ownership changed".into());
        }
        Ok(Some(generation))
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        if self.isolated {
            unsafe {
                let _: () = msg_send![&*self.raw, releaseGlobally];
            }
        }
    }
}
pub(super) fn paste_events() -> Option<[objc2_core_foundation::CFRetained<CGEvent>; 2]> {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)?;
    let events = [
        CGEvent::new_keyboard_event(Some(&source), 9, true)?,
        CGEvent::new_keyboard_event(Some(&source), 9, false)?,
    ];
    for e in &events {
        CGEvent::set_flags(Some(e), CGEventFlags::MaskCommand);
    }
    Some(events)
}
/// Release the same key in the same application even if another click cancels
/// pending work. Dropping the timer queue on orderly shutdown also releases it.
pub struct PasteKey {
    app: R<NSRunningApplication>,
    up: objc2_core_foundation::CFRetained<CGEvent>,
}
impl Drop for PasteKey {
    fn drop(&mut self) {
        if !self.app.isTerminated() {
            CGEvent::post_to_pid(self.app.processIdentifier(), Some(&self.up));
        }
    }
}
/// Recheck both identities immediately before the only key-down. Never send
/// a global shortcut or retry the same paste after an unacknowledged post.
pub fn paste(
    app: &R<NSRunningApplication>,
    pb: &NSPasteboard,
    generation: isize,
) -> Option<PasteKey> {
    let pid = app.processIdentifier();
    if pid <= 0 || pid == std::process::id() as i32 || !CGPreflightPostEventAccess() {
        return None;
    }
    let [down, up] = paste_events()?;
    if app.isTerminated() || !app.isActive() || pb.changeCount() != generation || ui::front() != pid
    {
        return None;
    }
    CGEvent::post_to_pid(pid, Some(&down));
    Some(PasteKey {
        app: app.clone(),
        up,
    })
}
pub fn check() -> Result<()> {
    // Validate the pair locally. Calling post_to_pid is deliberately excluded.
    use objc2_core_graphics::{CGEventField, CGEventType};
    let [down, up] = paste_events().ok_or("Could not prepare paste events")?;
    for (event, kind) in [(down, CGEventType::KeyDown), (up, CGEventType::KeyUp)] {
        assert_eq!(CGEvent::r#type(Some(&event)), kind);
        assert_eq!(
            CGEvent::integer_value_field(Some(&event), CGEventField::KeyboardEventKeycode),
            9
        );
        assert_eq!(CGEvent::flags(Some(&event)), CGEventFlags::MaskCommand);
    }
    println!("Local Cmd+V event construction passed without posting any events");
    let mut b = Board::new(true);
    let t = ns(STRING);
    let sample = "Pastes 整合 🦀";
    let p = Payload::Text(sample.into(), None);
    b.write(&p)?;
    assert!(b.poll().is_none());
    b.raw.clearContents();
    assert!(b.poll().is_none());
    b.raw.setString_forType(&ns(sample), &t);
    assert_eq!(b.poll(), Some(Input::Ready(p.clone())));
    assert!(b.poll().is_none());
    b.write(&p)?;
    b.raw.clearContents();
    b.raw.setString_forType(&ns("fast"), &t);
    assert_eq!(
        b.poll(),
        Some(Input::Ready(Payload::Text("fast".into(), None)))
    );
    for marker in PRIVATE_TYPES {
        unsafe {
            b.raw.declareTypes_owner(
                &NSArray::from_retained_slice(&[t.clone(), ns(marker)]),
                None,
            )
        };
        b.raw.setString_forType(&ns("private"), &t);
        assert!(b.poll().is_none())
    }
    let rich = br"{\rtf1\ansi\b Rich text}".to_vec();
    let both = Payload::Text("Rich text".into(), Some(rich.clone()));
    b.write(&both)?;
    assert_eq!(b.raw.dataForType(&ns(RTF)).unwrap().to_vec(), rich);
    assert!(b.poll().is_none());
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[t.clone(), ns(RTF)]), None)
    };
    b.raw.setString_forType(&ns("Rich text"), &t);
    assert!(b.poll().is_none());
    b.raw
        .setData_forType(Some(&NSData::with_bytes(&rich)), &ns(RTF));
    let Some(Input::Ready(Payload::Rich(p))) = b.poll() else {
        panic!("no rich capture")
    };
    assert_eq!(p.text, "Rich text");
    assert_eq!(p.first(RTF), Some(rich.as_slice()));
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[ns(RTF)]), None)
    };
    assert!(
        b.raw
            .setData_forType(Some(&NSData::with_bytes(&rich)), &ns(RTF))
    );
    let Some(Input::Ready(Payload::Rich(p))) = b.poll() else {
        panic!("no rtf-only capture")
    };
    assert_eq!(p.text, "Rich text");
    assert_eq!(p.first(RTF), Some(rich.as_slice()));
    let png = include_bytes!("../../assets/AppIcon.iconset/icon_32x32.png").to_vec();
    let bitmap = decode(&png)?;
    let tiff = bitmap.TIFFRepresentation().unwrap().to_vec();
    for (kind, bytes) in [(PNG, &png), (TIFF, &tiff)] {
        b.raw.clearContents();
        b.raw
            .setData_forType(Some(&NSData::with_bytes(bytes)), &ns(kind));
        let p = Payload::Image(bytes.clone());
        assert_eq!(b.poll(), Some(Input::Ready(p.clone())));
        b.write(&p)?;
        assert_eq!(b.raw.dataForType(&ns(kind)).unwrap().to_vec(), *bytes);
        assert!(b.poll().is_none());
    }
    let jpeg = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new())
    }
    .unwrap()
    .to_vec();
    b.write(&Payload::Image(jpeg))?;
    let converted = b.raw.dataForType(&ns(TIFF)).unwrap().to_vec();
    assert!(converted.starts_with(b"II*\0") || converted.starts_with(b"MM\0*"));
    assert!(b.poll().is_none());
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[ns(FILE), ns(TIFF)]), None)
    };
    let pdf = std::env::temp_dir()
        .canonicalize()?
        .join(format!("Pastes-{}.pdf", pastes::id()));
    std::fs::write(&pdf, b"Ordinary file")?;
    b.raw
        .setString_forType(&url(&pdf).absoluteString().unwrap(), &ns(FILE));
    b.raw
        .setData_forType(Some(&NSData::with_bytes(&tiff)), &ns(TIFF));
    let expected = FileSelection::capture(vec![pdf.clone()])?;
    assert_eq!(
        b.poll().unwrap().resolve()?,
        Payload::Files(expected.clone())
    );
    b.write(&Payload::Files(expected))?;
    assert_eq!(files(&b.raw), std::slice::from_ref(&pdf));
    assert!(b.poll().is_none());
    std::fs::remove_file(pdf)?;
    let path = std::env::temp_dir().join(format!("Pastes-{}.png", pastes::id()));
    std::fs::write(&path, &png)?;
    let file = url(&path.canonicalize()?);
    b.raw.clearContents();
    assert!(
        b.raw
            .writeObjects(&NSArray::from_slice(&[ProtocolObject::from_ref(&*file)]))
    );
    assert_eq!(b.poll().unwrap().resolve()?, Payload::Image(png.clone()));
    b.raw.clearContents();
    b.raw.setString_forType(&ns(&path.to_string_lossy()), &t);
    assert_eq!(
        b.poll().unwrap().resolve()?,
        Payload::Text(path.to_string_lossy().into_owned(), None)
    );
    std::fs::remove_file(path)?;
    check_files(&mut b)?;
    check_formats(&mut b)?;
    println!(
        "Named pasteboard: delayed RTF, PNG, TIFF, JPEG, Finder URLs, self writes and private markers passed"
    );
    let count = b.raw.changeCount();
    assert!(b.write(&Payload::Image(vec![0, 1])).is_err());
    assert_eq!(b.raw.changeCount(), count);
    Ok(())
}

/// Compare the complete per-item data on a fresh named board after reopening SQLite.
fn check_formats(b: &mut Board) -> Result<()> {
    use pastes::history::History;
    assert!(b.isolated);
    let root = std::env::temp_dir().join(format!("Formats-{}", pastes::id()));
    let db = root.join("test.sqlite");
    let code = "    if ok:\n\tprint('ok')\n";
    let cells = "\tqty\ttotal\r\nA\t2\t\r\n";
    let html = "<table><tr><td></td><td>qty</td><td>total</td></tr><tr><td>A</td><td>2</td><td></td></tr></table>";
    let t = |ty: &str, body: &str| Flavor::new(ty, body.as_bytes().to_vec());
    let f = |body: &str| t(STRING, body);
    let tab = t(formats::TSV, cells);
    let h = t(formats::HTML, "<b>Hello</b>");
    let rt = t(RTF, r"{\rtf1\ansi\b Hello}");
    let png = Flavor::new(
        PNG,
        include_bytes!("../../assets/AppIcon.iconset/icon_32x32.png").to_vec(),
    );
    for (expected, items) in [
        (code, vec![vec![f(code)]]),
        (cells, vec![vec![f(cells), tab.clone()]]),
        ("Hello", vec![vec![h.clone(), f("Hello")]]),
        ("Hello", vec![vec![rt.clone(), f("Hello")]]),
        ("Hello", vec![vec![h.clone(), rt, f("Hello")]]),
        (
            cells,
            vec![vec![t(formats::HTML, html), tab, f(cells), png.clone()]],
        ),
        (cells, vec![vec![f(cells), png.clone()]]),
        (
            cells,
            vec![vec![
                png,
                t("com.microsoft.excel.xls.biff8", "test-data"),
                f(cells),
            ]],
        ),
        (
            "程序员",
            vec![vec![Flavor::new(
                "public.utf16-external-plain-text",
                "\u{feff}程序员"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            )]],
        ),
        ("Hello", vec![vec![h]]),
        (
            "First\nSecond",
            vec![
                vec![f("First"), t(formats::HTML, "<i>First</i>")],
                vec![f("Second")],
            ],
        ),
    ] {
        let p = Packet {
            text: expected.into(),
            items,
            partial: false,
        };
        let objects = build_items(&p)?;
        let refs = objects
            .iter()
            .map(|i| ProtocolObject::from_ref(&**i))
            .collect::<Vec<_>>();
        b.raw.clearContents();
        assert!(b.raw.writeObjects(&NSArray::from_slice(&refs)));
        let before = snapshot(&b.raw.pasteboardItems().unwrap(), false)
            .unwrap()
            .unwrap();
        let v = b.poll().expect("capture").resolve()?;
        let key = History::open(&db)?.remember(&v, 0)?;
        let hist = History::open(&db)?;
        let value = hist.detail(&key)?;
        assert_eq!(hist.list()?[0].content, expected);
        let mut out = Board::new(true);
        out.write(&value)?;
        let after = snapshot(&out.raw.pasteboardItems().unwrap(), false)
            .unwrap()
            .unwrap();
        assert_eq!(before, after, "format changed on replay for {expected:?}");
        assert!(out.poll().is_none());
    }
    std::fs::remove_dir_all(root)?;
    println!(
        "11 isolated format round trips: exact bytes, item order, Office-like previews, code, rich text and TSV passed"
    );
    Ok(())
}
/// Exercise Finder-style URLs on an isolated board. All entries belong to this test.
fn check_files(b: &mut Board) -> Result<()> {
    assert!(b.isolated);
    let root = std::env::temp_dir()
        .canonicalize()?
        .join(format!("Pastes-{}", pastes::id()));
    std::fs::create_dir(&root)?;
    let paths = ["封面 #2.png", "视频 100%.mov", "相册", "清单.pdf"].map(|name| root.join(name));
    std::fs::write(
        &paths[0],
        include_bytes!("../../assets/AppIcon.iconset/icon_32x32.png"),
    )?;
    std::fs::write(&paths[1], include_bytes!("../../tests/fixtures/fade.mov"))?;
    std::fs::create_dir(&paths[2])?;
    std::fs::write(&paths[3], b"Document")?;
    let selection = FileSelection::capture(paths.to_vec())?;
    let urls = paths.iter().map(|p| url(p)).collect::<Vec<_>>();
    let writers = urls
        .iter()
        .map(|u| ProtocolObject::from_ref(&**u))
        .collect::<Vec<_>>();
    b.raw.clearContents();
    assert!(b.raw.writeObjects(&NSArray::from_slice(&writers)));
    let payload = b.poll().ok_or("Missing Finder selection")?.resolve()?;
    assert_eq!(payload, Payload::Files(selection.clone()));
    b.write(&payload)?;
    assert_eq!(files(&b.raw), paths);
    assert!(b.poll().is_none());
    let names = paths
        .iter()
        .map(|p| ns(&p.to_string_lossy()))
        .collect::<Vec<_>>();
    let list = NSArray::from_retained_slice(&names);
    // The legacy pasteboard value is an NSArray containing NSStrings only.
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[ns(NAMES)]), None);
        assert!(b.raw.setPropertyList_forType(&list, &ns(NAMES)));
    }
    assert_eq!(
        b.poll().ok_or("Missing legacy file list")?.resolve()?,
        payload
    );
    // The generic URL type also occurs in Finder-compatible context menu
    // providers. A text preview must never take precedence over the actual URL.
    for path in [&paths[1], &paths[2]] {
        let value = url(path).absoluteString().unwrap();
        unsafe {
            b.raw
                .declareTypes_owner(&NSArray::from_retained_slice(&[ns(URL), ns(STRING)]), None);
        }
        assert!(b.raw.setString_forType(&value, &ns(URL)));
        assert!(b.raw.setString_forType(&ns("Preview"), &ns(STRING)));
        let count = b.raw.changeCount();
        assert_eq!(b.poll(), Some(Input::Files(vec![path.clone()])));
        assert_eq!(b.raw.changeCount(), count);
        assert!(b.poll().is_none());
    }
    let web = ns("https://example.org/page");
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[ns(URL), ns(STRING)]), None);
    }
    assert!(b.raw.setString_forType(&web, &ns(URL)));
    assert!(b.raw.setString_forType(&web, &ns(STRING)));
    assert!(matches!(b.poll(),Some(Input::Ready(Payload::Rich(p))) if p.text==web.to_string()));
    assert!(files(&b.raw).is_empty());
    let stale = b.request();
    let prepared = Prepared::new(payload.clone());
    b.raw.clearContents();
    b.raw.setString_forType(&ns("Keep this"), &ns(STRING));
    let generation = b.raw.changeCount();
    assert!(b.commit(stale, prepared)?.is_none());
    std::fs::remove_file(&paths[1])?;
    assert!(b.write(&payload).is_err());
    assert_eq!(b.raw.changeCount(), generation);
    assert_eq!(
        b.raw.stringForType(&ns(STRING)).unwrap().to_string(),
        "Keep this"
    );
    std::fs::remove_dir_all(root)?;
    println!(
        "Finder URLs: mixed files, folder, video, legacy list, recopy and missing source passed"
    );
    Ok(())
}

/// ImageIO subsampling keeps thumbnails bounded even for large imported originals.
pub fn thumbnail(data: &[u8], max: isize) -> Result<Vec<u8>> {
    as_png(&*scaled(data, max)?)
}
fn scaled(data: &[u8], max: isize) -> Result<R<NSBitmapImageRep>> {
    use objc2_core_foundation::{CFData, CFDictionary, CFString};
    use objc2_image_io::{
        CGImageSource, kCGImageSourceCreateThumbnailFromImageAlways as Always,
        kCGImageSourceCreateThumbnailWithTransform as Transform,
        kCGImageSourceThumbnailMaxPixelSize as Size,
    };
    // CFData, NS/CFDictionary, and CF/NSString are toll-free bridged. All
    // references below stay borrowed for the duration of the ImageIO call.
    unsafe {
        let data = CFData::from_bytes(data);
        let src = CGImageSource::with_data(&data, None).ok_or("Invalid image")?;
        let yes = NSNumber::numberWithBool(true);
        let max = NSNumber::numberWithInteger(max);
        let key = |s: &'static CFString| &*(s as *const CFString as *const NSString);
        let options = NSDictionary::from_slices(
            &[key(Always), key(Transform), key(Size)],
            &[&*yes, &*yes, &*max],
        );
        let opts = &*(R::as_ptr(&options) as *const CFDictionary);
        let im = src
            .thumbnail_at_index(0, Some(opts))
            .ok_or("Missing thumbnail")?;
        Ok(NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &im,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file_item(value: &str) -> R<NSPasteboardItem> {
        let item = NSPasteboardItem::new();
        assert!(item.setString_forType(&ns(value), &ns(FILE)));
        item
    }
    #[test]
    fn file_urls_round_trip_special_characters_and_directory_hints() -> Result<()> {
        let root = std::env::temp_dir().canonicalize()?.join(pastes::id());
        std::fs::create_dir(&root)?;
        let paths = ["春游 50% #1 + 🦆.pdf", "文件夹", "视频.MP4", "一\n二.mp3"]
            .map(|name| root.join(name));
        for (i, p) in paths.iter().enumerate() {
            if i == 1 {
                std::fs::create_dir(p)?;
            } else {
                std::fs::write(p, b"test")?;
            }
        }
        let files = FileSelection::capture(paths.to_vec())?;
        let encoded = urls(&files);
        assert!(encoded[1].hasDirectoryPath());
        let items = encoded
            .iter()
            .map(|url| file_item(&url.absoluteString().unwrap().to_string()))
            .collect::<Vec<_>>();
        let items = NSArray::from_retained_slice(&items);
        let decoded = selection_paths(&items, true, || None, || None).unwrap();
        assert_eq!(decoded, paths);
        let input = Input::Files(decoded);
        assert!(!input.may_be_image());
        assert_eq!(input.resolve()?, Payload::Files(files.clone()));
        assert!(Prepared::new(Payload::Files(files.clone())).is_ok());
        std::fs::remove_dir_all(root)?;
        assert!(Prepared::new(Payload::Files(files)).is_err());
        Ok(())
    }
    #[test]
    fn invalid_or_marked_items_reject_the_entire_file_group() {
        let first = file_item("file:///tmp/ok.mov");
        for invalid in [
            "https://example.org/a.pdf",
            "file://example.org/doc.pdf",
            "file:relative.mov",
        ] {
            let second = file_item(invalid);
            let list = NSArray::from_slice(&[&*first, &*second]);
            assert_eq!(selection_paths(&list, true, || None, || None), Some(vec![]));
        }
        for marker in PRIVATE_TYPES {
            let second = file_item("file:///tmp/private.mov");
            assert!(second.setString_forType(&ns("1"), &ns(marker)));
            let list = NSArray::from_slice(&[&*first, &*second]);
            assert_eq!(
                selection_paths(
                    &list,
                    true,
                    || panic!("private contents requested"),
                    || panic!("native private read")
                ),
                Some(vec![])
            );
        }
    }
    #[test]
    fn finder_file_urls_and_auxiliary_metadata_preserve_the_whole_selection() {
        let first = NSPasteboardItem::new();
        assert!(first.setString_forType(&ns("file:///tmp/My%20Video.mov"), &ns(URL)));
        let meta = NSPasteboardItem::new();
        assert!(meta.setString_forType(&ns("metadata"), &ns("com.apple.finder.node")));
        let folder = file_item("file:///tmp/Folder/");
        let items = NSArray::from_slice(&[&*first, &*meta, &*folder]);
        let paths =
            selection_paths(&items, true, || None, || panic!("no native read needed")).unwrap();
        assert_eq!(
            paths,
            [
                PathBuf::from("/tmp/My Video.mov"),
                PathBuf::from("/tmp/Folder")
            ]
        );
    }
    #[test]
    fn late_files_do_not_shorten_or_reorder_a_selection() {
        let first = file_item("file:///tmp/a");
        let pending = NSPasteboardItem::new();
        let last = file_item("file:///tmp/c");
        let items = NSArray::from_slice(&[&*first, &*pending, &*last]);
        let all = ["/tmp/a", "/tmp/b", "/tmp/c"].map(PathBuf::from);
        assert_eq!(
            selection_paths(&items, true, || None, || Some(all[..1].to_vec())),
            None
        );
        assert_eq!(
            selection_paths(&items, true, || None, || Some(all.to_vec())),
            Some(all.to_vec())
        );
        let mut changed = all.to_vec();
        changed.swap(1, 2);
        assert_eq!(
            selection_paths(&items, true, || None, || Some(changed)),
            Some(vec![])
        );
    }
    #[test]
    fn multiple_images_and_folders_with_image_suffix_are_file_selections() -> Result<()> {
        let root = std::env::temp_dir().canonicalize()?.join(pastes::id());
        std::fs::create_dir(&root)?;
        let image = root.join("cover.png");
        let folder = root.join("folder.jpeg");
        std::fs::create_dir(&folder)?;
        std::fs::write(
            &image,
            include_bytes!("../../assets/AppIcon.iconset/icon_32x32.png"),
        )?;
        for paths in [vec![folder.clone()], vec![image.clone(), folder.clone()]] {
            let expected = FileSelection::capture(paths.clone())?;
            assert_eq!(Input::Files(paths).resolve()?, Payload::Files(expected));
        }
        assert!(matches!(
            Input::Files(vec![image]).resolve()?,
            Payload::Image(_)
        ));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
