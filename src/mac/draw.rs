use objc2::Message;
// Small, retained display list. Windows can redraw while AppKit is tracking a menu or a drag.
use super::*;
use objc2::runtime::AnyObject;
use std::cell::RefCell;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u32, pub f64);
pub const WHITE: Color = Color(0xffffff, 1.);
pub const BLACK: Color = Color(0, 1.);
pub const BLUE: Color = Color(0x235de3, 1.);
pub const RED: Color = Color(0xd6312d, 1.);
impl Color {
    pub fn a(self, a: f64) -> Self {
        Self(self.0, a)
    }
    pub fn native(self) -> R<NSColor> {
        let c = |shift: u32| ((self.0 >> shift) & 255) as f64 / 255.;
        NSColor::colorWithSRGBRed_green_blue_alpha(c(16), c(8), c(0), self.1)
    }
}
pub const INDIGO: Color = Color(0x7041cf, 1.);
pub const TEAL: Color = Color(0x007761, 1.);
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub contrast: bool,
    pub solid: bool,
    pub scroll: Color,
    pub card: Color,
    pub secondary: Color,
    pub hud: Color,
}
impl Theme {
    pub fn current() -> Self {
        let app = NSApplication::sharedApplication(mt());
        let name = app.effectiveAppearance().name().to_string();
        let contrast = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast();
        Self::new(name.contains("Dark"), contrast, ui::reduce_transparency())
    }
    pub fn new(dark: bool, contrast: bool, reduce_transparency: bool) -> Self {
        let solid = reduce_transparency || contrast;
        let choose = |light, night| if dark { night } else { light };
        Self {
            dark,
            contrast,
            solid,
            scroll: if contrast {
                choose(BLACK, WHITE)
            } else {
                choose(BLACK.a(0.50), WHITE.a(0.57))
            },
            card: if contrast {
                Color(0x0c1730, 1.)
            } else if solid {
                choose(Color(0x364767, 1.), Color(0x1a2848, 1.))
            } else {
                // Text sits on top of both this tint and the native material.
                // Keep a dark tint in light mode too, including inactive panels.
                choose(Color(0x132647, 0.72), Color(0x0d1933, 0.79))
            },
            secondary: WHITE.a(if contrast { 1. } else { 0.98 }),
            hud: Color(0x122447, if solid { 1. } else { 0.89 }),
        }
    }
    pub fn primary(self) -> Color {
        Color(0x214eda, if self.solid { 1. } else { 0.97 })
    }
    pub fn badge(self) -> Color {
        if self.solid {
            self.card
        } else {
            Color(0x0f2042, if self.dark { 0.81 } else { 0.75 })
        }
    }
    pub fn control(self, hover: bool) -> Color {
        if !hover {
            self.card
        } else if self.solid {
            Color(0x193986, 1.)
        } else if self.dark {
            Color(0x153580, 0.86)
        } else {
            Color(0x103787, 0.81)
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    /// Left aligned, preserving the filename suffix when space is tight.
    Filename,
    Center,
    Right,
}
pub enum Paint {
    Box(Rect, f64, Color, Option<(Color, f64)>),
    Glass(Rect, f64, Color, NSGlassEffectViewStyle),
    Gradient(Rect, f64, Color, Color, f64),
    Halo(Point, f64, Color),
    Oval(Rect, Color, f64),
    Path(Vec<Point>, Color, f64),
    Label(Rect, String, f64, f64, Color, Align),
    Annotation(Rect, String, f64, Color),
    Icon(Rect, &'static str, Color),
    Image(Rect, R<NSImage>, f64),
    Pixelated(Rect, R<NSImage>),
    Clip(Rect, f64),
    Shadow(Color, f64, f64),
    Rotate(Point, f64),
    Pop,
}
#[derive(Default)]
pub struct Scene {
    pub ops: Vec<Paint>,
    pub hits: Vec<(Rect, Cmd, String)>,
}
impl Scene {
    pub fn glass(&mut self, r: Rect, radius: f64, tint: Color) {
        self.ops.push(Paint::Glass(
            r,
            radius.min(r.h.min(r.w) / 2.),
            tint,
            NSGlassEffectViewStyle::Regular,
        ));
    }
    pub fn halo(&mut self, center: Point, radius: f64, c: Color) {
        self.ops.push(Paint::Halo(center, radius, c));
    }
    pub fn gradient(&mut self, r: Rect, radius: f64, start: Color, end: Color, angle: f64) {
        self.ops.push(Paint::Gradient(r, radius, start, end, angle));
    }
    pub fn disc(&mut self, r: Rect, icon: &'static str, color: Color) {
        self.shadow(BLACK.a(0.12), 3., -1.);
        self.oval(r, WHITE, 0.);
        self.pop();
        self.icon(r.inset(r.w * 0.218), icon, color);
    }
    pub fn capsule(&mut self, r: Rect, c: Color) {
        self.glass(r, r.h * 0.5, c)
    }
    pub fn fill(&mut self, r: Rect, radius: f64, c: Color) {
        self.ops.push(Paint::Box(r, radius, c, None))
    }
    pub fn tile(&mut self, r: Rect, radius: f64, c: Color, line: Color, w: f64) {
        self.ops.push(Paint::Box(r, radius, c, Some((line, w))))
    }
    pub fn border(&mut self, r: Rect, radius: f64, c: Color, w: f64) {
        self.tile(r, radius, WHITE.a(0.), c, w)
    }
    pub fn oval(&mut self, r: Rect, c: Color, w: f64) {
        self.ops.push(Paint::Oval(r, c, w))
    }
    pub fn line(&mut self, points: &[Point], c: Color, w: f64) {
        self.ops.push(Paint::Path(points.to_vec(), c, w))
    }
    pub fn label(
        &mut self,
        r: Rect,
        s: impl Into<String>,
        size: f64,
        weight: f64,
        c: Color,
        align: Align,
    ) {
        self.ops
            .push(Paint::Label(r, s.into(), size, weight, c, align))
    }
    pub fn text(&mut self, r: Rect, s: impl Into<String>, size: f64, weight: f64, c: Color) {
        self.label(r, s, size, weight, c, Align::Left)
    }
    pub fn center(&mut self, r: Rect, s: impl Into<String>, size: f64, weight: f64, c: Color) {
        self.label(r, s, size, weight, c, Align::Center)
    }
    pub fn right(&mut self, r: Rect, s: impl Into<String>, size: f64, weight: f64, c: Color) {
        self.label(r, s, size, weight, c, Align::Right)
    }
    pub fn icon(&mut self, r: Rect, name: &'static str, c: Color) {
        self.ops.push(Paint::Icon(r, name, c))
    }
    pub fn image(&mut self, r: Rect, im: &NSImage, radius: f64) {
        self.ops.push(Paint::Image(r, im.retain(), radius))
    }
    pub fn clip(&mut self, r: Rect, rad: f64) {
        self.ops.push(Paint::Clip(r, rad))
    }
    pub fn shadow(&mut self, c: Color, blur: f64, dy: f64) {
        self.ops.push(Paint::Shadow(c, blur, dy))
    }
    pub fn pop(&mut self) {
        self.ops.push(Paint::Pop)
    }
    pub fn hit(&mut self, r: Rect, c: Cmd, tip: impl Into<String>) {
        self.hits.push((r, c, tip.into()))
    }
    pub fn at(&self, p: Point) -> Option<Cmd> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, _)| r.contains(p))
            .map(|(_, c, _)| c.clone())
    }
    pub fn tip(&self, p: Point) -> Option<&str> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, _)| r.contains(p))
            .map(|(_, _, s)| s.as_str())
            .filter(|s| !s.is_empty())
    }
    pub fn paint(&self, interface: bool) {
        for obj in &self.ops {
            obj.draw(interface)
        }
    }
}
fn path(r: Rect, d: f64) -> R<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(nr(r), d, d)
}
fn save() {
    NSGraphicsContext::saveGraphicsState_class()
}
fn restore() {
    NSGraphicsContext::restoreGraphicsState_class()
}
pub fn text_width(text: &str, size: f64, weight: f64) -> f64 {
    let font = NSFont::systemFontOfSize_weight(size, weight);
    // Same font and measurement as the label renderer, including font fallback.
    unsafe {
        let attrs = NSDictionary::from_slices(&[NSFontAttributeName], &[&*font as &AnyObject]);
        ns(text).sizeWithAttributes(Some(&attrs)).width.ceil()
    }
}
const MULTILINE: NSStringDrawingOptions =
    NSStringDrawingOptions::UsesLineFragmentOrigin.union(NSStringDrawingOptions::UsesFontLeading);
