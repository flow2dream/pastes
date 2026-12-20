//! A native, single-line field in the editor's own view hierarchy. Its field
//! editor receives keyboard and input-method events without a modal run loop.
use super::*;

pub(super) const FONT_RATIO: f64 = 0.74;
const CARD_H: f64 = 144.;
const MIN_SIZE: f64 = 8.;
const MAX_SIZE: f64 = 96.;

pub(super) struct Draft {
    pub(super) index: Option<usize>,
    field: R<NSTextField>,
    anchor: Point,
    size: f64,
    color: usize,
    card: Rect,
    level: NSWindowLevel,
}
impl Draft {
    pub(super) fn focus(&self, win: &Window) {
        if self.field.currentEditor().is_none() {
            win.panel.makeFirstResponder(Some(&self.field));
            // NSTextField owns the field editor only while it has focus.
            unsafe { self.field.selectText(None) };
        }
    }
    fn value(&self) -> String {
        let value = self
            .field
            .currentEditor()
            .map_or_else(|| self.field.stringValue(), |e| e.string());
        value
            .to_string()
            .replace("\r\n", " ")
            .replace(['\r', '\n', '\t'], " ")
    }
    pub(super) fn composing(&self) -> bool {
        self.field.currentEditor().is_some_and(|e| {
            e.downcast_ref::<NSTextView>()
                .is_some_and(|t| t.hasMarkedText())
        })
    }
    // Measure in points using exactly the preview font. Leave space for glyph
    // overhang and move a label near the right/top edge back into the selection.
    fn bounds(&self, value: &str, selection: Rect) -> Rect {
        let width = draw::text_width(value, self.size, 0.23) + 4.;
        let height = self.size / FONT_RATIO;
        let scale = (selection.w / width).min(selection.h / height).min(1.);
        rect(self.anchor.x, self.anchor.y, width * scale, height * scale).inside(selection)
    }
    fn place(&mut self, selection: Rect, screen: Rect) {
        let height = (self.size / FONT_RATIO).min(selection.h);
        let preview = rect(self.anchor.x, self.anchor.y, 0., height).inside(selection);
        self.card = text_card(preview, screen);
        let input = self.input();
        self.field
            .setFrame(nr(rect(input.x + 12., input.y + 8., input.w - 24., 24.)));
    }
    fn input(&self) -> Rect {
        rect(self.card.x + 13., self.card.y + 52., self.card.w - 26., 40.)
    }
}

