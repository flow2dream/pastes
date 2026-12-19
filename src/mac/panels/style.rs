//! History and Settings share one continuous frosted surface. Use the system
//! appearance for text. Floating tools over user images keep their own palette.
use super::*;

// RADIUS follows the outer clip. All inset paths share its arc center.
pub(in crate::mac) const RADIUS: f64 = 26.;
pub(in crate::mac) const RIM: f64 = 1.;

#[derive(Clone, Copy)]
pub(in crate::mac) struct Palette {
    pub theme: Theme,
    pub ink: Color,
    pub secondary: Color,
    pub action: Color,
    pub accent: Color,
    pub divider: Color,
    pub hover: Color,
    pub danger: Color,
    pub background: Color,
    pub card: Color,
    pub stroke: Color,
}
impl Palette {
    pub fn for_panels(t: Theme, force_solid: bool) -> Self {
        let t = Theme::new(t.dark, t.contrast, t.solid || force_solid);
        let choose = |day, night| if t.dark { night } else { day };
        let ink = choose(Color(0x19202c, 1.), Color(0xf6f7fb, 1.));
        let accent = choose(Color(0x0055bc, 1.), Color(0x94cfff, 1.));
        Self {
            theme: t,
            ink,
            accent,
            secondary: if t.contrast {
                ink
            } else {
                choose(Color(0x3e485a, 1.), Color(0xcbd4e4, 1.))
            },
            action: if t.contrast {
                ink
            } else {
                choose(Color(0x5d6b7f, 1.), Color(0xb6c2d4, 1.))
            },
            danger: choose(RED, Color(0xff8f86, 1.)),
            divider: ink.a(if t.contrast { 0.55 } else { 0.14 }),
            hover: accent.a(if t.dark { 0.17 } else { 0.09 }),
            // Bound text contrast even while the native backdrop is updating.
            background: choose(Color(0xe7edf6, 1.), Color(0x131821, 1.)).a(if t.solid {
                1.
            } else {
                0.87
            }),
            card: choose(WHITE, Color(0x343b47, 1.)).a(if t.solid { 1. } else { 0.79 }),
            stroke: if t.contrast {
                ink.a(0.62)
            } else {
                choose(WHITE.a(0.96), WHITE.a(0.14))
            },
        }
    }
    pub fn base(self, s: &mut Scene, bounds: Rect) {
        // A stroke straddles its path. Draw the entire border inside the mask.
        let edge = RIM * 0.5;
        s.tile(
            bounds.inset(edge),
            RADIUS - edge,
            self.background,
            self.ink.a(if self.theme.contrast { 0.62 } else { 0.18 }),
            RIM,
        );
        if !self.theme.solid {
            let highlight = RIM + edge;
            s.border(
                bounds.inset(highlight),
                RADIUS - highlight,
                WHITE.a(if self.theme.dark { 0.11 } else { 0.72 }),
                RIM,
            );
        }
    }
    pub fn surface(self, s: &mut Scene, r: Rect, radius: f64) {
        s.shadow(BLACK.a(if self.theme.dark { 0.17 } else { 0.075 }), 3., -1.);
        s.fill(r, radius, self.card);
        s.pop();
        s.border(r.inset(0.4), radius - 0.4, self.stroke, 0.8);
    }
    pub fn button(self, s: &mut Scene, r: Rect, hot: bool) {
        let radius = (r.h / 2.).min(21.);
        self.surface(s, r, radius);
        if hot {
            s.fill(r, radius, self.hover);
        }
    }
    pub fn toggle(self, s: &mut Scene, track: Rect, on: bool) {
        let knob = rect(
            track.x + if on { track.w - track.h + 2. } else { 2. },
            track.y + 2.,
            track.h - 4.,
            track.h - 4.,
        );
        s.tile(
            track,
            track.h * 0.5,
            if on { BLUE } else { self.ink.a(0.25) },
            self.divider,
            0.65,
        );
        s.shadow(BLACK.a(0.22), 2., -1.);
        s.oval(knob, WHITE, 0.);
        s.pop();
        if self.theme.contrast {
            s.icon(
                knob.inset(5.),
                if on { "checkmark" } else { "xmark" },
                BLACK,
            );
        }
    }
    pub fn symbol(self, s: &mut Scene, r: Rect, icon: &'static str, color: Color) {
        let color = if self.theme.dark {
            if color == draw::INDIGO {
                Color(0xb7abff, 1.)
            } else if color == draw::TEAL {
                Color(0x66e2cc, 1.)
            } else {
                self.accent
            }
        } else {
            color
        };
        s.oval(r, color.a(if self.theme.dark { 0.16 } else { 0.095 }), 0.);
        s.icon(r.inset(r.w * 0.238), icon, color);
    }
}
