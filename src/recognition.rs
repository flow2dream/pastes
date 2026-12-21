//! Geometry from Vision is normalized, with an origin at the image's lower left.
//! The same boxes are used for picture hit testing, selection and TSV export.
use crate::geometry::*;
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub rect: Rect,
    pub letters: Vec<(usize, Rect)>,
}
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub lines: Vec<Line>,
}
impl Page {
    pub fn new(mut lines: Vec<Line>) -> Self {
        lines.retain(|l| {
            !l.text.is_empty()
                && l.rect.w > 0.
                && l.rect.h > 0.
                && [l.rect.x, l.rect.y, l.rect.w, l.rect.h]
                    .iter()
                    .all(|x| x.is_finite())
        });
        lines.sort_by(|a, b| b.rect.center().y.total_cmp(&a.rect.center().y));
        let mut p = Self { lines };
        for r in p.rows() {
            p.lines[r].sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x))
        }
        p
    }
    fn rows(&self) -> Vec<std::ops::Range<usize>> {
        let mut spans = Vec::new();
        let mut start = 0;
        for (i, line) in self.lines.iter().enumerate().skip(1) {
            let a = self.lines[start].rect;
            let b = line.rect;
            if (a.center().y - b.center().y).abs() > a.h.min(b.h) * 0.55 {
                spans.push(start..i);
                start = i;
            }
        }
        if start < self.lines.len() {
            spans.push(start..self.lines.len())
        }
        spans
    }
    pub fn plain(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// Coordinate clustering, deliberately no inferred formulas or hidden data.
    pub fn tsv(&self) -> String {
        let rows = self.rows();
        let mut anchors = Vec::<f64>::new();
        for range in rows.iter().filter(|r| r.len() > 1) {
            for cell in &self.lines[range.clone()] {
                if anchors.iter().all(|x| (*x - cell.rect.x).abs() > 0.037) && anchors.len() < 64 {
                    anchors.push(cell.rect.x)
                }
            }
        }
        anchors.sort_by(f64::total_cmp);
        let mut out = Vec::new();
        for row in rows {
            let mut values = Vec::<String>::new();
            for line in &self.lines[row] {
                let x = line.rect.x;
                let best = anchors
                    .iter()
                    .position(|v| (x - v).abs() <= 0.037)
                    .unwrap_or(values.len());
                while values.len() < best {
                    values.push(String::new())
                }
                if anchors.is_empty() {
                    values.extend(
                        line.text
                            .split("  ")
                            .filter(|s| !s.is_empty())
                            .map(|s| s.trim().to_owned()),
                    )
                } else {
                    values.push(line.text.replace(['\r', '\n'], " "))
                }
            }
            while values.len() < anchors.len() {
                values.push(String::new())
            }
            out.push(values.join("\t"));
        }
        out.join("\n")
    }
    pub fn selection(&self, a: Point, b: Point) -> (Vec<Rect>, String) {
        let click = a.distance(b) < 0.009;
        let area = Rect::between(a, b).inset(-0.002);
        let mut result = Vec::new();
        let mut boxes = Vec::new();
        let overlap = |r: Rect| {
            let c = area.clip(r);
            c.w > 0. && c.h > 0.
        };
        for l in &self.lines {
            if !overlap(l.rect) {
                continue;
            }
            if click || l.letters.is_empty() {
                boxes.push(l.rect);
                result.push(l.text.clone());
                continue;
            }
            let Some(first) = l.letters.iter().position(|v| overlap(v.1)) else {
                continue;
            };
            let last = l
                .letters
                .iter()
                .rposition(|v| overlap(v.1))
                .unwrap_or(first);
            let end = l.letters.get(last + 1).map_or(l.text.len(), |v| v.0);
            if let Some(s) = l.text.get(l.letters[first].0..end) {
                result.push(s.to_owned());
                boxes.extend(l.letters[first..=last].iter().map(|v| v.1));
            }
        }
        (boxes, result.join("\n"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn line(text: &str, x: f64, y: f64) -> Line {
        Line {
            text: text.into(),
            rect: rect(x, y, 0.15, 0.05),
            letters: vec![],
        }
    }
    #[test]
    fn rows_and_empty_cells() {
        let p = Page::new(vec![
            line("小计", 0.6, 0.8),
            line("名称", 0.1, 0.801),
            line("32", 0.61, 0.62),
        ]);
        assert_eq!(p.tsv(), "名称\t小计\n\t32");
        assert_eq!(p.selection(pt(0.66, 0.64), pt(0.66, 0.64)).1, "32")
    }
    #[test]
    fn unicode_drag() {
        let mut l = line("中A文", 0.1, 0.2);
        l.letters = vec![
            (0, rect(0.1, 0.2, 0.05, 0.05)),
            (3, rect(0.15, 0.2, 0.05, 0.05)),
            (4, rect(0.2, 0.2, 0.05, 0.05)),
        ];
        let p = Page::new(vec![l]);
        assert_eq!(p.selection(pt(0.225, 0.22), pt(0.158, 0.21)).1, "A文");
        assert_eq!(p.selection(pt(0.1, 0.22), pt(0.1, 0.22)).1, "中A文")
    }
}
