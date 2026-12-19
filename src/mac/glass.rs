//! Live, per-control Liquid Glass. Keep the AppKit backdrop and the hit-tested
//! canvas in sibling views. Glass never owns focus or handles a click.
use super::*;
use draw::Paint;
use std::cell::RefCell;

/// Use a single full-size glass layer for the two panels. The host follows
/// system appearance, including when history opens without taking focus.
pub(super) fn install_panel(host: &NSView, bounds: Rect) -> R<NSGlassEffectView> {
    host.setWantsLayer(true);
    // Clip the common parent so the glass and the canvas share an outline,
    // even when the material is hidden or the history window changes size.
    host.setClipsToBounds(true);
    if let Some(layer) = host.layer() {
        layer.setCornerRadius(panels::PANEL_RADIUS);
        layer.setMasksToBounds(true);
    }
    let effect = NSGlassEffectView::initWithFrame(
        NSGlassEffectView::alloc(mt()),
        nr(bounds.inset(panels::PANEL_RIM)),
    );
    effect.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    effect.setStyle(NSGlassEffectViewStyle::Regular);
    effect.setCornerRadius(panels::PANEL_RADIUS - panels::PANEL_RIM);
    effect.setAccessibilityElement(false);
    host.addSubview(&effect);
    effect
}

// The frozen image belongs below the glass. Resizing an overlay or changing
// the selected tool doesn't modify the full-resolution image being exported.
define_class!(
    #[unsafe(super=NSView)]
    #[thread_kind=MainThreadOnly]
    #[ivars=RefCell<Scene>]
    struct Artwork;
    impl Artwork {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _dirty: NSRect) {
            self.ivars().borrow().paint(false);
        }
    }
);
impl Artwork {
    fn install(host: &NSView) -> R<Self> {
        let this = Self::alloc(mt()).set_ivars(RefCell::default());
        let view: R<Self> = unsafe { msg_send![super(this), initWithFrame:host.bounds()] };
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.setAccessibilityElement(false);
        host.addSubview(&view);
        view
    }
}

struct Slot {
    clip: R<NSView>,
    glass: R<NSGlassEffectView>,
    geometry: Option<(Rect, Rect, f64, NSGlassEffectViewStyle)>,
}
impl Slot {
    fn new(root: &NSView) -> Self {
        let clip = NSView::initWithFrame(NSView::alloc(mt()), NSRect::ZERO);
        clip.setClipsToBounds(true);
        clip.setWantsLayer(true);
        if let Some(layer) = clip.layer() {
            layer.setMasksToBounds(true);
        }
        clip.setAccessibilityElement(false);
        let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mt()), NSRect::ZERO);
        // Apply Dark Aqua only to the material behind the white labels.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        glass.setAppearance(dark.as_deref());
        glass.setAccessibilityElement(false);
        clip.addSubview(&glass);
        root.addSubview(&clip);
        Self {
            clip,
            glass,
            geometry: None,
        }
    }
    fn place(&mut self, frame: Rect, viewport: Rect, radius: f64, style: NSGlassEffectViewStyle) {
        if self.geometry == Some((frame, viewport, radius, style)) {
            return;
        }
        // The shell stays clear. Cards and standalone controls have a regular
        // backing for contrast even when the window underneath is pure white.
        if self.glass.style() != style {
            self.glass.setStyle(style);
        }
        // Preserve the original curvature as the row scrolls past either edge.
        self.clip.setFrame(nr(viewport));
        self.glass.setFrame(nr(rect(
            frame.x - viewport.x,
            frame.y - viewport.y,
            frame.w,
            frame.h,
        )));
        self.glass.setCornerRadius(radius);
        if self.geometry.is_none() {
            self.clip.setHidden(false);
        }
        self.geometry = Some((frame, viewport, radius, style));
    }
}

pub struct Backdrop {
    root: R<NSView>,
    art: Option<R<Artwork>>,
    slots: Vec<Slot>,
}
impl Backdrop {
    pub fn install(host: &NSView, bounds: Rect, artwork: bool) -> Self {
        let resizable = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        host.setWantsLayer(true);
        let art = artwork.then(|| Artwork::install(host));
        let root = NSView::initWithFrame(NSView::alloc(mt()), nr(bounds));
        root.setAutoresizingMask(resizable);
        root.setAccessibilityElement(false);
        host.addSubview(&root);
        Self {
            root,
            art,
            slots: vec![],
        }
    }
    pub fn set_artwork(&self, scene: Scene) {
        let art = self.art.as_ref().expect("artwork surface");
        art.ivars().replace(scene);
        art.setNeedsDisplay(true);
    }
    /// Inspect the actual native layers from isolated layout tests.
    pub(super) fn active_slots(&self) -> usize {
        self.slots.iter().filter(|s| !s.clip.isHidden()).count()
    }
    pub fn sync(&mut self, scene: &Scene, bounds: Rect) {
        let mut used = 0;
        let mut clips = vec![bounds];
        // The display list only contains visible rows, even for a very large
        // history. Reuse their glass layers across hovers and scroll events.
        for op in &scene.ops {
            let clip = *clips.last().expect("balanced scene clips");
            match op {
                Paint::Clip(r, _) => clips.push(clip.clip(*r)),
                Paint::Shadow(..) | Paint::Rotate(..) => clips.push(clip),
                Paint::Pop => {
                    clips.pop();
                }
                Paint::Glass(frame, radius, c, style) if c.1 < 1. => {
                    let region = frame.inset(-2.).clip(clip);
                    if region.h < 1. || region.w < 1. {
                        continue;
                    }
                    if used == self.slots.len() {
                        self.slots.push(Slot::new(&self.root));
                    }
                    self.slots[used].place(*frame, region, *radius, *style);
                    used += 1;
                }
                _ => {}
            }
        }
        debug_assert_eq!(clips.len(), 1);
        for slot in &mut self.slots[used..] {
            if slot.geometry.take().is_some() {
                slot.clip.setHidden(true);
            }
        }
    }
}
