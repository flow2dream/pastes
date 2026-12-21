//! Native field with its own text storage and input method, no modal loop.
use super::*;
pub struct Memo {
    pub field: R<NSTextView>,
    pub scroll: R<NSScrollView>,
}
impl Memo {
    pub fn new(frame: Rect, size: f64, name: &str) -> Self {
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mt()), nr(frame));
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDrawsBackground(false);
        let field =
            NSTextView::initWithFrame(NSTextView::alloc(mt()), nr(rect(0., 0., frame.w, frame.h)));
        field.setRichText(false);
        field.setEditable(true);
        field.setSelectable(true);
        field.setAllowsUndo(true);
        field.setFont(Some(&NSFont::systemFontOfSize_weight(size, 0.08)));
        field.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref(),
        );
        field.setTextColor(Some(&NAVY.native()));
        field.setInsertionPointColor(Some(&BLUE.native()));
        field.setDrawsBackground(false);
        field.setTextContainerInset(NSSize::new(3., 3.));
        field.setAutomaticQuoteSubstitutionEnabled(false);
        field.setAutomaticDashSubstitutionEnabled(false);
        field.setAutomaticTextReplacementEnabled(false);
        field.setAutomaticSpellingCorrectionEnabled(false);
        field.setMinSize(NSSize::new(0., frame.h));
        field.setMaxSize(NSSize::new(1_000_000., 10_000_000.));
        field.setVerticallyResizable(true);
        field.setHorizontallyResizable(false);
        field.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        if let Some(tc) = unsafe { field.textContainer() } {
            tc.setContainerSize(NSSize::new(frame.w, 10_000_000.));
            tc.setWidthTracksTextView(true);
        }
        field.setAccessibilityLabel(Some(&ns(name)));
        scroll.setDocumentView(Some(&field));
        Self { field, scroll }
    }
    pub fn remove(&self) {
        self.field.setDelegate(None);
        self.scroll.removeFromSuperview();
    }
}
