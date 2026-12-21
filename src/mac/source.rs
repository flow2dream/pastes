//! Limited AX access for copied-image animation and Finder inline rename.
//! No AX text/value access, permission prompt or persistent click history.
pub(super) mod finder;
use super::*;
use std::{
    ffi::c_void,
    ptr::null,
    time::{Duration, Instant},
};
type Ref = *const c_void;
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Ref, key: *const NSString, value: *mut Ref) -> i32;
    fn AXUIElementCopyElementAtPosition(element: Ref, x: f32, y: f32, value: *mut Ref) -> i32;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: Ref, kind: u32, output: *mut c_void) -> u8;
    fn CFGetTypeID(value: Ref) -> usize;
    fn CFEqual(a: Ref, b: Ref) -> u8;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(values: Ref) -> isize;
    fn CFArrayGetValueAtIndex(values: Ref, index: isize) -> Ref;
    fn CFRetain(value: Ref) -> Ref;
    fn CFRelease(value: Ref);
}
/// Only references from Create, Copy or explicit retain are wrapped here.
struct Owned(Ref);
pub(super) fn accessibility_trusted() -> bool {
    // Only a read-only check. Never prompt or inspect another application.
    unsafe { AXIsProcessTrusted() != 0 }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
impl Owned {
    fn from_copy(value: Ref) -> Option<Self> {
        if value.is_null() {
            None
        } else {
            Some(Self(value))
        }
    }
    fn get(&self, name: &str) -> Option<Self> {
        // The key is bridged to CFString. AX returns a +1 reference on success.
        unsafe {
            if CFGetTypeID(self.0) != AXUIElementGetTypeID() {
                return None;
            }
            AXUIElementSetMessagingTimeout(self.0, 0.055);
            let mut result = null();
            if AXUIElementCopyAttributeValue(self.0, &*ns(name), &mut result) != 0 {
                return None;
            }
            Self::from_copy(result)
        }
    }
    fn selected(&self) -> Option<Self> {
        let values = self.get("AXSelectedChildren")?;
        // Keep the unique selected child alive after the array is released.
        unsafe {
            if CFGetTypeID(values.0) != CFArrayGetTypeID() || CFArrayGetCount(values.0) != 1 {
                return None;
            }
            Self::from_copy(CFRetain(CFArrayGetValueAtIndex(values.0, 0)))
        }
    }
    fn image_bounds(&self) -> Option<(Point, Point)> {
        let role = self.get("AXRole")?;
        // AXPosition and AXSize are boxed CGPoint (1) and CGSize (2). Check
        // the CF type before unboxing into matching repr(C) structures.
        unsafe {
            if CFEqual(role.0, R::as_ptr(&ns("AXImage")).cast()) == 0 {
                return None;
            }
            let p = self.get("AXPosition")?;
            let s = self.get("AXSize")?;
            if CFGetTypeID(p.0) != AXValueGetTypeID() || CFGetTypeID(s.0) != AXValueGetTypeID() {
                return None;
            }
            let mut pos = NSPoint::ZERO;
            let mut size = NSSize::ZERO;
            if AXValueGetValue(p.0, 1, (&raw mut pos).cast()) == 0
                || AXValueGetValue(s.0, 2, (&raw mut size).cast()) == 0
            {
                return None;
            }
            Some((rp(pos), pt(size.width, size.height)))
        }
    }
}
pub struct Request {
    pid: i32,
    displays: Vec<Rect>,
    point: Option<Point>,
    started: Instant,
}
impl Request {
    pub fn current(click: Option<(i32, Point, Instant)>) -> Option<Self> {
        let pid = ui::front();
        if pid <= 0 || pid == std::process::id() as i32 || !accessibility_trusted() {
            return None;
        }
        let displays = ui::screens().into_iter().map(|s| rr(s.frame())).collect();
        let point = click
            .filter(|(p, _, t)| *p == pid && t.elapsed() < Duration::from_secs(8))
            .map(|(_, pt, _)| pt);
        Some(Self {
            pid,
            displays,
            point,
            started: Instant::now(),
        })
    }
    fn ancestor(&self, mut node: Owned, image: Point) -> Option<Rect> {
        for _ in 0..6 {
            if self.started.elapsed() > Duration::from_millis(240) {
                return None;
            }
            if let Some((pos, size)) = node.image_bounds() {
                return image_origin(pos, size, self.displays.first()?.h, image, &self.displays);
            }
            node = node.get("AXParent")?;
        }
        None
    }
    pub fn resolve(self, image: Point) -> Option<Rect> {
        if self.started.elapsed() > Duration::from_millis(240) {
            return None;
        }
        // Use a process-specific root and keep all calls off the AppKit thread.
        let root = Owned::from_copy(unsafe { AXUIElementCreateApplication(self.pid) })?;
        if let Some(pt) = self.point {
            let mut node = null();
            let y = self.displays.first()?.h - pt.y;
            unsafe {
                AXUIElementSetMessagingTimeout(root.0, 0.055);
                AXUIElementCopyElementAtPosition(root.0, pt.x as f32, y as f32, &mut node);
            }
            if let Some(node) = Owned::from_copy(node)
                && let Some(rect) = self.ancestor(node, image)
            {
                return Some(rect);
            }
        }
        let focus = root.get("AXFocusedUIElement")?;
        if let Some(child) = focus.selected()
            && let Some(rect) = self.ancestor(child, image)
        {
            return Some(rect);
        }
        self.ancestor(focus, image)
    }
}
