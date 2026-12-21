//! Non-activating panels and input routing. The view owns its drawing commands so
//! AppKit can draw during modal tracking without borrowing the application state.
use super::*;
use objc2::Message;
use std::cell::{Cell, RefCell};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    History,
    Settings,
    ZoomLog,
    Reader,
    Shelf,
    Preview,
    Floating(u64),
    Editor(u64),
    Movie(u64),
    Flight(u64),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mouse {
    Down,
    Up,
    Drag,
    Right,
    Move,
    Scroll,
}
pub enum Event {
    Mouse(Id, Mouse, Point, R<NSEvent>),
    Key(Id, Binding),
    Press(Id, Cmd),
    Zoom(Id, f64, Point),
    Import(Vec<PathBuf>, bool),
    CopyFiles(Vec<PathBuf>),
    NewFile(&'static str, PathBuf),
    FolderService(PathBuf),
    Dragging(bool),
    Dragged(NSDragOperation),
    Menu(usize),
    Shortcut(u32),
    Status(bool),
    Timer,
    Outside(bool),
    Space,
    Active,
    Front(i32),
    Rescreen,
}
/// A lightweight native accessibility button for each active region in the
/// display list. The NSView owns the children, and their parent is weak.
struct Action {
    id: Id,
    command: Cmd,
}
define_class!(
    #[unsafe(super=NSAccessibilityElement)]
    #[thread_kind=MainThreadOnly]
    #[ivars=Action]
    struct ActionElement;
    unsafe impl NSObjectProtocol for ActionElement {}
    impl ActionElement {
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            self.route_press()
        }
    }
);
impl ActionElement {
    fn route_press(&self) -> bool {
        let Some(parent) = self.accessibilityParent() else {
            return false;
        };
        let Some(view) = parent.downcast_ref::<Canvas>() else {
            return false;
        };
        let action = self.ivars();
        if view.rect(&action.command).is_none() {
            return false;
        }
        let command = match &action.command {
            Cmd::Media(key) => Cmd::MediaCopy(key.clone()),
            other => other.clone(),
        };
        dispatch(Event::Press(action.id, command));
        true
    }
    fn new(view: &Canvas, id: Id, cmd: Cmd, label: &str, bounds: Rect) -> R<Self> {
        let this = Self::alloc(mt()).set_ivars(Action { id, command: cmd });
        // SAFETY: NSAccessibilityElement init and a weak NSView parent. All
        // element bounds are in that parent view's own coordinate space.
        unsafe {
            let element: R<Self> = msg_send![super(this), init];
            element.setAccessibilityParent(Some(view));
            element.setAccessibilityElement(true);
            element.setAccessibilityRole(Some(NSAccessibilityButtonRole));
            element.setAccessibilityLabel(Some(&ns(label)));
            element.setAccessibilityFrameInParentSpace(nr(bounds));
            element.setAccessibilityEnabled(true);
            element
        }
    }
}
pub(super) const SHELF_LIMIT_TAG: isize = 1;
#[derive(Default)]
pub struct Fields {
    id: Option<Id>,
    managed_drag: Cell<bool>,
    text_regions: RefCell<Vec<Rect>>,
    scene: RefCell<Scene>,
    backdrop: RefCell<Option<glass::Backdrop>>,
}
define_class!(
    // SAFETY: NSView subclasses live on the main thread. No retained object points back to this view.
    #[unsafe(super=NSView)]
    #[thread_kind=MainThreadOnly]
    #[ivars=Fields]
    pub struct Canvas;
    unsafe impl NSObjectProtocol for Canvas {}
    unsafe impl NSControlTextEditingDelegate for Canvas {
        #[unsafe(method(controlTextDidEndEditing:))]
        fn limit_ended(&self, note: &NSNotification) {
            if self.identity() == Some(Id::Settings)
                && let Some(control) = note.object()
                && let Some(field) = control.downcast_ref::<NSTextField>() {
                let raw = field.stringValue().to_string();
                let cmd = if field.tag() == SHELF_LIMIT_TAG { Cmd::CommitShelf(raw) } else { Cmd::CommitHistory(raw) };
                dispatch(Event::Press(Id::Settings, cmd));
            }
        }
    }
    unsafe impl NSTextFieldDelegate for Canvas {}
    unsafe impl NSTextDelegate for Canvas {
        #[unsafe(method(textDidChange:))]
        fn changed(&self,_note:&NSNotification){
            if let Some(id @ Id::Editor(_))=self.identity(){dispatch(Event::Press(id,Cmd::TextChanged))}
        }
    }
    unsafe impl NSTextViewDelegate for Canvas {
        #[unsafe(method(textView:doCommandBySelector:))]
        unsafe fn text_command(&self,text:&NSTextView,selector:objc2::runtime::Sel)->bool{
            self.route_text_command(text,selector)
        }
    }
    impl Canvas {
        #[unsafe(method(languageChanged:))]
        fn language_changed(&self, popup: &NSPopUpButton) {
            if self.identity() == Some(Id::Settings)
                && let Some(&choice) = system::Language::ALL.get(popup.indexOfSelectedItem() as usize) {
                dispatch(Event::Press(Id::Settings, Cmd::ChooseLanguage(choice)))
            }
        }
        #[unsafe(method(imageVisibilityChanged:))]
        fn image_visibility_changed(&self, popup: &NSPopUpButton) {
            if self.identity() == Some(Id::Settings)
                && let Some(&choice) = system::ImageVisibility::ALL.get(popup.indexOfSelectedItem() as usize) {
                dispatch(Event::Press(Id::Settings, Cmd::ChooseImageVisibility(choice)))
            }
        }
        #[unsafe(method(shelfModeChanged:))]
        fn shelf_mode_changed(&self, popup: &NSPopUpButton) {
            if self.identity() == Some(Id::Settings) && let index @ 0..=1 = popup.indexOfSelectedItem() {
                dispatch(Event::Press(Id::Settings, Cmd::ChooseShelfMode(index == 1)))
            }
        }
        #[unsafe(method(resetCursorRects))]
        fn reset_text_cursors(&self){
            unsafe{let _:()=msg_send![super(self), resetCursorRects];}
            let regions=self.ivars().text_regions.borrow();
            if !regions.is_empty(){
                let caret=NSCursor::IBeamCursor();let visible=rr(self.visibleRect());
                for region in regions.iter(){let r=region.clip(visible);if r.w>0.&&r.h>0.{self.addCursorRect_cursor(nr(r),&caret)}}
            }
        }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _rect: NSRect) {
            self.ivars().scene.borrow().paint(true)
        }
        #[unsafe(method(isOpaque))]
        fn opaque(&self) -> bool {
            false
        }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self) -> bool {
            true
        }
        #[unsafe(method(needsPanelToBecomeKey))]
        fn needs_key(&self) -> bool {
            // Preserve NSView's default behavior in the other panels.
            self.ivars().id != Some(Id::History)
                && unsafe { msg_send![super(self), needsPanelToBecomeKey] }
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            self.pointer(Mouse::Down, e)
        }
        #[unsafe(method(mouseDragged:))]
        fn drag(&self, e: &NSEvent) {
            self.pointer(Mouse::Drag, e)
        }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) {
            self.pointer(Mouse::Move, e)
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) {
            self.pointer(Mouse::Up, e)
        }
        #[unsafe(method(rightMouseDown:))]
        fn right(&self, e: &NSEvent) {
            self.pointer(Mouse::Right, e)
        }
        #[unsafe(method(scrollWheel:))]
        fn scroll(&self, e: &NSEvent) {
            self.pointer(Mouse::Scroll, e)
        }
        #[unsafe(method(keyDown:))]
        fn key(&self, e: &NSEvent) {
            self.forward_key(e)
        }
        #[unsafe(method(performKeyEquivalent:))]
        fn shortcut(&self, e: &NSEvent) -> bool {
            // The native field editor owns copy, paste, select-all and undo.
            // In particular Cmd+C must never finish the entire screenshot.
            if matches!(self.identity(),Some(Id::Editor(_) | Id::Settings)) && self.window().and_then(|w| w.firstResponder())
                .is_some_and(|r| r.downcast_ref::<NSTextView>().is_some()) {
                false
            } else if matches!(
                self.ivars().id,
                Some(Id::Editor(_) | Id::Floating(_) | Id::Shelf | Id::Settings)
            ) && e.modifierFlags().contains(NSEventModifierFlags::Command)
                && e.keyCode() != 12
            {
                self.forward_key(e);
                true
            } else {
                false
            }
        }
        #[unsafe(method(pinch:))]
        fn pinch(&self, g: &NSMagnificationGestureRecognizer) {
            let delta = g.magnification();
            g.setMagnification(0.);
            if let Some(id) = self.ivars().id
                && delta.is_finite()
                && delta != 0.
            {
                dispatch(Event::Zoom(id, delta, rp(NSEvent::mouseLocation())))
            }
        }
        #[unsafe(method(draggingEntered:))]
        fn entered(&self, s: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if s.draggingSource()
                .is_some_and(|obj| std::ptr::eq(&*obj, self as &AnyObject))
            {
                return NSDragOperation::None;
            }
            if self.ivars().id == Some(Id::Shelf) {
                dispatch(Event::Dragging(true));
                return NSDragOperation::Copy;
            }
            NSDragOperation::None
        }
        #[unsafe(method(draggingExited:))]
        fn left(&self, _s: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            dispatch(Event::Dragging(false))
        }
        #[unsafe(method(prepareForDragOperation:))]
        fn prepare(&self, _s: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            true
        }
        #[unsafe(method(performDragOperation:))]
        fn import(&self, s: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let paths = board::files(&s.draggingPasteboard());
            dispatch(Event::Dragging(false));
            if paths.is_empty() {
                false
            } else {
                dispatch(Event::Import(paths, false));
                true
            }
        }
    }
    unsafe impl NSDraggingSource for Canvas {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn mask(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            self.drag_mask()
        }
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _point: NSPoint, op: NSDragOperation) {
            self.ivars().managed_drag.set(false);
            dispatch(Event::Dragged(op))
        }
    }
);
impl Canvas {
    fn route_text_command(&self, text: &NSTextView, selector: objc2::runtime::Sel) -> bool {
        let Some(id @ Id::Editor(_)) = self.identity() else {
            return false;
        };
        if text.hasMarkedText() {
            return false;
        }
        // A Shift-Return is a new line, whether the key binding resolved
        // to insertLineBreak: or to the ordinary insertNewline: selector.
        if selector == sel!(insertLineBreak:)
            || (selector == sel!(insertNewline:)
                && NSApplication::sharedApplication(mt())
                    .currentEvent()
                    .is_some_and(|e| e.modifierFlags().contains(NSEventModifierFlags::Shift)))
        {
            return false;
        }
        let cmd = if selector == sel!(insertNewline:)
            || selector == sel!(insertNewlineIgnoringFieldEditor:)
        {
            Cmd::TextAccept
        } else if selector == sel!(cancelOperation:) {
            Cmd::TextCancel
        } else {
            return false;
        };
        dispatch(Event::Press(id, cmd));
        true
    }
    pub fn identity(&self) -> Option<Id> {
        self.ivars().id
    }
    fn create(id: Id, frame: Rect) -> R<Self> {
        let this = Self::alloc(mt()).set_ivars(Fields {
            id: Some(id),
            managed_drag: Cell::new(false),
            text_regions: RefCell::new(Vec::new()),
            scene: RefCell::new(Scene::default()),
            backdrop: RefCell::new(None),
        });
        let view: R<Self> = unsafe { msg_send![super(this),initWithFrame:nr(frame)] };
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        if !matches!(id, Id::Preview | Id::Flight(_)) {
            view.setAccessibilityElement(true);
            view.setAccessibilityRole(Some(unsafe { NSAccessibilityGroupRole }));
        }
        if id == Id::Shelf {
            view.registerForDraggedTypes(&NSArray::from_retained_slice(&[
                ns("public.file-url"),
                ns("NSFilenamesPboardType"),
            ]));
        }
        if matches!(id, Id::Floating(_)) {
            let pinch = NSMagnificationGestureRecognizer::new(mt());
            unsafe {
                pinch.setTarget(Some(&view));
                pinch.setAction(Some(sel!(pinch:)));
            }
            view.addGestureRecognizer(&pinch);
        }
        view
    }
    fn pointer(&self, kind: Mouse, e: &NSEvent) {
        if let Some(id) = self.ivars().id {
            let p = rp(self.convertPoint_fromView(e.locationInWindow(), None));
            dispatch(Event::Mouse(id, kind, p, e.retain()))
        }
    }
    fn forward_key(&self, e: &NSEvent) {
        if let Some(id) = self.ivars().id {
            dispatch(Event::Key(id, binding(e)))
        }
    }
    pub fn text_regions(&self, regions: Vec<Rect>) {
        if *self.ivars().text_regions.borrow() == regions {
            return;
        }
        self.ivars().text_regions.replace(regions);
        if let Some(win) = self.window() {
            win.invalidateCursorRectsForView(self)
        }
    }
    pub fn set_artwork(&self, scene: Scene) {
        self.ivars()
            .backdrop
            .borrow()
            .as_ref()
            .expect("glass surface")
            .set_artwork(scene);
    }
    pub fn set(&self, s: Scene) {
        if let Some(backdrop) = self.ivars().backdrop.borrow_mut().as_mut() {
            backdrop.sync(&s, rr(self.bounds()));
        }
        let previous = self.ivars().scene.replace(s);
        if previous.hits != self.ivars().scene.borrow().hits {
            self.refresh_accessibility()
        }
        self.setNeedsDisplay(true)
    }
    fn refresh_accessibility(&self) {
        let Some(id) = self.identity() else { return };
        let native = self.subviews();
        let mut children: Vec<R<AnyObject>> = native
            .iter()
            .filter(|v| !v.isHidden())
            .map(|v| v.into_super().into_super().into_super())
            .collect();
        let bounds = rr(self.bounds());
        for (r, cmd, label) in &self.ivars().scene.borrow().hits {
            let r = r.clip(bounds);
            if r.w <= 0.
                || r.h <= 0.
                || label.is_empty()
                || matches!(
                    cmd,
                    Cmd::Noop
                        | Cmd::Size(4)
                        | Cmd::FocusSearch
                        | Cmd::TextFocus
                        | Cmd::Language
                        | Cmd::SetHistory
                        | Cmd::SetShelf
                        | Cmd::ShelfMode
                        | Cmd::ImageVisibility
                )
            {
                continue;
            }
            let element = ActionElement::new(self, id, cmd.clone(), label, r);
            children.push(element.into_super().into_super().into_super());
        }
        // The array is copied by AppKit. The native search field or player
        // remains accessible alongside the custom actions.
        unsafe { self.setAccessibilityChildren(Some(&NSArray::from_retained_slice(&children))) }
    }
    pub fn check_accessibility(&self, cmd: &Cmd) -> bool {
        self.accessibilityChildren().is_some_and(|children| {
            children.iter().any(|c| {
                c.downcast_ref::<ActionElement>().is_some_and(|e| {
                    &e.ivars().command == cmd
                        && e.accessibilityLabel().is_some()
                        && e.accessibilityPerformPress()
                })
            })
        })
    }
    pub fn hit(&self, p: Point) -> Option<Cmd> {
        self.ivars().scene.borrow().at(p)
    }
    pub fn label_for(&self, cmd: &Cmd) -> Option<String> {
        self.ivars()
            .scene
            .borrow()
            .hits
            .iter()
            .find(|(_, c, _)| c == cmd)
            .map(|(_, _, s)| s.clone())
    }
    pub fn rect(&self, cmd: &Cmd) -> Option<Rect> {
        self.ivars()
            .scene
            .borrow()
            .hits
            .iter()
            .find(|(_, c, _)| c == cmd)
            .map(|(r, _, _)| *r)
    }
    pub fn tooltip(&self, p: Point) {
        let scene = self.ivars().scene.borrow();
        let tip = scene.tip(p).map(ns);
        self.setToolTip(tip.as_deref())
    }
    pub(super) fn drag_mask(&self) -> NSDragOperation {
        if self.ivars().managed_drag.get() {
            NSDragOperation::Copy | NSDragOperation::Move | NSDragOperation::Delete
        } else {
            NSDragOperation::Copy
        }
    }
    pub fn drag_copy(
        &self,
        file: &Path,
        frame: Rect,
        thumb: &NSImage,
        event: &NSEvent,
        managed: bool,
    ) {
        self.ivars().managed_drag.set(managed);
        let u = url(file);
        let item = NSDraggingItem::initWithPasteboardWriter(
            NSDraggingItem::alloc(),
            ProtocolObject::from_ref(&*u),
        );
        unsafe { item.setDraggingFrame_contents(nr(frame), Some(thumb)) };
        let session = self.beginDraggingSessionWithItems_event_source(
            &NSArray::from_slice(&[&*item]),
            event,
            ProtocolObject::from_ref(self),
        );
        session.setAnimatesToStartingPositionsOnCancelOrFail(true);
    }
}
pub fn binding(e: &NSEvent) -> Binding {
    Binding {
        code: e.keyCode() as u32,
        mods: hotkeys::mods(e.modifierFlags()),
    }
}
define_class!(
    #[unsafe(super=NSPanel)]
    #[thread_kind=MainThreadOnly]
    #[ivars=bool]
    pub struct Panel;
    impl Panel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn key(&self) -> bool {
            *self.ivars()
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn main(&self) -> bool {
            false
        }
    }
);
pub struct Window {
    pub panel: R<Panel>,
    pub view: R<Canvas>,
    panel_surface: Option<R<NSGlassEffectView>>,
}
impl Window {
    pub fn new(id: Id, frame: Rect) -> Self {
        // AppKit draws the window shadow outside the content layer's mask.
        // Our continuous rounded panels provide their own inset rim.
        let shadow = matches!(id, Id::Preview);
        let artwork = matches!(id, Id::Editor(_) | Id::Floating(_));
        let passive = matches!(id, Id::Preview | Id::Flight(_));
        let mask = if id == Id::Settings {
            NSWindowStyleMask::Borderless
        } else {
            NSWindowStyleMask::NonactivatingPanel
        };
        let this = Panel::alloc(mt()).set_ivars(!passive && id != Id::ZoomLog);
        let panel: R<Panel> = unsafe {
            msg_send![super(this),initWithContentRect:nr(frame),styleMask:mask,backing:NSBackingStoreType::Buffered,defer:false]
        };
        // Ownership stays with Window for the lifetime of all controls and menus.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(shadow);
        panel.setHidesOnDeactivate(false);
        panel.setCanHide(false);
        // Sparkle's progress and available-update windows use the normal level.
        // A floating Settings panel can cover them even when they are key.
        panel.setFloatingPanel(id != Id::Settings);
        // Clicking a history row must not take the keyboard from the destination.
        // The native search field requests it when the user edits the query.
        panel.setBecomesKeyOnlyIfNeeded(!matches!(id, Id::Settings | Id::Editor(_) | Id::Reader));
        panel.setAcceptsMouseMovedEvents(true);
        panel.setIgnoresMouseEvents(passive);
        panel.setLevel(match id {
            Id::Shelf => NSStatusWindowLevel + 1,
            Id::Preview | Id::Flight(_) => NSStatusWindowLevel + 2,
            Id::Editor(_) => NSScreenSaverWindowLevel,
            Id::Settings => NSNormalWindowLevel,
            Id::Reader => NSFloatingWindowLevel + 4,
            _ => NSFloatingWindowLevel + 1,
        });
        let mut flags = NSWindowCollectionBehavior::FullScreenAuxiliary;
        if matches!(id, Id::Shelf | Id::Preview | Id::Flight(_) | Id::Editor(_)) {
            flags |= NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle;
        } else if id != Id::Settings {
            flags |= NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::IgnoresCycle;
        }
        panel.setCollectionBehavior(flags);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        let bounds = rect(0., 0., frame.w, frame.h);
        let view = Canvas::create(id, bounds);
        let mut panel_surface = None;
        if !passive {
            // Keep the canvas and its field editor in the same responder tree.
            // The native glass behind them samples the desktop without any
            // screen capture. The canvas keeps all mouse and keyboard handling.
            let host = NSView::initWithFrame(NSView::alloc(mt()), nr(bounds));
            if matches!(
                id,
                Id::History | Id::Settings | Id::Movie(_) | Id::ZoomLog | Id::Reader
            ) {
                // Diffuse the other app as a single surface, including space
                // between groups and the footer of a non-key history window.
                panel_surface = Some(glass::install_panel(&host, bounds));
            } else {
                let backdrop = glass::Backdrop::install(&host, bounds, artwork);
                view.ivars().backdrop.replace(Some(backdrop));
            }
            host.addSubview(&view);
            panel.setContentView(Some(&host));
        } else {
            panel.setContentView(Some(&view))
        }
        panel.setTitle(&ns("Pastes"));
        Self {
            panel,
            view,
            panel_surface,
        }
    }
    pub fn set_panel(&self, scene: Scene, solid: bool) {
        if let Some(effect) = &self.panel_surface
            && effect.isHidden() != solid
        {
            effect.setHidden(solid);
        }
        self.view.set(scene);
    }
    pub fn frame(&self) -> Rect {
        rr(self.panel.frame())
    }
    pub fn bounds(&self) -> Rect {
        rr(self.view.bounds())
    }
    pub fn visible(&self) -> bool {
        self.panel.isVisible()
    }
    pub fn hide(&self) {
        self.panel.orderOut(None)
    }
    pub fn show(&self, key: bool) {
        if key {
            self.panel.makeKeyAndOrderFront(None);
            self.panel.makeFirstResponder(Some(&self.view));
        } else {
            self.panel.orderFrontRegardless()
        }
    }
    pub fn resize(&self, r: Rect) {
        self.panel.setFrame_display(nr(r), false)
    }
    pub fn local(&self) -> Point {
        rp(NSEvent::mouseLocation()) - self.frame().origin()
    }
    pub(super) fn check_layout(&self) -> usize {
        let fields = self.view.ivars();
        let s = fields.scene.borrow();
        diagnostics::check_drawing(&s);
        if let Some(effect) = &self.panel_surface {
            assert!(!self.panel.isOpaque() && !self.panel.hasShadow());
            let host = self.panel.contentView().expect("panel host");
            let layer = host.layer().expect("layer-backed panel");
            assert!(host.clipsToBounds() && layer.masksToBounds());
            assert_eq!(layer.cornerRadius(), panels::PANEL_RADIUS);
            assert_eq!(effect.style(), NSGlassEffectViewStyle::Regular);
            assert_eq!(rr(effect.frame()), self.bounds().inset(panels::PANEL_RIM));
            assert_eq!(
                effect.cornerRadius() + panels::PANEL_RIM,
                layer.cornerRadius()
            );
            return usize::from(!effect.isHidden());
        }
        fields
            .backdrop
            .borrow()
            .as_ref()
            .map_or(0, glass::Backdrop::active_slots)
    }
    pub fn snapshot(&self, dest: &Path) -> Result<()> {
        self.check_layout();
        let view = self.panel.contentView().ok_or("No content")?;
        let r = view.bounds();
        view.layoutSubtreeIfNeeded();
        let rep = view
            .bitmapImageRepForCachingDisplayInRect(r)
            .ok_or("Cannot allocate snapshot")?;
        view.cacheDisplayInRect_toBitmapImageRep(r, &rep);
        if self.panel_surface.is_some() {
            diagnostics::check_panel_corners(&rep, self.bounds());
        }
        pastes::atomic_write(dest, &board::as_png(&rep)?)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.close();
    }
}
pub fn screens() -> Vec<R<NSScreen>> {
    NSScreen::screens(mt()).iter().collect()
}
pub fn active_screen() -> R<NSScreen> {
    let p = rp(NSEvent::mouseLocation());
    screens()
        .into_iter()
        .find(|s| rr(s.frame()).contains(p))
        .or_else(|| NSScreen::mainScreen(mt()))
        .expect("No display available")
}
pub fn front() -> i32 {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map_or(0, |a| a.processIdentifier())
}
pub fn activate() {
    #[allow(deprecated)]
    NSApplication::sharedApplication(mt()).activateIgnoringOtherApps(true);
}
pub fn reduce_motion() -> bool {
    unsafe {
        msg_send![
            &*NSWorkspace::sharedWorkspace(),
            accessibilityDisplayShouldReduceMotion
        ]
    }
}
pub fn reduce_transparency() -> bool {
    unsafe {
        msg_send![
            &*NSWorkspace::sharedWorkspace(),
            accessibilityDisplayShouldReduceTransparency
        ]
    }
}
