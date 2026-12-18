//! All internal view and image coordinates are in a bottom-left coordinate system.
//! Convert to top-left pixel rows only at the cropping boundary.
use std::ops::{Add, Sub};
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}
impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        pt(self.x + b.x, self.y + b.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        pt(self.x - b.x, self.y - b.y)
    }
}
impl Point {
    pub fn distance(self, p: Self) -> f64 {
        (self.x - p.x).hypot(self.y - p.y)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub const fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn between(a: Point, b: Point) -> Self {
        rect(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub fn center(self) -> Point {
        pt(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn origin(self) -> Point {
        pt(self.x, self.y)
    }
    pub fn size(self) -> Point {
        pt(self.w, self.h)
    }
    pub fn top(self) -> f64 {
        self.y + self.h
    }
    pub fn right(self) -> f64 {
        self.x + self.w
    }
    pub fn contains(self, p: Point) -> bool {
        self.x <= p.x && p.x <= self.right() && self.y <= p.y && p.y <= self.top()
    }
    pub fn inset(self, d: f64) -> Self {
        rect(
            self.x + d,
            self.y + d,
            (self.w - 2. * d).max(0.),
            (self.h - 2. * d).max(0.),
        )
    }
    pub fn shift(self, p: Point) -> Self {
        rect(self.x + p.x, self.y + p.y, self.w, self.h)
    }
    pub fn at(self, center: Point) -> Self {
        rect(
            center.x - self.w / 2.,
            center.y - self.h / 2.,
            self.w,
            self.h,
        )
    }
    pub fn fit(self, image: Point, upscale: bool) -> Self {
        if image.x <= 0. || image.y <= 0. {
            return self;
        }
        let scale =
            (self.w / image.x)
                .min(self.h / image.y)
                .min(if upscale { f64::MAX } else { 1. });
        rect(0., 0., image.x * scale, image.y * scale).at(self.center())
    }
    pub fn clip(self, outer: Self) -> Self {
        let x = self.x.max(outer.x);
        let y = self.y.max(outer.y);
        rect(
            x,
            y,
            (self.right().min(outer.right()) - x).max(0.),
            (self.top().min(outer.top()) - y).max(0.),
        )
    }
    pub fn inside(self, outer: Self) -> Self {
        rect(
            self.x.clamp(outer.x, (outer.right() - self.w).max(outer.x)),
            self.y.clamp(outer.y, (outer.top() - self.h).max(outer.y)),
            self.w.min(outer.w),
            self.h.min(outer.h),
        )
    }
    pub fn map(self, p: Point, to: Self) -> Point {
        pt(
            to.x + (p.x - self.x) / self.w.max(0.001) * to.w,
            to.y + (p.y - self.y) / self.h.max(0.001) * to.h,
        )
    }
    pub fn map_rect(self, r: Self, to: Self) -> Self {
        Rect::between(
            self.map(r.origin(), to),
            self.map(pt(r.right(), r.top()), to),
        )
    }
    pub fn handles(self) -> [Point; 8] {
        let mid = self.center();
        let a = self.x;
        let b = self.y;
        let c = self.right();
        let d = self.top();
        [
            pt(a, b),
            pt(mid.x, b),
            pt(c, b),
            pt(c, mid.y),
            pt(c, d),
            pt(mid.x, d),
            pt(a, d),
            pt(a, mid.y),
        ]
    }
    pub fn handle(self, p: Point, radius: f64) -> Option<usize> {
        self.handles().iter().position(|q| p.distance(*q) <= radius)
    }
    pub fn resize(self, i: usize, p: Point) -> Self {
        let other = self.handles()[(i + 4) % 8];
        let mut r = Self::between(p, other);
        match i {
            1 | 5 => {
                r.x = self.x;
                r.w = self.w
            }
            3 | 7 => {
                r.y = self.y;
                r.h = self.h
            }
            _ => {}
        }
        r
    }
    pub fn integral(self) -> Self {
        Self::between(
            pt(self.x.floor(), self.y.floor()),
            pt(self.right().ceil(), self.top().ceil()),
        )
    }
}
pub fn crop(selection: Rect, screen: Rect, px: Point) -> Option<Rect> {
    let s = selection.clip(screen);
    if s.w < 3. || s.h < 3. || screen.w <= 0. || screen.h <= 0. || px.x <= 0. || px.y <= 0. {
        return None;
    }
    let bounds = rect(0., 0., px.x, px.y);
    let r = screen.map_rect(s, bounds);
    Some(rect(r.x, px.y - r.top(), r.w, r.h).integral().clip(bounds))
}

/// Shelf geometry adapted from Tendedero and Pastes. See THIRD_PARTY_NOTICES.md.
#[derive(Clone, Copy, Debug)]
pub struct ShelfLayout {
    pub width: f64,
    pub count: usize,
    pub adaptive: bool,
    pub scroll: f64,
}
impl ShelfLayout {
    pub fn capacity(width: f64) -> usize {
        ((width - 200.).max(0.) / 174.).floor() as usize + 1
    }
    pub fn overflow(self) -> f64 {
        (self.count.saturating_sub(1) as f64 * 174. + 200. - self.width).max(0.)
    }
    pub fn center_x(self, index: usize) -> f64 {
        let n = self.count.saturating_sub(1) as f64;
        let gap = if self.adaptive && self.count > 1 && self.count == Self::capacity(self.width) {
            (self.width - 200.) / n
        } else {
            174.
        };
        let start = if self.overflow() > 0. {
            self.width - 100. - n * gap
        } else {
            (self.width - n * gap) / 2.
        };
        start + index as f64 * gap + self.scroll.clamp(0., self.overflow())
    }
    pub fn rope(self, x: f64) -> f64 {
        let t = x / self.width.max(1.);
        10. + 4. * (self.width * 0.018).min(30.) * t * (1. - t)
    }
    pub fn card(self, i: usize, height: f64, size: Point) -> Rect {
        let x = self.center_x(i);
        let y = height - self.rope(x) - 5.;
        let mut r = rect(x - 68., 0., 136., 104.).fit(size, true);
        r.y = y - r.h;
        r
    }
}
pub fn preview_rect(image: Point, anchor: Rect, screen: Rect) -> Option<Rect> {
    if image.x <= 0. || image.y <= 0. {
        return None;
    }
    let above = anchor.y - screen.y - 28.;
    if above < 36. {
        return None;
    }
    let mut r = rect(
        0.,
        0.,
        (screen.w * 0.56).min(740.),
        above.min(screen.h * 0.6).min(560.),
    )
    .fit(image, false);
    r.x = anchor.center().x - r.w / 2.;
    r.y = anchor.y - r.h - 12.;
    Some(r.inside(screen.inset(12.)))
}
#[derive(Clone, Copy, Debug)]
pub struct Zoom {
    pub reference: Point,
    pub scale: f64,
    pub precise: Rect,
    last: Rect,
}
impl Zoom {
    pub fn new(image: Rect) -> Self {
        Self {
            reference: image.size(),
            scale: 1.,
            precise: image,
            last: image,
        }
    }
    pub fn minimum(&self) -> f64 {
        (24. / self.reference.x.max(1.))
            .max(24. / self.reference.y.max(1.))
            .clamp(0.1, 4.)
    }
    pub fn changed(&mut self, actual: Rect, delta: f64, anchor: Point) -> Rect {
        if !delta.is_finite() || delta <= -1. || delta == 0. {
            return actual;
        }
        if actual != self.last {
            self.rebase(actual)
        }
        let old = self.precise;
        let scale = (self.scale * (1. + delta)).clamp(self.minimum(), 4.);
        let x = (anchor.x - old.x) / old.w.max(1.);
        let y = (anchor.y - old.y) / old.h.max(1.);
        let w = self.reference.x * scale;
        let h = self.reference.y * scale;
        self.scale = scale;
        self.precise = rect(anchor.x - x * w, anchor.y - y * h, w, h);
        self.precise
    }
    pub fn commit(&mut self, actual: Rect) {
        self.last = actual;
        if (actual.w - self.precise.w).abs() > 1. || (actual.h - self.precise.h).abs() > 1. {
            self.rebase(actual)
        }
    }
    pub fn rebase(&mut self, r: Rect) {
        self.last = r;
        self.precise = r;
        self.scale = (r.w / self.reference.x.max(1.)).min(r.h / self.reference.y.max(1.))
    }
}
/// Accessibility uses top-left coordinates relative to the primary display.
/// Reject unrelated UI rectangles and stale coordinates on removed screens.
pub fn image_origin(
    position: Point,
    size: Point,
    primary_height: f64,
    image: Point,
    displays: &[Rect],
) -> Option<Rect> {
    if ![
        position.x,
        position.y,
        size.x,
        size.y,
        primary_height,
        image.x,
        image.y,
    ]
    .iter()
    .all(|n| n.is_finite())
        || size.x < 16.
        || size.y < 16.
        || image.x <= 0.
        || image.y <= 0.
    {
        return None;
    }
    if ((size.x / size.y) / (image.x / image.y)).ln().abs() >= 0.12 {
        return None;
    }
    let r = rect(
        position.x,
        primary_height - position.y - size.y,
        size.x,
        size.y,
    );
    displays
        .iter()
        .any(|&screen| {
            let intersection = screen.clip(r);
            intersection.w > 0. && intersection.h > 0.
        })
        .then_some(r)
}
/// Hit testing for a mostly transparent shelf panel. The row and the menu
/// bar can keep it open without intercepting clicks meant for other apps.
#[derive(Default, Debug)]
pub struct ShelfRegion {
    bounds: Rect,
    row: Rect,
    photos: Vec<Rect>,
    controls: Vec<Rect>,
    overflow: bool,
}
impl ShelfRegion {
    pub fn new(
        bounds: Rect,
        targets: impl IntoIterator<Item = (Rect, bool)>,
        top: f64,
        overflow: bool,
    ) -> Self {
        let mut photos = Vec::new();
        let mut controls = Vec::new();
        for (target, media) in targets {
            let r = target.clip(bounds);
            if r.w > 0. && r.h > 0. {
                if media {
                    photos.push(r)
                } else {
                    controls.push(r)
                }
            }
        }
        let low = photos
            .iter()
            .map(|r| r.y)
            .min_by(f64::total_cmp)
            .or_else(|| {
                controls
                    .iter()
                    .max_by(|a, b| a.top().total_cmp(&b.top()))
                    .map(|r| r.y)
            })
            .unwrap_or(bounds.top());
        let y = (low - 6.).max(bounds.y);
        let row = rect(bounds.x, y, bounds.w, (top.max(bounds.top()) - y).max(0.));
        Self {
            bounds,
            row,
            photos,
            controls,
            overflow,
        }
    }
    fn control(&self, p: Point) -> bool {
        self.bounds.contains(p) && self.controls.iter().any(|c| c.inset(-6.).contains(p))
    }
    pub fn keeps_open(&self, p: Point) -> bool {
        self.row.contains(p) || self.control(p)
    }
    pub fn receives(&self, p: Point) -> bool {
        self.bounds.contains(p)
            && (self.control(p)
                || self.photos.iter().any(|r| r.inset(-8.).contains(p))
                || self.overflow && self.row.contains(p))
    }
}
