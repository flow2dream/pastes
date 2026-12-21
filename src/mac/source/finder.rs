//! Match the new file by URL in the frontmost Finder. Do not rely on titles.
use super::*;

unsafe extern "C" {
    fn CFURLGetTypeID() -> usize;
    fn CFArrayCreate(allocator: Ref, values: *const Ref, count: isize, callbacks: Ref) -> Ref;
    fn AXUIElementSetAttributeValue(element: Ref, key: *const NSString, value: Ref) -> i32;
}
impl Owned {
    fn is_role(&self, role: &str) -> bool {
        self.get("AXRole")
            .is_some_and(|r| unsafe { CFEqual(r.0, R::as_ptr(&ns(role)).cast()) != 0 })
    }
    fn count(&self) -> Option<isize> {
        unsafe { (CFGetTypeID(self.0) == CFArrayGetTypeID()).then(|| CFArrayGetCount(self.0)) }
    }
    fn at(&self, index: isize) -> Option<Self> {
        if !(0..self.count()?).contains(&index) {
            return None;
        }
        unsafe { Self::from_copy(CFRetain(CFArrayGetValueAtIndex(self.0, index))) }
    }
    fn matches_url(&self, file: &Path) -> bool {
        let Some(u) = self.get("AXURL") else {
            return false;
        };
        // AXURL is a CFURL, toll-free bridged with NSURL. Ignore other values.
        unsafe {
            CFGetTypeID(u.0) == CFURLGetTypeID()
                && path(&*u.0.cast::<NSURL>()).as_deref() == Some(file)
        }
    }
    fn contains_file(&self, file: &Path, depth: usize) -> bool {
        if self.matches_url(file) {
            return true;
        }
        // List view puts the filename field in a row's first cell. Icon view
        // returns a selected AXGroup wrapping one AXImage with the file URL.
        if depth == 0 {
            return false;
        }
        if self.is_role("AXGroup") {
            let Some(children) = self.get("AXChildren") else {
                return false;
            };
            return children.count() == Some(1)
                && children
                    .at(0)
                    .is_some_and(|icon| icon.is_role("AXImage") && icon.matches_url(file));
        }
        if !self.is_role("AXRow") && !self.is_role("AXCell") {
            return false;
        }
        let Some(kids) = self.get("AXChildren") else {
            return false;
        };
        (0..kids.count().unwrap_or(0).min(8))
            .any(|i| kids.at(i).is_some_and(|n| n.contains_file(file, depth - 1)))
    }
    fn unique_selection(&self) -> Option<Self> {
        if let Some(rows) = self.get("AXSelectedRows") {
            return if rows.count()? == 1 { rows.at(0) } else { None };
        }
        self.selected()
    }
}

/// On the desktop avoid opening a Desktop folder window. Select the exact
/// icon in the focused desktop group only if the selection is still empty.
fn select_desktop_icon(group: &Owned, file: &Path, pid: i32) -> bool {
    if !group.is_role("AXGroup")
        || !group
            .get("AXParent")
            .is_some_and(|p| p.is_role("AXScrollArea"))
        || group.get("AXSelectedChildren").and_then(|a| a.count()) != Some(0)
    {
        return false;
    }
    let Some(children) = group.get("AXChildren") else {
        return false;
    };
    let start = Instant::now();
    let count = children.count().unwrap_or(0);
    for i in (0..count).rev().take(160) {
        if start.elapsed() > Duration::from_millis(35) {
            return false;
        }
        let Some(icon) = children.at(i) else { continue };
        if !icon.contains_file(file, 1) {
            continue;
        }
        if ui::front() != pid || group.get("AXSelectedChildren").and_then(|a| a.count()) != Some(0)
        {
            return false;
        }
        // The icon is retained locally through the synchronous set operation.
        unsafe {
            let Some(list) = Owned::from_copy(CFArrayCreate(null(), &icon.0, 1, null())) else {
                return false;
            };
            return AXUIElementSetAttributeValue(group.0, &*ns("AXSelectedChildren"), list.0) == 0;
        }
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::mac) enum Selection {
    Pending,
    Exact,
    Editing,
    Interrupted,
}
impl Owned {
    fn same(&self, other: &Self) -> bool {
        unsafe { CFEqual(self.0, other.0) != 0 }
    }
    fn desktop_group(&self, app: &Owned) -> Option<Self> {
        // Depending on the window server the desktop focus may be its scroll
        // area or its icon group. Never set the selection in a folder window.
        let windows = app.get("AXWindows")?;
        for i in 0..windows.count()?.min(64) {
            let Some(scroll) = windows.at(i) else {
                continue;
            };
            if !scroll.is_role("AXScrollArea") {
                continue;
            }
            let children = scroll.get("AXChildren")?;
            for n in 0..children.count()?.min(4) {
                let group = children.at(n)?;
                if group.is_role("AXGroup") && (self.same(&group) || self.same(&scroll)) {
                    return Some(group);
                }
            }
        }
        None
    }
}
/// Query only roles, selection and file URLs, never names or editor text.
pub(in crate::mac) fn selection(pid: i32, file: &Path, desktop: bool) -> Selection {
    if pid <= 0 || ui::front() != pid || !accessibility_trusted() {
        return Selection::Interrupted;
    }
    let Some(app) = Owned::from_copy(unsafe { AXUIElementCreateApplication(pid) }) else {
        return Selection::Pending;
    };
    let Some(focus) = app.get("AXFocusedUIElement") else {
        return Selection::Pending;
    };
    if focus.is_role("AXTextField") || focus.is_role("AXTextArea") {
        return Selection::Editing;
    }
    if focus.is_role("AXMenu") || focus.is_role("AXMenuItem") {
        return Selection::Pending;
    }
    let group = if desktop {
        focus.desktop_group(&app)
    } else {
        None
    };
    let view = group.as_ref().unwrap_or(&focus);
    if group.is_some() {
        match view.get("AXSelectedChildren").and_then(|a| a.count()) {
            Some(0) => {
                select_desktop_icon(view, file, pid);
            }
            Some(1) => (),
            Some(_) => return Selection::Interrupted,
            None => return Selection::Pending,
        }
    }
    let Some(item) = view.unique_selection() else {
        return Selection::Pending;
    };
    if !item.contains_file(file, 2) {
        // An old selection during asynchronous reveal is expected. A new
        // selection made by the user on the desktop must not be replaced.
        return if group.is_some() {
            Selection::Interrupted
        } else {
            Selection::Pending
        };
    }
    if app
        .get("AXFocusedUIElement")
        .is_some_and(|now| now.same(&focus))
        && view
            .unique_selection()
            .is_some_and(|now| now.same(&item) && now.contains_file(file, 2))
    {
        Selection::Exact
    } else {
        Selection::Interrupted
    }
}
