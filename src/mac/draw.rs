use objc2::Message;
// Small, retained display list. Windows can redraw while AppKit is tracking a menu or a drag.
use super::*;
use objc2::runtime::AnyObject;
use std::cell::RefCell;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u32, pub f64);
pub const WHITE: Color = Color(0xffffff, 1.);
pub const BLACK: Color = Color(0, 1.);
pub const BLUE: Color = Color(0x087ffa, 1.);
pub const GOLD: Color = Color(0xffad24, 1.);
pub const RED: Color = Color(0xff4941, 1.);
impl Color {
    pub fn a(self, a: f64) -> Self {
        Self(self.0, a)
    }
    pub fn native(self) -> R<NSColor> {
        let c = |shift: u32| ((self.0 >> shift) & 255) as f64 / 255.;
        NSColor::colorWithSRGBRed_green_blue_alpha(c(16), c(8), c(0), self.1)
    }
}
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub ink: Color,
    pub sub: Color,
    pub bg: Color,
    pub card: Color,
    pub line: Color,
    pub accent: Color,
}
impl Theme {
    pub fn current() -> Self {
        let app = NSApplication::sharedApplication(mt());
        let name = app.effectiveAppearance().name().to_string();
        Self::new(name.contains("Dark"))
    }
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                ink: Color(0xf6f7fc, 1.),
                sub: Color(0xc2c8da, 0.88),
                bg: Color(0x1b1e2f, 0.63),
                card: WHITE.a(0.073),
                line: WHITE.a(0.23),
                accent: Color(0x64beff, 1.),
            }
        } else {
            Self {
                dark,
                ink: Color(0x192333, 1.),
                sub: Color(0x42536b, 0.89),
                bg: Color(0xf4f7ff, 0.55),
                card: WHITE.a(0.47),
                line: BLACK.a(0.12),
                accent: Color(0x0065cc, 1.),
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}
pub enum Paint {
    Box(Rect, f64, Color, Option<(Color, f64)>),
    Oval(Rect, Color, f64),
    Path(Vec<Point>, Color, f64),
    Label(Rect, String, f64, f64, Color, Align),
    Icon(Rect, &'static str, Color),
    Image(Rect, R<NSImage>, f64),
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
    pub fn paint(&self) {
        for obj in &self.ops {
            obj.draw()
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
fn label(r: Rect, s: &str, size: f64, weight: f64, color: Color, a: Align) {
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
    let mut line = ns(s);
    unsafe {
        let mut sz = line.sizeWithAttributes(Some(&attrs));
        if sz.width > r.w + 0.5 {
            let indices: Vec<_> = s.char_indices().map(|(i, _)| i).collect();
            let mut lo = 0;
            let mut hi = indices.len();
            while lo + 1 < hi {
                let mid = (lo + hi) / 2;
                let t = ns(&format!("{}…", &s[..indices[mid]]));
                if t.sizeWithAttributes(Some(&attrs)).width <= r.w {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            line = ns(&format!("{}…", &s[..indices[lo]]));
            sz = line.sizeWithAttributes(Some(&attrs));
        }
        let x = match a {
            Align::Left => r.x,
            Align::Center => r.center().x - sz.width / 2.,
            Align::Right => r.right() - sz.width,
        };
        line.drawAtPoint_withAttributes(
            np(pt(x.round(), (r.center().y - sz.height * 0.5).round())),
            Some(&attrs),
        );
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
        let cfg = NSImageSymbolConfiguration::configurationWithHierarchicalColor(&c.native());
        let im = image.imageWithSymbolConfiguration(&cfg).unwrap_or(image);
        cache.borrow_mut().insert(key, im.clone());
        Some(im)
    })
}
impl Paint {
    fn draw(&self) {
        match self {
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
            Self::Label(r, s, z, w, c, a) => label(*r, s, *z, *w, *c, *a),
            Self::Icon(r, name, c) => {
                if let Some(i) = symbol(name, *c) {
                    let s = i.size();
                    i.drawInRect(nr(r.fit(pt(s.width, s.height), true)));
                }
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