pub(super) fn label_extent(value: &str, size: f64, width: f64) -> Point {
    let font = NSFont::systemFontOfSize_weight(size, 0.23);
    unsafe {
        let attrs = NSDictionary::from_slices(&[NSFontAttributeName], &[&*font as &AnyObject]);
        let b = ns(value).boundingRectWithSize_options_attributes_context(
            NSSize::new((width - 3.).max(1.), 1_000_000.),
            MULTILINE,
            Some(&attrs),
            None,
        );
        pt(
            (b.size.width.ceil() + 4.).min(width),
            (b.size.height.ceil() + 1.).max(size / 0.74),
        )
    }
}
fn label(r: Rect, s: &str, size: f64, weight: f64, color: Color, a: Align, interface: bool) {
    if r.w <= 0. || r.h <= 0. || s.is_empty() {
        return;
    }
    let font = NSFont::systemFontOfSize_weight(size, weight);
    let c = color.native();
    // AppKit keys below require NSFont and NSColor values respectively.
    let attrs: R<NSDictionary<NSString, AnyObject>> = unsafe {
        NSDictionary::from_slices(
            &[NSFontAttributeName, NSForegroundColorAttributeName],
            &[&*font as &AnyObject, &*c as &AnyObject],
        )
    };
    let white = interface && color.0 == WHITE.0;
    if white {
        save();
        let shadow = NSShadow::new();
        shadow.setShadowColor(Some(&BLACK.a(0.40).native()));
        shadow.setShadowOffset(NSSize::new(0., -0.5));
        shadow.setShadowBlurRadius(1.4);
        shadow.set();
    }
    let mut line = ns(s);
    unsafe {
        let mut sz = line.sizeWithAttributes(Some(&attrs));
        if sz.width > r.w + 0.5 {
            let indices: Vec<_> = s.char_indices().map(|(i, _)| i).collect();
            let truncated = |keep: usize| {
                let tail = if a == Align::Filename { keep / 2 } else { 0 };
                let split = indices
                    .get(indices.len() - tail)
                    .copied()
                    .unwrap_or(s.len());
                ns(&format!("{}…{}", &s[..indices[keep - tail]], &s[split..]))
            };
            let mut lo = 0;
            let mut hi = indices.len();
            while lo + 1 < hi {
                let mid = (lo + hi) / 2;
                let t = truncated(mid);
                if t.sizeWithAttributes(Some(&attrs)).width <= r.w {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            line = truncated(lo);
            sz = line.sizeWithAttributes(Some(&attrs));
        }
        let x = match a {
            Align::Left | Align::Filename => r.x,
            Align::Center => r.center().x - sz.width / 2.,
            Align::Right => r.right() - sz.width,
        };
        line.drawAtPoint_withAttributes(
            np(pt(x.round(), (r.center().y - sz.height * 0.5).round())),
            Some(&attrs),
        );
    }
    if white {
        restore();
    }
}
type IconCache = std::collections::HashMap<(&'static str, u32, u8), R<NSImage>>;
thread_local! {
    static ICONS: RefCell<IconCache> = RefCell::new(Default::default());
}
fn symbol(name: &'static str, c: Color) -> Option<R<NSImage>> {
    ICONS.with(|cache| {
        let key = (name, c.0, (c.1 * 255.) as u8);
        if let Some(i) = cache.borrow().get(&key) {
            return Some(i.clone());
        }
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)?;
        let base = NSImageSymbolConfiguration::configurationWithPointSize_weight(19., 0.27);
        let cfg = base.configurationByApplyingConfiguration(
            &NSImageSymbolConfiguration::configurationWithPaletteColors(
                &NSArray::from_retained_slice(&[c.native()]),
            ),
        );
        let im = image.imageWithSymbolConfiguration(&cfg).unwrap_or(image);
        cache.borrow_mut().insert(key, im.clone());
        Some(im)
    })
}
fn gradient(p: &NSBezierPath, start: Color, end: Color, angle: f64) {
    if let Some(g) = NSGradient::initWithStartingColor_endingColor(
        NSGradient::alloc(),
        &start.native(),
        &end.native(),
    ) {
        g.drawInBezierPath_angle(p, angle);
    }
}
/// A tint, a soft highlight just inside the top edge and two specular rims.
/// The matching NSGlassEffectView supplies the live backdrop under this rim.
fn glass(r: Rect, radius: f64, tint: Color) {
    if r.w < 3. || r.h < 3. {
        return;
    }
    let p = path(r, radius);
    tint.native().setFill();
    p.fill();
    BLACK.a(0.19).native().setStroke();
    p.setLineWidth(0.9);
    p.stroke();
    let edge = (r.h * 0.13).clamp(3., 9.);
    save();
    p.addClip();
    // Faint inset reflection follows the entire curve, not just its straight edges.
    let highlight = path(r.inset(-2.6), radius + 2.6);
    save();
    let glow = NSShadow::new();
    glow.setShadowBlurRadius(4.);
    glow.setShadowOffset(NSSize::new(0., -1.));
    glow.setShadowColor(Some(&WHITE.a(0.38).native()));
    glow.set();
    WHITE.native().setStroke();
    highlight.setLineWidth(4.);
    highlight.stroke();
    restore();
    let top = rect(r.x, r.top() - edge, r.w, edge);
    gradient(&path(top, 0.), WHITE.a(0.), WHITE.a(0.15), 90.);
    let bottom = rect(r.x, r.y, r.w, edge * 0.85);
    gradient(&path(bottom, 0.), WHITE.a(0.088), WHITE.a(0.), 90.);
    restore();
    let inner = r.inset(1.05);
    let ir = (radius - 1.05).max(0.);
    p.appendBezierPathWithRoundedRect_xRadius_yRadius(nr(inner), ir, ir);
    p.setWindingRule(NSWindingRule::EvenOdd);
    if let Some(rim) = NSGradient::initWithColors(
        NSGradient::alloc(),
        &NSArray::from_retained_slice(&[
            WHITE.a(0.62).native(),
            WHITE.a(0.28).native(),
            WHITE.a(0.16).native(),
            WHITE.a(0.28).native(),
            WHITE.a(0.79).native(),
        ]),
    ) {
        rim.drawInBezierPath_angle(&p, 90.);
    }
}
impl Paint {
    fn draw(&self, interface: bool) {
        match self {
            Self::Glass(r, d, c, _) => glass(*r, *d, *c),
            Self::Gradient(r, d, a, b, angle) => gradient(&path(*r, *d), *a, *b, *angle),
            Self::Halo(center, radius, c) => {
                if let Some(g) = NSGradient::initWithStartingColor_endingColor(
                    NSGradient::alloc(),
                    &c.native(),
                    &c.a(0.).native(),
                ) {
                    g.drawFromCenter_radius_toCenter_radius_options(
                        np(*center),
                        0.,
                        np(*center),
                        *radius,
                        NSGradientDrawingOptions::empty(),
                    );
                }
            }
            Self::Box(r, d, c, line) => {
                let p = path(*r, *d);
                if c.1 > 0. {
                    c.native().setFill();
                    p.fill()
                }
                if let Some((l, w)) = line {
                    l.native().setStroke();
                    p.setLineWidth(*w);
                    p.stroke()
                }
            }
            Self::Oval(r, c, w) => {
                let p = NSBezierPath::bezierPathWithOvalInRect(nr(*r));
                if *w > 0. {
                    c.native().setStroke();
                    p.setLineWidth(*w);
                    p.stroke()
                } else {
                    c.native().setFill();
                    p.fill()
                }
            }
            Self::Path(points, c, w) => {
                if let Some(first) = points.first() {
                    let p = NSBezierPath::bezierPath();
                    p.moveToPoint(np(*first));
                    for x in &points[1..] {
                        p.lineToPoint(np(*x))
                    }
                    p.setLineWidth(*w);
                    p.setLineCapStyle(NSLineCapStyle::Round);
                    p.setLineJoinStyle(NSLineJoinStyle::Round);
                    c.native().setStroke();
                    p.stroke()
                }
            }
            Self::Label(r, s, z, w, c, a) => label(*r, s, *z, *w, *c, *a, interface),
            Self::Annotation(r, text, size, color) => {
                let font = NSFont::systemFontOfSize_weight(*size, 0.23);
                let c = color.native();
                save();
                path(*r, 0.).addClip();
                unsafe {
                    let attrs = NSDictionary::from_slices(
                        &[NSFontAttributeName, NSForegroundColorAttributeName],
                        &[&*font as &AnyObject, &*c as &AnyObject],
                    );
                    ns(text).drawWithRect_options_attributes_context(
                        nr(*r),
                        MULTILINE,
                        Some(&attrs),
                        None,
                    );
                }
                restore();
            }
            Self::Icon(r, name, c) => {
                if let Some(i) = symbol(name, *c) {
                    let s = i.size();
                    i.drawInRect(nr(r.fit(pt(s.width, s.height), true)));
                }
            }
            Self::Pixelated(r, im) => {
                save();
                if let Some(ctx) = NSGraphicsContext::currentContext() {
                    ctx.setImageInterpolation(NSImageInterpolation::None)
                }
                im.drawInRect(nr(*r));
                restore();
            }
            Self::Image(r, im, rad) => {
                save();
                if *rad > 0. {
                    path(*r, *rad).addClip()
                }
                im.drawInRect(nr(*r));
                restore()
            }
            Self::Clip(r, rad) => {
                save();
                path(*r, *rad).addClip()
            }
            Self::Shadow(c, blur, dy) => {
                save();
                let s = NSShadow::new();
                s.setShadowBlurRadius(*blur);
                s.setShadowOffset(NSSize::new(0., *dy));
                s.setShadowColor(Some(&c.native()));
                s.set()
            }
            Self::Rotate(p, angle) => {
                save();
                let t = NSAffineTransform::transform();
                t.translateXBy_yBy(p.x, p.y);
                t.rotateByDegrees(*angle);
                t.translateXBy_yBy(-p.x, -p.y);
                t.concat()
            }
            Self::Pop => restore(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test the palette independently of the compositor, including solid white.
    fn luminance(rgb: [f64; 3]) -> f64 {
        let [r, g, b] = rgb.map(|v| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    fn over(color: Color, base: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            let v = ((color.0 >> (16 - 8 * i)) & 255) as f64 / 255.;
            color.1 * v + (1. - color.1) * base[i]
        })
    }
    #[test]
    fn small_white_labels_remain_legible_on_light_material() {
        for dark in [false, true] {
            for (contrast, reduce) in [(false, false), (true, false), (false, true)] {
                let t = Theme::new(dark, contrast, reduce);
                for tint in [t.card, t.control(true), t.badge(), t.hud, t.primary()] {
                    let bg = over(tint, [1.; 3]);
                    let fg = over(t.secondary, bg);
                    let ratio = (luminance(fg) + 0.05) / (luminance(bg) + 0.05);
                    assert!(ratio >= 4.5, "{tint:?} contrast was {ratio}");
                    if contrast || reduce {
                        assert_eq!(tint.1, 1.);
                    }
                }
            }
        }
    }
    #[test]
    fn panel_text_contrasts_with_both_extremes_of_the_backdrop() {
        for dark in [false, true] {
            for (contrast, reduce) in [(false, false), (true, false), (false, true)] {
                let p = crate::mac::panels::Palette::for_panels(
                    Theme::new(dark, contrast, reduce),
                    false,
                );
                for backing in [[0.; 3], [1.; 3]] {
                    let base = over(p.background, backing);
                    let card = over(p.card, base);
                    let hot = over(p.hover, card);
                    let pinned = over(p.pinned, card);
                    for surface in [base, card, hot, pinned, over(p.hover, pinned)] {
                        for label in [p.ink, p.secondary] {
                            let a = luminance(surface);
                            let b = luminance(over(label, surface));
                            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                            assert!(ratio >= 4.5, "panel {surface:?}, text {label:?}: {ratio}");
                        }
                    }
                }
                if reduce || contrast {
                    assert_eq!((p.background.1, p.card.1), (1., 1.));
                }
            }
        }
    }
    #[test]
    fn overlays_use_regular_glass_with_legible_active_controls() {
        let mut scene = Scene::default();
        let t = Theme::new(false, false, false);
        scene.capsule(rect(15., 100., 428., 72.), t.card);
        assert!(matches!(
            scene.ops.as_slice(),
            [Paint::Glass(_, _, _, NSGlassEffectViewStyle::Regular)]
        ));
        for color in [SUN, duck::AMBER] {
            let fill = over(color, [1.; 3]);
            assert!((luminance(fill) + 0.05) / (luminance(over(NAVY, fill)) + 0.05) > 7.0);
        }
        for color in [BLUE, RED, INDIGO, TEAL] {
            let ratio = 1.05 / (luminance(over(color, [1.; 3])) + 0.05);
            assert!(ratio >= 3., "{color:?} symbol on white was {ratio}");
        }
    }
}
