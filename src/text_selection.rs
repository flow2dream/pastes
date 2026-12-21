//! Hit-test text on its original image. View points work for a small crop and
//! a Retina display alike. Store byte offsets so a drag never splits UTF-8.
use crate::{geometry::*, recognition::Page};
const UNIT: Rect = rect(0., 0., 1., 1.);
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Selection {
    pub text: String,
    pub boxes: Vec<Rect>,
}
impl Selection {
    pub fn active(&self) -> bool {
        !self.text.is_empty()
    }
}
#[derive(Clone, Debug)]
struct Row {
    bounds: Rect,
    text: String,
    glyphs: Vec<(usize, Rect)>,
}
#[derive(Clone, Default, Debug)]
pub struct TextMap {
    rows: Vec<Row>,
}
fn distance(r: Rect, p: Point) -> f64 {
    let dx = (r.x - p.x).max(p.x - r.right()).max(0.);
    let dy = (r.y - p.y).max(p.y - r.top()).max(0.);
    (dy * 2.).hypot(dx)
}
fn overlaps(a: Rect, b: Rect) -> bool {
    a.right() >= b.x && a.x <= b.right() && a.top() >= b.y && a.y <= b.top()
}
impl Row {
    fn build(text: &str, bounds: Rect, letters: &[(usize, Rect)], area: Rect) -> Self {
        let mut glyphs = Vec::new();
        let mut start = 0;
        let mut left = bounds.x;
        for &(byte, unit) in letters {
            if byte < start || byte >= text.len() || !text.is_char_boundary(byte) {
                continue;
            }
            let r = UNIT.map_rect(unit, area).clip(bounds);
            if r.w <= 0. || r.h <= 0. || !r.w.is_finite() || !r.h.is_finite() {
                continue;
            }
            Self::gap(
                &mut glyphs,
                text,
                start,
                byte,
                rect(left, bounds.y, (r.x - left).max(0.), bounds.h),
            );
            glyphs.push((byte, rect(r.x, bounds.y, r.w, bounds.h)));
            start = byte + text[byte..].chars().next().unwrap().len_utf8();
            left = r.right();
        }
        Self::gap(
            &mut glyphs,
            text,
            start,
            text.len(),
            rect(left, bounds.y, (bounds.right() - left).max(0.), bounds.h),
        );
        Self {
            bounds,
            text: text.into(),
            glyphs,
        }
    }
    // Some Vision observations have only word boundaries. Interpolate gaps
    // between known positions, including when only a line box is available.
    fn gap(out: &mut Vec<(usize, Rect)>, text: &str, start: usize, end: usize, span: Rect) {
        if start >= end {
            return;
        }
        let s = &text[start..end];
        let step = span.w / s.chars().count() as f64;
        for (i, (offset, _)) in s.char_indices().enumerate() {
            out.push((
                start + offset,
                rect(span.x + i as f64 * step, span.y, step, span.h),
            ))
        }
    }
    fn nearest(&self, p: Point) -> usize {
        self.glyphs
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| distance(a.1, p).total_cmp(&distance(b.1, p)))
            .map_or(0, |(i, _)| i)
    }
    fn append(&self, out: &mut Selection, from: usize, to: usize) {
        if from >= to || to > self.glyphs.len() {
            return;
        }
        let first = self.glyphs[from].0;
        let end = self.glyphs.get(to).map_or(self.text.len(), |v| v.0);
        let selected = &self.text[first..end];
        if selected.is_empty() {
            return;
        }
        let bounds = if from == 0 && to == self.glyphs.len() {
            self.bounds
        } else {
            let mut lo = self.bounds.right();
            let mut hi = self.bounds.x;
            for &(_, r) in &self.glyphs[from..to] {
                lo = lo.min(r.x);
                hi = hi.max(r.right())
            }
            rect(lo, self.bounds.y, (hi - lo).max(1.), self.bounds.h)
        };
        if let Some(prev) = out.boxes.last() {
            let same = (prev.center().y - bounds.center().y).abs() < prev.h.min(bounds.h) * 0.55;
            out.text.push(if same { '\t' } else { '\n' });
        }
        out.boxes.push(bounds);
        out.text.push_str(selected);
    }
}
impl TextMap {
    pub fn from_page(page: &Page, area: Rect) -> Self {
        let rows = page
            .lines
            .iter()
            .filter_map(|l| {
                let r = UNIT.map_rect(l.rect, area).clip(area);
                (r.w > 0. && r.h > 0. && !l.text.is_empty())
                    .then(|| Row::build(&l.text, r, &l.letters, area))
            })
            .collect();
        Self { rows }
    }
    pub fn bounds(&self) -> impl Iterator<Item = Rect> + '_ {
        self.rows.iter().map(|row| row.bounds)
    }
    fn line(&self, p: Point, strict: bool) -> Option<usize> {
        // Prefer the line under the pointer even beyond the last character.
        let rank = |r: Rect| if p.y >= r.y && p.y <= r.top() { 0. } else { 1. };
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !strict || r.bounds.inset(-3.).contains(p))
            .min_by(|(_, a), (_, b)| {
                let key = |r: Rect| rank(r) * 100_000. + distance(r, p);
                key(a.bounds).total_cmp(&key(b.bounds))
            })
            .map(|(n, _)| n)
    }
    pub fn hover(&self, p: Point) -> Option<Rect> {
        self.line(p, true).map(|n| self.rows[n].bounds)
    }
    pub fn all(&self) -> Selection {
        let mut output = Selection::default();
        for r in &self.rows {
            r.append(&mut output, 0, r.glyphs.len())
        }
        output
    }
    pub fn select(&self, a: Point, b: Point, rectangle: bool) -> Selection {
        let mut out = Selection::default();
        let start = self.line(a, true);
        if a.distance(b) < 2.5 {
            if let Some(n) = start {
                let line = &self.rows[n];
                line.append(&mut out, 0, line.glyphs.len());
            }
            return out;
        }
        let Some(start) = start.filter(|_| !rectangle) else {
            let area = Rect::between(a, b).inset(-0.45);
            for row in self.rows.iter().filter(|r| overlaps(r.bounds, area)) {
                let Some(first) = row.glyphs.iter().position(|(_, r)| overlaps(*r, area)) else {
                    continue;
                };
                let last = row
                    .glyphs
                    .iter()
                    .rposition(|(_, r)| overlaps(*r, area))
                    .unwrap_or(first);
                row.append(&mut out, first, last + 1)
            }
            return out;
        };
        let finish = self.line(b, false).unwrap_or(start);
        let mut from = (start, self.rows[start].nearest(a));
        let mut to = (finish, self.rows[finish].nearest(b));
        if from > to {
            std::mem::swap(&mut from, &mut to)
        }
        for i in from.0..=to.0 {
            let line = &self.rows[i];
            let lo = if i == from.0 { from.1 } else { 0 };
            let hi = if i == to.0 {
                to.1 + 1
            } else {
                line.glyphs.len()
            };
            line.append(&mut out, lo, hi);
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::recognition::Line;
    fn page() -> Page {
        Page::new(
            [("春夏秋冬", 0.72), ("ab😀d", 0.5), ("甲乙丙丁", 0.28)]
                .into_iter()
                .map(|(s, y)| Line {
                    text: s.into(),
                    rect: rect(0.1, y, 0.4, 0.1),
                    letters: vec![],
                })
                .collect(),
        )
    }
    #[test]
    fn reverse_and_wrapped_drag() {
        let map = TextMap::from_page(&page(), rect(22., 10., 1000., 500.));
        let a = pt(270., 395.);
        let b = pt(370., 169.);
        let s = map.select(a, b, false);
        assert_eq!(s.text, "夏秋冬\nab😀d\n甲乙丙");
        assert_eq!(s.boxes.len(), 3);
        assert_eq!(s, map.select(b, a, false));
        assert_eq!(map.select(a, b, true).text, "夏秋\nb😀\n乙丙");
        assert_eq!(map.select(a, a, false).text, "春夏秋冬");
        assert_eq!(
            map.select(pt(5., 5.), pt(6., 5.), false),
            Selection::default()
        );
    }
    #[test]
    fn normalized_coordinates_with_partial_boxes() {
        let mut p = page();
        p.lines[1].letters = vec![
            (0, rect(0.1, 0.50, 0.08, 0.09)),
            (6, rect(0.4, 0.5, 0.10, 0.10)),
        ];
        for scale in [1., 2.] {
            let m = TextMap::from_page(&p, rect(40., 80., 400. * scale, 200. * scale));
            let at = |x| pt(40. + 400. * scale * x, 80. + 110. * scale);
            assert_eq!(m.select(at(0.21), at(0.32), false).text, "b😀");
            assert_eq!(m.select(at(0.35), at(0.42), false).text, "😀d");
            assert_eq!(m.all().text, "春夏秋冬\nab😀d\n甲乙丙丁");
        }
    }
    #[test]
    fn empty_and_column_selection() {
        let m = TextMap::default();
        assert!(m.select(pt(1., 1.), pt(40., 30.), false).text.is_empty());
        let mut p = page();
        p.lines.push(Line {
            text: "100".into(),
            rect: rect(0.65, 0.28, 0.15, 0.1),
            letters: vec![],
        });
        let map = TextMap::from_page(&p, rect(0., 0., 500., 500.));
        assert!(map.all().text.ends_with("甲乙丙丁\t100"));
        assert_eq!(
            map.select(pt(300., 111.), pt(430., 200.), false).text,
            "100"
        );
    }
}
