//! Non-destructive annotation model. Geometry stays in source pixels; undo
//! checkpoints represent complete user operations, not individual mouse samples.
use crate::geometry::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Rectangle,
    Ellipse,
    Arrow,
    Pen,
    Text,
    Cover,
    Highlight,
    Number,
    Mosaic,
    Eraser,
}
pub const TOOLS: [Tool; 11] = [
    Tool::Select,
    Tool::Rectangle,
    Tool::Ellipse,
    Tool::Arrow,
    Tool::Pen,
    Tool::Text,
    Tool::Cover,
    Tool::Highlight,
    Tool::Number,
    Tool::Mosaic,
    Tool::Eraser,
];
pub const COLORS: [u32; 8] = [
    0xff3b30, 0xff9600, 0xffd60a, 0x30d158, 0x0080ff, 0xaa43ee, 0x111111, 0xffffff,
];
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    pub start: Point,
    pub end: Point,
    pub path: Vec<Point>,
    pub color: usize,
    pub width: f64,
    pub text: String,
    pub font_size: f64,
}
impl Mark {
    pub fn bounds(&self) -> Rect {
        let mut r = Rect::between(self.start, self.end);
        for p in &self.path {
            let a = pt(r.x.min(p.x), r.y.min(p.y));
            let b = pt(r.right().max(p.x), r.top().max(p.y));
            r = Rect::between(a, b)
        }
        r
    }
    pub fn shift(&mut self, d: Point) {
        self.start = self.start + d;
        self.end = self.end + d;
        for p in &mut self.path {
            *p = *p + d
        }
    }
    pub fn resize(&mut self, to: Rect) {
        let old = self.bounds();
        self.start = old.map(self.start, to);
        self.end = old.map(self.end, to);
        for p in &mut self.path {
            *p = old.map(*p, to)
        }
    }
    pub fn hit(&self, p: Point, tol: f64) -> bool {
        if !self.bounds().inset(-tol).contains(p) {
            return false;
        }
        let near = |a: Point, b: Point| {
            let d = b - a;
            let x = p - a;
            let t = ((x.x * d.x + x.y * d.y) / (d.x * d.x + d.y * d.y).max(0.001)).clamp(0., 1.);
            p.distance(a + pt(d.x * t, d.y * t)) <= tol + self.width / 2.
        };
        match self.tool {
            Tool::Arrow => near(self.start, self.end),
            Tool::Pen => self.path.windows(2).any(|p| near(p[0], p[1])),
            _ => true,
        }
    }
}
#[derive(Clone, Debug)]
enum Gesture {
    Draw,
    Move,
    Resize(usize),
    Style,
}
#[derive(Clone, Debug)]
struct Pending {
    gesture: Gesture,
    origin: Point,
    previous: Vec<Mark>,
}
#[derive(Clone, Debug)]
pub struct Document {
    pub marks: Vec<Mark>,
    pub selected: Option<usize>,
    pub tool: Tool,
    pub color: usize,
    pub width: f64,
    undo: Vec<Vec<Mark>>,
    redo: Vec<Vec<Mark>>,
    pending: Option<Pending>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            marks: vec![],
            selected: None,
            tool: Tool::Select,
            color: 0,
            width: 4.,
            undo: vec![],
            redo: vec![],
            pending: None,
        }
    }
}
impl Document {
    fn checkpoint(&mut self, old: Vec<Mark>) {
        if old == self.marks {
            return;
        }
        self.undo.push(old);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        self.cancel();
        if let Some(last) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.marks, last));
            self.selected = None
        }
    }
    pub fn redo(&mut self) {
        self.cancel();
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.marks, next));
            self.selected = None
        }
    }
    pub fn delete(&mut self) {
        self.finish();
        if let Some(i) = self.selected.take()
            && i < self.marks.len()
        {
            let old = self.marks.clone();
            self.marks.remove(i);
            self.checkpoint(old)
        }
    }
    pub fn begin_style(&mut self) {
        self.finish();
        self.pending = Some(Pending {
            gesture: Gesture::Style,
            origin: Point::default(),
            previous: self.marks.clone(),
        })
    }
    pub fn set_style(&mut self, color: usize, width: f64) {
        if !width.is_finite() {
            return;
        }
        self.color = color.min(COLORS.len() - 1);
        self.width = width.clamp(1., 40.);
        if self.tool == Tool::Select
            && let Some(i) = self.selected
            && i < self.marks.len()
        {
            let grouped = self
                .pending
                .as_ref()
                .is_some_and(|p| matches!(p.gesture, Gesture::Style));
            let old = (!grouped).then(|| self.marks.clone());
            self.marks[i].color = self.color;
            self.marks[i].width = self.width;
            if let Some(old) = old {
                self.checkpoint(old)
            }
        }
    }
    pub fn add_text(&mut self, origin: Point, text: String, height: f64) {
        if text.trim().is_empty() {
            return;
        }
        let units: f64 = text
            .chars()
            .map(|c| if c.is_ascii() { 0.62 } else { 1.1 })
            .sum();
        let bounds = rect(origin.x, origin.y, (units * height).max(height), height);
        self.commit_text(None, bounds, text, self.color);
    }
    /// The UI owns the draft. Only a confirmed text operation changes the
    /// document, and changing both the string and its style is one undo step.
    pub fn commit_text(&mut self, index: Option<usize>, bounds: Rect, text: String, color: usize) {
        self.commit_label(index, bounds, text, color, bounds.h * 0.74)
    }
    pub fn commit_label(
        &mut self,
        index: Option<usize>,
        bounds: Rect,
        text: String,
        color: usize,
        font_size: f64,
    ) {
        if text.trim().is_empty()
            || !font_size.is_finite()
            || font_size <= 0.
            || color >= COLORS.len()
            || bounds.w <= 0.
            || bounds.h <= 0.
            || ![bounds.x, bounds.y, bounds.w, bounds.h]
                .into_iter()
                .all(f64::is_finite)
            || index.is_some_and(|i| self.marks.get(i).is_none_or(|m| m.tool != Tool::Text))
        {
            return;
        }
        self.finish();
        let old = self.marks.clone();
        let mark = Mark {
            tool: Tool::Text,
            start: bounds.origin(),
            end: pt(bounds.right(), bounds.top()),
            path: vec![],
            color,
            width: index.map_or(self.width, |i| self.marks[i].width),
            text,
            font_size,
        };
        if let Some(i) = index {
            self.marks[i] = mark;
        } else {
            self.marks.push(mark);
        }
        self.selected = index.or(Some(self.marks.len() - 1));
        self.color = color;
        self.checkpoint(old)
    }
    pub fn handle_at(&self, p: Point, tol: f64) -> Option<usize> {
        self.selected
            .and_then(|i| self.marks.get(i))?
            .bounds()
            .handle(p, tol)
    }
    pub fn hit(&self, p: Point, tol: f64) -> Option<usize> {
        self.marks.iter().rposition(|m| m.hit(p, tol))
    }
    pub fn begin(&mut self, p: Point, tol: f64) -> bool {
        self.cancel();
        let previous = self.marks.clone();
        let gesture = match self.tool {
            Tool::Text => return false,
            Tool::Eraser => {
                self.selected = self.hit(p, tol);
                self.delete();
                return false;
            }
            Tool::Number => {
                let radius = (tol * 2.4).max(9.);
                self.marks.push(Mark {
                    tool: Tool::Number,
                    start: pt(p.x - radius, p.y - radius),
                    end: pt(p.x + radius, p.y + radius),
                    path: vec![],
                    color: self.color,
                    width: self.width,
                    text: String::new(),
                    font_size: 0.,
                });
                self.selected = Some(self.marks.len() - 1);
                self.checkpoint(previous);
                return false;
            }
            Tool::Select => {
                if let Some(corner) = self.handle_at(p, tol) {
                    Gesture::Resize(corner)
                } else {
                    self.selected = self.hit(p, tol);
                    let Some(i) = self.selected else { return false };
                    self.color = self.marks[i].color;
                    self.width = self.marks[i].width;
                    Gesture::Move
                }
            }
            tool => {
                let path = if tool == Tool::Pen { vec![p] } else { vec![] };
                self.marks.push(Mark {
                    tool,
                    start: p,
                    end: p,
                    path,
                    color: self.color,
                    width: self.width,
                    text: String::new(),
                    font_size: 0.,
                });
                self.selected = Some(self.marks.len() - 1);
                Gesture::Draw
            }
        };
        self.pending = Some(Pending {
            gesture,
            origin: p,
            previous,
        });
        true
    }
    pub fn update(&mut self, p: Point) {
        let Some(gesture) = &self.pending else { return };
        let Some(i) = self.selected else { return };
        let m = &mut self.marks[i];
        match gesture.gesture {
            Gesture::Style => {}
            Gesture::Draw => {
                m.end = p;
                if m.tool == Tool::Pen && m.path.last().is_none_or(|v| v.distance(p) > 0.4) {
                    m.path.push(p)
                }
            }
            Gesture::Move => {
                *m = gesture.previous[i].clone();
                m.shift(p - gesture.origin)
            }
            Gesture::Resize(h) => {
                *m = gesture.previous[i].clone();
                let r = m.bounds().resize(h, p);
                m.resize(r)
            }
        }
    }
    pub fn finish(&mut self) {
        if let Some(gesture) = self.pending.take() {
            if let Some(i) = self.selected
                && matches!(gesture.gesture, Gesture::Draw)
            {
                let r = self.marks[i].bounds();
                if r.w < 1. && r.h < 1. {
                    self.marks = gesture.previous;
                    self.selected = None;
                    return;
                }
            }
            self.checkpoint(gesture.previous)
        }
    }
    pub fn cancel(&mut self) {
        if let Some(gesture) = self.pending.take() {
            self.marks = gesture.previous;
            self.selected = None
        }
    }
}
