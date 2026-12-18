//! Poll once per generation. Never inspect content after a private marker.
use super::*;
use objc2_core_graphics::{CGEvent, CGEventFlags, CGPreflightPostEventAccess};
use pastes::policy;
const STRING: &str = "public.utf8-plain-text";
const RTF: &str = "public.rtf";
const TIFF: &str = "public.tiff";
const PNG: &str = "public.png";
const FILE: &str = "public.file-url";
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
}
impl Prepared {
    pub fn new(payload: Payload) -> Result<Self> {
        let bytes = match payload {
            Payload::Text(text, rich) => return Ok(Self::Text(text, rich)),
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
pub fn files(pb: &NSPasteboard) -> Vec<PathBuf> {
    let mut files = vec![];
    if let Some(items) = pb.pasteboardItems() {
        for item in items.iter() {
            if let Some(f) = item
                .stringForType(&ns(FILE))
                .and_then(|s| NSURL::URLWithString(&s))
                .and_then(|u| path(&u))
            {
                files.push(f)
            }
        }
    }
    if files.is_empty()
        && let Some(list) = pb.propertyListForType(&ns(NAMES))
        && let Some(list) = list.downcast_ref::<NSArray>()
    {
        for f in list.iter() {
            if let Some(s) = f.downcast_ref::<NSString>() {
                files.push(PathBuf::from(s.to_string()))
            }
        }
    }
    files
}
#[derive(Debug, PartialEq)]
pub enum Input {
    Ready(Payload),
    File(PathBuf, Option<Payload>),
}
impl Input {
    /// File copies can point to large or remote assets. File I/O and decoding
    /// run on the worker, after the pasteboard generation has been checked.
    pub fn resolve(self) -> Result<Payload> {
        match self {
            Self::Ready(p) => Ok(p),
            Self::File(p, fallback) => {
                if p.is_file()
                    && let Ok(bytes) = std::fs::read(p)
                    && decode(&bytes).is_ok()
                {
                    return Ok(Payload::Image(bytes));
                }
                fallback.ok_or_else(|| "Could not load copied image file".into())
            }
        }
    }
}
fn read(pb: &NSPasteboard) -> Option<Option<Input>> {
    let types = pb.types()?;
    if types.iter().any(|t| policy::private(&t.to_string())) {
        return Some(None);
    }
    let has = |s| types.containsObject(&ns(s));
    if has(FILE) || has(NAMES) {
        let p = if !has(FILE) && has(NAMES) {
            let list = pb.propertyListForType(&ns(NAMES))?;
            let item = list.downcast_ref::<NSArray>()?.firstObject()?;
            PathBuf::from(item.downcast_ref::<NSString>()?.to_string())
        } else {
            let file = pb.stringForType(&ns(FILE))?;
            let u = NSURL::URLWithString(&file)?;
            if !u.isFileURL() {
                return Some(None);
            }
            path(&u)?
        };
        if !policy::image_path(&p) {
            return Some(None);
        }
        let fallback = if has(NAMES) {
            None
        } else {
            [PNG, TIFF]
                .into_iter()
                .filter(|s| has(s))
                .find_map(|t| pb.dataForType(&ns(t)).map(|d| Payload::Image(d.to_vec())))
        };
        return Some(Some(Input::File(p, fallback)));
    }
    for t in [PNG, TIFF] {
        if has(t)
            && let Some(data) = pb.dataForType(&ns(t))
        {
            return Some(Some(Input::Ready(Payload::Image(data.to_vec()))));
        }
    }
    if has(PNG) || has(TIFF) {
        return None;
    }
    let rich = pb.dataForType(&ns(RTF));
    if has(RTF) && rich.is_none() {
        return None;
    }
    let text = if let Some(s) = pb.stringForType(&ns(STRING)) {
        s.to_string()
    } else if !has(STRING) {
        // Only RTF, never HTML or a document URL. No document attributes requested.
        unsafe {
            NSAttributedString::initWithRTF_documentAttributes(
                NSAttributedString::alloc(),
                rich.as_ref()?,
                None,
            )
        }?
        .string()
        .to_string()
    } else {
        return None;
    };
    let p = Path::new(text.trim());
    if text.trim().is_empty() {
        return None;
    }
    let file = (p.is_absolute() && policy::image_path(p)).then(|| p.to_owned());
    let content = Payload::Text(text, rich.map(|v| v.to_vec()));
    Some(Some(match file {
        Some(p) => Input::File(p, Some(content)),
        None => Input::Ready(content),
    }))
}
pub struct Board {
    pub raw: R<NSPasteboard>,
    generation: Generation,
    serial: u64,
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
            isolated,
        }
    }
    pub fn poll(&mut self) -> Option<Input> {
        let n = self.raw.changeCount();
        if !self.generation.pending(n) {
            return None;
        }
        let value = read(&self.raw)?;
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
    fn current(&self, request: Request) -> bool {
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
        };
        if !ok || pb.changeCount() != generation {
            return Err("Clipboard ownership changed".into());
        }
        Ok(Some(generation))
    }
    pub fn copy_file(&mut self, path: &Path) -> Result<()> {
        self.cancel_pending();
        let u = url(path);
        let array = NSArray::from_slice(&[ProtocolObject::from_ref(&*u)]);
        self.raw.clearContents();
        if !self.raw.writeObjects(&array) {
            return Err("Could not copy file".into());
        }
        self.generation.own(self.raw.changeCount());
        Ok(())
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
    assert_eq!(b.poll(), Some(Input::Ready(both.clone())));
    unsafe {
        b.raw
            .declareTypes_owner(&NSArray::from_retained_slice(&[ns(RTF)]), None)
    };
    assert!(
        b.raw
            .setData_forType(Some(&NSData::with_bytes(&rich)), &ns(RTF))
    );
    assert_eq!(b.poll(), Some(Input::Ready(both)));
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
    let pdf = std::env::temp_dir().join(format!("Pastes-{}.pdf", pastes::id()));
    std::fs::write(&pdf, b"Ordinary file")?;
    b.raw
        .setString_forType(&url(&pdf).absoluteString().unwrap(), &ns(FILE));
    b.raw
        .setData_forType(Some(&NSData::with_bytes(&tiff)), &ns(TIFF));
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
    assert_eq!(b.poll().unwrap().resolve()?, Payload::Image(png));
    std::fs::remove_file(path)?;
    println!(
        "Named pasteboard: delayed RTF, PNG, TIFF, JPEG, Finder URLs, self writes and private markers passed"
    );
    let count = b.raw.changeCount();
    assert!(b.write(&Payload::Image(vec![0, 1])).is_err());
    assert_eq!(b.raw.changeCount(), count);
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