fn text_card(preview: Rect, screen: Rect) -> Rect {
    let safe = screen.inset(10.);
    let width = 430_f64.min(safe.w);
    // Put the field on the roomier side if neither side can fit the full gap.
    let below = preview.y - safe.y;
    let above = safe.top() - preview.top();
    let bottom = if below >= CARD_H + 16. || (above < CARD_H + 16. && below >= above) {
        preview.y - CARD_H - 16.
    } else {
        preview.top() + 16.
    };
    rect(preview.x - 24., bottom, width, CARD_H).inside(safe)
}
impl Editor {
    pub(super) fn begin_text(&mut self, point: Point, index: Option<usize>, p: &Prefs) {
        self.drag = None;
        self.hover = None;
        self.hint = false;
        self.doc.finish();
        let old = index.map(|i| &self.doc.marks[i]);
        let anchor = old.map_or(point, |m| self.pixels.map(m.bounds().origin(), self.area));
        let size = old.map_or(24., |m| {
            self.pixels.map_rect(m.bounds(), self.area).h * FONT_RATIO
        });
        let Some(selection) = self.selection else {
            return;
        };
        let field = NSTextField::initWithFrame(NSTextField::alloc(mt()), NSRect::ZERO);
        field.setEditable(true);
        field.setSelectable(true);
        field.setBezeled(false);
        field.setBordered(false);
        field.setFocusRingType(NSFocusRingType::None);
        field.setDrawsBackground(false);
        field.setUsesSingleLineMode(true);
        if let Some(cell) = field.cell() {
            cell.setScrollable(true);
        }
        field.setFont(Some(&NSFont::systemFontOfSize_weight(17., 0.12)));
        // Keep the field and its insertion point legible on the white inset.
        field.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref(),
        );
        field.setTextColor(Some(&NAVY.native()));
        field.setPlaceholderString(Some(&ns(p.l("在这里输入文字…", "Type your text here…"))));
        field.setAccessibilityLabel(Some(&ns(p.l("标注文字", "Annotation text"))));
        if let Some(mark) = old {
            field.setStringValue(&ns(&mark.text));
        }
        let mut text = Draft {
            field,
            index,
            anchor,
            size,
            color: old.map_or(self.doc.color, |m| m.color),
            card: Rect::default(),
            level: self.win.panel.level(),
        };
        text.place(selection, self.win.bounds());
        // The canvas outlives its subviews and the delegate property is weak.
        unsafe {
            text.field
                .setDelegate(Some(ProtocolObject::from_ref(&*self.win.view)))
        };
        self.win.view.addSubview(&text.field);
        // Allow the system input method's candidate window above the capture
        // overlay. Restore the exact original level on either exit path.
        self.win.panel.setLevel(NSStatusWindowLevel + 2);
        if !p.isolated {
            self.win.panel.makeKeyWindow();
        }
        text.focus(&self.win);
        self.draft = Some(text);
        self.render(p);
    }
    fn end_text(&mut self, confirm: bool) {
        let Some(text) = self.draft.take() else {
            return;
        };
        let value = text.value();
        // Stop notifications before ending first-responder ownership. The value
        // has already been read directly from the live editor, including paste.
        unsafe { text.field.setDelegate(None) };
        text.field.abortEditing();
        text.field.removeFromSuperview();
        self.win.panel.setLevel(text.level);
        self.win.panel.makeFirstResponder(Some(&self.win.view));
        self.hover = None;
        self.hint = false;
        self.drag = None;
        if confirm
            && !value.trim().is_empty()
            && let Some(sel) = self.selection
        {
            let pixels = self.text_bounds(&text, &value, sel);
            self.doc.commit_text(text.index, pixels, value, text.color);
        }
        self.doc.tool = Tool::Select;
    }
    // Preserve manually resized marks on an unchanged edit, including exact
    // pixel bounds. The native field itself is always measured in points.
    fn text_bounds(&self, text: &Draft, value: &str, selection: Rect) -> Rect {
        if let Some(i) = text.index
            && let Some(m) = self.doc.marks.get(i)
            && m.text == value
            && self.pixels.map_rect(m.bounds(), self.area).h * FONT_RATIO == text.size
        {
            return m.bounds();
        }
        self.area
            .map_rect(text.bounds(value, selection), self.pixels)
    }
    pub(super) fn draft_mouse(&mut self, k: Mouse, point: Point) -> Option<Cmd> {
        let hit = self.win.view.hit(point);
        match k {
            Mouse::Down => {
                self.hint = false;
                if let Some(cmd) = hit {
                    self.drag = Some(Drag::Button(cmd));
                    None
                } else {
                    Some(Cmd::TextAccept)
                }
            }
            Mouse::Up => match self.drag.take() {
                Some(Drag::Button(cmd)) if hit.as_ref() == Some(&cmd) => Some(cmd),
                _ => None,
            },
            _ => None,
        }
    }
    pub(super) fn draft_action(&mut self, cmd: Cmd, p: &Prefs) {
        let Some(text) = &mut self.draft else { return };
        match cmd {
            Cmd::TextAccept => self.end_text(true),
            Cmd::TextCancel | Cmd::Close => self.end_text(false),
            Cmd::TextChanged => (),
            Cmd::Swatch(i) if i < COLORS.len() => {
                text.color = i;
                text.focus(&self.win);
            }
            Cmd::TextSize(delta) => {
                text.size = (text.size + f64::from(delta)).clamp(MIN_SIZE, MAX_SIZE);
                if let Some(selection) = self.selection {
                    text.place(selection, self.win.bounds());
                }
                text.focus(&self.win);
            }
            Cmd::TextFocus | Cmd::Noop => text.focus(&self.win),
            _ => return,
        }
        self.render(p);
    }
    pub(super) fn draw_draft(
        &self,
        s: &mut Scene,
        text: &Draft,
        selection: Rect,
        p: &Prefs,
        t: Theme,
    ) {
        let value = text.value();
        let bounds = self
            .pixels
            .map_rect(self.text_bounds(text, &value, selection), self.area);
        let tint = Color(COLORS[text.color], 1.);
        if !value.trim().is_empty() {
            s.clip(selection, 0.);
            s.ops.push(draw::Paint::Annotation(
                bounds,
                value,
                (bounds.h * FONT_RATIO).max(2.),
                tint,
            ));
            s.pop();
        }
        // A two-tone outline remains visible on both dark and white pictures.
        if bounds.w <= 4. {
            let caret = rect(bounds.x, bounds.y, 2.5, bounds.h);
            s.border(caret.inset(-1.), 2., NAVY, 2.);
            s.fill(caret, 1., SUN);
        } else {
            s.border(bounds.inset(-4.), 5., NAVY.a(0.78), 2.6);
            s.border(bounds.inset(-4.), 5., SUN, 1.25);
        }
        let card = text.card;
        s.glass(card, 21., t.hud);
        s.hit(card, Cmd::Noop, "");
        let top = card.top() - 26.;
        s.duck(rect(card.x + 13., top - 15., 35., 30.), Duck::Head);
        let title = if text.index.is_some() {
            p.l("编辑文字", "Edit text")
        } else {
            p.l("添加文字", "Add text")
        };
        s.text(
            rect(card.x + 55., top - 15., card.w - 231., 30.),
            title,
            15.,
            0.35,
            WHITE,
        );
        let done = rect(card.right() - 95., top - 16., 82., 32.);
        let cancel = rect(done.x - 80., done.y, 74., done.h);
        for (r, cmd, label) in [
            (cancel, Cmd::TextCancel, p.l("取消 Esc", "Cancel")),
            (done, Cmd::TextAccept, p.l("完成 ↩", "Done ↩")),
        ] {
            let hover = self.hover.as_ref().is_some_and(|(c, _)| c == &cmd);
            let color = if cmd == Cmd::TextAccept {
                s.sunny(r, 11., hover);
                NAVY
            } else {
                s.fill(r, 11., WHITE.a(if hover { 0.24 } else { 0.13 }));
                WHITE
            };
            s.center(r, label, 13., 0.3, color);
            s.hit(r, cmd, label);
        }
        let input = text.input();
        s.tile(input, 11., WHITE, BLUE, 1.6);
        s.hit(input, Cmd::TextFocus, "");
        let y = card.y + 26.;
        let size = rect(card.x + 13., y - 16., 110., 32.);
        s.fill(size, 11., WHITE.a(0.13));
        s.center(size, format!("{:.0} pt", text.size), 12.5, 0.25, WHITE);
        for (x, delta, icon, label) in [
            (size.x, -2, "minus", p.l("减小字号", "Smaller text")),
            (
                size.right() - 32.,
                2,
                "plus",
                p.l("增大字号", "Larger text"),
            ),
        ] {
            let button = rect(x, size.y, 32., size.h);
            if self
                .hover
                .as_ref()
                .is_some_and(|(c, _)| c == &Cmd::TextSize(delta))
            {
                s.fill(button, 10., WHITE.a(0.18));
            }
            s.icon(button.inset(9.), icon, WHITE);
            s.hit(button, Cmd::TextSize(delta), label);
        }
        let left = size.right() + 10.;
        let step = (card.right() - left - 12.) / COLORS.len() as f64;
        for i in 0..COLORS.len() {
            let button = rect(left + step * i as f64, y - 16., step, 32.);
            self.swatch(s, p, button, i, text.color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_panel_stays_visible_and_clear_of_the_preview() {
        for (w, h) in [(640., 480.), (800., 500.), (1440., 900.)] {
            let screen = rect(0., 0., w, h);
            for x in [0., w * 0.5, w] {
                for y in [0., 140., 172., h * 0.5, h - 2.] {
                    for size in [MIN_SIZE, 24., 44., MAX_SIZE] {
                        let preview = rect(x, y, 64., size / FONT_RATIO).inside(screen);
                        let card = text_card(preview, screen);
                        assert_eq!(card.w, 430.);
                        assert_eq!(card.h, CARD_H);
                        assert!(
                            card.x >= 9.
                                && card.right() <= w - 9.
                                && card.y >= 9.
                                && card.top() <= h - 9.
                        );
                        assert!(
                            card.y >= preview.top() + 8. || card.top() <= preview.y - 8.,
                            "{card:?} overlaps {preview:?}"
                        );
                    }
                }
            }
        }
    }
}
