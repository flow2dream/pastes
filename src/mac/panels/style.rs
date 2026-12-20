//! The panels share a single frosted surface, a sky-tinted header and
//! high-contrast typography. Floating tools over media use the same accents.
use super::*;

// All inset paths share the outer clip's arc center.
pub(in crate::mac) const RADIUS: f64 = 26.;
pub(in crate::mac) const RIM: f64 = 1.;

#[derive(Clone, Copy)]
pub(in crate::mac) struct Palette {
    pub theme: Theme,
    pub ink: Color,
    pub secondary: Color,
    pub action: Color,
    pub accent: Color,
    pub gold: Color,
    pub pinned: Color,
    pub mint: Color,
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
        let ink = choose(NAVY, Color(0xf6f9ff, 1.));
        let accent = choose(Color(0x194cce, 1.), Color(0x9dcaff, 1.));
        Self {
            theme: t,
            ink,
            accent,
            pinned: SUN.a(if t.dark { 0.085 } else { 0.135 }),
            gold: choose(Color(0x8b4600, 1.), SUN),
            mint: choose(Color(0x006b5d, 1.), Color(0x65e4cd, 1.)),
            secondary: if t.contrast {
                ink
            } else {
                choose(Color(0x425672, 1.), Color(0xc3d3eb, 1.))
            },
            action: if t.contrast {
                ink
            } else {
                choose(Color(0x586e90, 1.), Color(0xadbfdb, 1.))
            },
            danger: choose(Color(0xb02939, 1.), Color(0xff9f9b, 1.)),
            divider: ink.a(if t.contrast { 0.56 } else { 0.125 }),
            hover: accent.a(if t.dark { 0.135 } else { 0.085 }),
            // Keep the layout readable even before the backdrop is composited.
            background: choose(Color(0xeff5ff, 1.), Color(0x101c34, 1.)).a(if t.solid {
                1.
            } else {
                0.92
            }),
            card: choose(WHITE, Color(0x213252, 1.)).a(if t.solid { 1. } else { 0.89 }),
            stroke: if t.contrast {
                ink.a(0.64)
            } else {
                choose(Color(0xa9c4eb, 0.52), Color(0xb7d4ff, 0.19))
            },
        }
    }
    pub fn base(self, s: &mut Scene, bounds: Rect) {
        let edge = RIM * 0.5;
        s.fill(bounds.inset(edge), RADIUS - edge, self.background);
        if !self.theme.contrast {
            // Clip the sky, sun and bubbles inside the rim. Never draw a
            // full-frame rectangle behind the rounded window, even briefly.
            let top = bounds.top();
            let sky = if self.theme.dark {
                Color(0x254a8c, 0.82)
            } else {
                Color(0xaddcff, 0.86)
            };
            s.clip(bounds.inset(RIM), RADIUS - RIM);
            s.gradient(
                rect(0., top - 146., bounds.w, 146.),
                0.,
                sky.a(0.),
                sky,
                90.,
            );
            let light = if self.theme.dark {
                Color(0x4681ff, 0.40)
            } else {
                Color(0xfff3bf, 1.)
            };
            s.halo(pt(36., top - 29.), 151., light);
            s.pop();
        }
        s.border(
            bounds.inset(edge),
            RADIUS - edge,
            self.ink.a(if self.theme.contrast { 0.65 } else { 0.22 }),
            RIM,
        );
        if !self.theme.solid {
            let highlight = RIM + edge;
            s.border(
                bounds.inset(highlight),
                RADIUS - highlight,
                WHITE.a(if self.theme.dark { 0.15 } else { 0.78 }),
                RIM,
            );
        }
    }
    pub fn masthead(self, s: &mut Scene, bounds: Rect, title: &str) {
        s.duck(rect(17., bounds.top() - 54., 53., 43.), Duck::Head);
        if !self.theme.contrast {
            let soft = if self.theme.dark { 0.23 } else { 0.74 };
            for (x, y, d) in [(182., 16., 8.), (195., 45., 6.), (205., 26., 17.)] {
                let bubble = rect(x, bounds.top() - y - d / 2., d, d);
                s.oval(bubble, WHITE.a(soft * 0.27), 0.);
                s.oval(bubble, WHITE.a(soft), 1.1);
            }
        }
        s.text(
            rect(80., bounds.top() - 55., bounds.w - 246., 44.),
            title,
            22.,
            0.54,
            self.ink,
        );
    }
    pub fn surface(self, s: &mut Scene, r: Rect, radius: f64) {
        s.shadow(NAVY.a(if self.theme.dark { 0.22 } else { 0.075 }), 4., -1.5);
        s.fill(r, radius, self.card);
        s.pop();
        s.border(r.inset(0.4), radius - 0.4, self.stroke, 0.8);
    }
    pub fn button(self, s: &mut Scene, r: Rect, hot: bool) {
        let radius = (r.h / 2.).min(14.);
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
            if on { BLUE } else { self.ink.a(0.28) },
            self.divider,
            0.7,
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
        let color = if color == draw::TEAL {
            self.mint
        } else if color == draw::INDIGO && self.theme.dark {
            Color(0xcbb8ff, 1.)
        } else if color == BLUE {
            self.accent
        } else {
            color
        };
        let shade = if color == self.gold {
            SUN.a(if self.theme.dark { 0.16 } else { 0.40 })
        } else {
            color.a(if self.theme.dark { 0.14 } else { 0.09 })
        };
        s.fill(r, r.w * 0.315, shade);
        s.icon(r.inset(r.w * 0.234), icon, color);
    }
    pub fn keycap(self, s: &mut Scene, frame: Rect, key: &str) {
        let c = if self.theme.dark {
            Color(0x354967, 1.)
        } else {
            Color(0xf3f7ff, 1.)
        };
        s.tile(frame, 7., c, self.stroke, 0.75);
        s.center(frame, key, 12.5, 0.28, self.secondary);
    }
}
