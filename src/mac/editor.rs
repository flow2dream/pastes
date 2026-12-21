//! Capture selection and photo editor share one canvas. Overlay chrome is
//! drawn separately from the source-pixel export, so handles never enter PNGs.
use super::*;
use objc2_core_graphics::CGImage;
use pastes::{
    annotation::{COLORS, Document, TOOLS, Tool},
    library::{Item, Target},
};
use std::time::{Duration, Instant};
mod extras;
mod scan;
mod typing;
use typing::Draft;
#[derive(Clone)]
pub enum Source {
    Shot,
    Shelf(Item),
    Float(u64),
    Picture(Option<Rect>),
}
#[derive(Clone)]
enum Drag {
    Select(Point),
    Move(Point, Rect),
    Edge(usize, Rect),
    Mark,
    Button(Cmd),
    Width(Rect),
}
pub struct Editor {
    pub win: Window,
    pub source: Source,
    bitmap: R<NSBitmapImageRep>,
    pub area: Rect,
    pub pixels: Rect,
    pub selection: Option<Rect>,
    pub doc: Document,
    pub parts: Vec<(Rect, Document)>,
    pub horizontal: bool,
    extras: bool,
    scan: Option<scan::Scan>,
    drag: Option<Drag>,
    draft: Option<Draft>,
    hover: Option<(Cmd, Instant)>,
    hint: bool,
    pub busy: bool,
}
const SLIDER_MARGIN: f64 = 11.;
const WIDTHS: [f64; 4] = [2., 4., 7., 11.];
const ICONS: [&str; 6] = [
    "cursorarrow",
    "rectangle",
    "circle",
    "arrow.up.right",
    "pencil.tip",
    "textformat",
];
fn mark_scene(
    scene: &mut Scene,
    doc: &Document,
    source: Rect,
    dest: Rect,
    editing: bool,
    replacing: Option<usize>,
    bitmap: &NSBitmapImageRep,
) {
    let scale = dest.w / source.w;
    let mut number = 0;
    // Opaque masks must remain opaque even if a later effect samples the
    // original bitmap. Pixel alignment also prevents a one-pixel fringe.
    let marks = doc.marks.iter().enumerate();
    for (i, m) in marks
        .clone()
        .filter(|(_, m)| m.tool != Tool::Cover)
        .chain(marks.filter(|(_, m)| m.tool == Tool::Cover))
    {
        if replacing == Some(i) {
            continue;
        }
        let map = |p| source.map(p, dest);
        let r = source.map_rect(m.bounds(), dest);
        let a = map(m.start);
        let b = map(m.end);
        let c = Color(COLORS[m.color], 1.);
        let w = (m.width * scale).max(0.7);
        match m.tool {
            Tool::Select | Tool::Eraser => {}
            Tool::Cover => scene.fill(r.integral(), 0., c),
            Tool::Highlight => scene.fill(r, 2.0f64.min(r.h * 0.3), c.a(0.36)),
            Tool::Number => {
                number += 1;
                let d = r.w.min(r.h);
                let circle = rect(0., 0., d, d).at(r.center());
                scene.oval(circle, c, 0.);
                let ink = if matches!(m.color, 1..=3 | 7) {
                    NAVY
                } else {
                    WHITE
                };
                scene.oval(circle.inset(0.75 * scale), ink.a(0.8), scale.max(0.75));
                scene.center(
                    circle,
                    number.to_string(),
                    (d * if number >= 100 { 0.33 } else { 0.48 }).max(2.),
                    0.58,
                    ink,
                );
            }
            Tool::Mosaic => {
                if let Some((sample, img)) = extras::pixelate(bitmap, m.bounds(), m.width) {
                    scene
                        .ops
                        .push(draw::Paint::Pixelated(source.map_rect(sample, dest), img));
                } else {
                    scene.fill(r.integral(), 0., BLACK)
                }
            }
            Tool::Rectangle => scene.border(r, 0., c, w),
            Tool::Ellipse => scene.oval(r, c, w),
            Tool::Arrow => {
                scene.line(&[a, b], c, w);
                let turn = (b.y - a.y).atan2(b.x - a.x);
                let len = (a.distance(b) * 0.4).min((14. * scale).max(w * 4.));
                for d in [-std::f64::consts::FRAC_PI_6, std::f64::consts::FRAC_PI_6] {
                    let angle = turn + d;
                    scene.line(&[b, b - pt(len * angle.cos(), len * angle.sin())], c, w)
                }
            }
            Tool::Pen => scene.line(&m.path.iter().copied().map(map).collect::<Vec<_>>(), c, w),
            // White annotation text must look the same in the editor and the PNG.
            Tool::Text => scene.ops.push(draw::Paint::Annotation(
                r,
                m.text.clone(),
                (m.font_size * scale).max(1.),
                c,
            )),
        }
        if editing && doc.selected == Some(i) && doc.tool == Tool::Select {
            scene.border(r.inset(-2.), 0., BLUE, 1.);
            for h in r.handles() {
                scene.tile(rect(0., 0., 7., 7.).at(h), 2., WHITE, BLUE, 1.)
            }
        }
    }
}
/// Render at exact pixel dimensions on both 1x and Retina displays.
pub fn raster(size: Point, s: &Scene) -> Result<Vec<u8>> {
    if size.x < 1.
        || size.y < 1.
        || !size.x.is_finite()
        || !size.y.is_finite()
        || size.x * size.y > 160_000_000.
    {
        return Err("Invalid export dimensions".into());
    }
    // Null planes ask AppKit to own the bitmap. The context is restored before encoding.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), size.x as isize, size.y as isize,
            8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }.ok_or("Cannot allocate image")?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)
        .ok_or("Cannot create bitmap context")?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    s.paint(false);
    NSGraphicsContext::restoreGraphicsState_class();
    board::as_png(&bitmap)
}
impl Editor {
    pub fn new(n: u64, frame: Rect, bitmap: R<NSBitmapImageRep>, source: Source) -> Result<Self> {
        let pixels = rect(
            0.,
            0.,
            bitmap.pixelsWide() as f64,
            bitmap.pixelsHigh() as f64,
        );
        let cg = bitmap.CGImage().ok_or("Unable to open image")?;
        let image =
            NSImage::initWithCGImage_size(NSImage::alloc(), &cg, NSSize::new(pixels.w, pixels.h));
        let win = Window::new(Id::Editor(n), frame);
        let shot = matches!(source, Source::Shot);
        let area = if shot {
            win.bounds()
        } else if let Source::Picture(placement) = source {
            let preview = rect(28., 84., frame.w - 56., frame.h - 128.);
            placement
                .filter(|r| r.w <= frame.w && r.h <= frame.h)
                .map(|r| r.shift(pt(-frame.x, -frame.y)).inside(win.bounds()))
                .unwrap_or_else(|| preview.fit(pixels.size(), true))
        } else {
            rect(28., 128., frame.w - 56., frame.h - 198.).fit(pixels.size(), true)
        };
        let mut art = Scene::default();
        if matches!(source, Source::Picture(Some(_))) {
            art.fill(win.bounds(), 0., Color(0x08142b, 0.36));
        } else if !shot {
            art.gradient(
                win.bounds(),
                0.,
                Color(0x0b1935, 1.),
                Color(0x305287, 1.),
                62.,
            );
            art.halo(
                pt(frame.w * 0.16, frame.h),
                frame.w * 0.55,
                Color(0x3676ff, 0.35),
            );
            art.shadow(BLACK.a(0.52), 22., -8.);
            art.fill(area, 10., Color(0x202636, 1.));
            art.pop();
        }
        art.image(
            area,
            &image,
            if shot || matches!(source, Source::Picture(_)) {
                0.
            } else {
                10.
            },
        );
        win.view.set_artwork(art);
        let selection = if shot { None } else { Some(area) };
        Ok(Self {
            win,
            source,
            bitmap,
            area,
            pixels,
            selection,
            doc: Document::default(),
            parts: vec![],
            horizontal: false,
            extras: false,
            scan: None,
            drag: None,
            draft: None,
            hover: None,
            hint: false,
            busy: false,
        })
    }
    fn previous_area(&self, a: [f64; 8]) -> Option<Rect> {
        let screen = rect(a[0], a[1], a[2], a[3]);
        let part = rect(a[4], a[5], a[6], a[7]);
        (self.win.frame() == screen
            && part.w >= 3.
            && part.h >= 3.
            && self.area.contains(part.origin())
            && self.area.contains(pt(part.right(), part.top())))
        .then_some(part)
    }
    fn shot(&self) -> bool {
        matches!(self.source, Source::Shot)
    }
    pub fn output(&self) -> Result<(Vec<u8>, Rect)> {
        let selection = self.selection.ok_or("Select a region")?;
        if !self.parts.is_empty() {
            return self.collage(selection);
        }
        self.render_area(selection, &self.doc)
    }
    fn render_area(&self, selection: Rect, doc: &Document) -> Result<(Vec<u8>, Rect)> {
        let crop = if self.shot() {
            crop(selection, self.area, self.pixels.size()).ok_or("Empty selection")?
        } else {
            self.pixels
        };
        let image = self.bitmap.CGImage().ok_or("No image")?;
        let subset = CGImage::with_image_in_rect(Some(&image), nr(crop)).ok_or("Invalid crop")?;
        let local = rect(0., 0., crop.w, crop.h);
        let im =
            NSImage::initWithCGImage_size(NSImage::alloc(), &subset, NSSize::new(crop.w, crop.h));
        let pixels = rect(crop.x, self.pixels.h - crop.top(), crop.w, crop.h);
        let mut scene = Scene::default();
        scene.image(local, &im, 0.);
        mark_scene(&mut scene, doc, pixels, local, false, None, &self.bitmap);
        let origin = self
            .pixels
            .map_rect(pixels, self.area)
            .shift(self.win.frame().origin());
        let png = if doc.marks.is_empty() {
            board::as_png(&NSBitmapImageRep::initWithCGImage(
                NSBitmapImageRep::alloc(),
                &subset,
            ))?
        } else {
            raster(crop.size(), &scene)?
        };
        Ok((png, origin))
    }
    pub fn render(&self, p: &Prefs) {
        if let Some(scan) = &self.scan {
            self.draw_scan(scan, p);
            return;
        }
        let b = self.win.bounds();
        let mut s = Scene::default();
        let shot = self.shot();
        let t = Theme::current();
        if !shot {
            s.border(self.area.inset(-0.5), 10., WHITE.a(0.38), 1.);
        }
        let l = |zh: &'static str, en: &'static str| p.l(zh, en);
        let mut dimensions = None;
        let tip = if !self.parts.is_empty() {
            if self.selection.is_some() {
                l(
                    "拼图模式   ·   追加选区继续   ·   ⌘Z 退回上一区域",
                    "Collage   ·   Add area to continue   ·   ⌘Z goes back",
                )
            } else {
                l(
                    "继续框选   ·   ⌘Z 返回上一块   ·   Esc 取消拼图",
                    "Select another area   ·   ⌘Z goes back   ·   Esc cancels",
                )
            }
        } else if self.doc.tool == Tool::Cover {
            l(
                "拖动覆盖敏感内容 · 导出为实色",
                "Drag to redact with a solid color",
            )
        } else if self.doc.tool == Tool::Mosaic {
            l(
                "拖动添加马赛克 · 敏感信息请用遮盖",
                "Drag to pixelate · Use Cover for sensitive data",
            )
        } else if self.doc.tool == Tool::Eraser {
            l("点击要移除的标注", "Click an annotation to erase it")
        } else if self.doc.tool == Tool::Number {
            l("点按添加连续编号", "Click to number steps")
        } else if self.doc.tool == Tool::Text {
            l(
                "点按图片添加文字   ·   双击文字可修改",
                "Click to add text   ·   Double-click text to edit",
            )
        } else if shot {
            if self.selection.is_none() {
                l(
                    "拖动框选   ·   O 屏幕取字   ·   空格全屏   ·   R 上次选区   ·   Esc 取消",
                    "Drag to select   ·   O text   ·   Space for display   ·   R last area   ·   Esc cancels",
                )
            } else {
                l(
                    "调整选区或添加标注   ·   回车复制并挂上   ·   Esc 取消",
                    "Adjust or annotate   ·   Return copies to shelf   ·   Esc cancels",
                )
            }
        } else if matches!(self.source, Source::Float(_)) {
            l(
                "编辑悬浮图片   ·   回车应用修改   ·   Esc 取消",
                "Edit floating image   ·   Return applies changes   ·   Esc cancels",
            )
        } else {
            l(
                "编辑图片   ·   ⌘S 覆盖   ·   ⇧⌘S 另存副本   ·   Esc 取消",
                "Edit image   ·   ⌘S overwrites   ·   ⇧⌘S saves a copy   ·   Esc cancels",
            )
        };
        // Previously captured areas stay below the current annotations and toolbar.
        for (i, (r, _)) in self.parts.iter().enumerate() {
            s.border(*r, 1., SUN.a(0.95), 1.3);
            let bubble = rect(r.x + 5., r.top() - 28., 23., 23.).inside(b);
            s.oval(bubble, SUN, 0.);
            s.center(bubble, (i + 1).to_string(), 12., 0.5, NAVY);
        }
        if let Some(sel) = self.selection {
            if shot {
                for r in [
                    rect(0., 0., b.w, sel.y),
                    rect(0., sel.top(), b.w, b.h - sel.top()),
                    rect(0., sel.y, sel.x, sel.h),
                    rect(sel.right(), sel.y, b.w - sel.right(), sel.h),
                ] {
                    s.fill(r, 0., Color(0x06122d, 0.54))
                }
                s.border(sel.inset(-1.), 1., NAVY, 2.2);
                s.border(sel, 0., SUN, 1.6);
                for x in sel.handles() {
                    s.tile(rect(0., 0., 9., 9.).at(x), 4.5, SUN, NAVY, 1.2)
                }
                if self.draft.is_none()
                    && let Some(px) = crop(sel, self.area, self.pixels.size())
                {
                    let toolbar_above = sel.y < 117. && b.h - sel.top() > 118.;
                    let bottom = if toolbar_above {
                        sel.top() + 121.
                    } else {
                        sel.top() + 10.
                    };
                    let r = rect(sel.x, bottom, 140., 30.).inside(b.inset(8.));
                    dimensions = Some(r);
                    s.capsule(r, t.badge());
                    s.icon(rect(r.x + 11., r.y + 8., 14., 14.), "viewfinder", SUN);
                    s.center(
                        rect(r.x + 26., r.y, r.w - 33., r.h),
                        format!("{} × {}", px.w as i64, px.h as i64),
                        12.,
                        0.4,
                        WHITE,
                    );
                }
            }
            s.clip(sel, 0.);
            mark_scene(
                &mut s,
                &self.doc,
                self.pixels,
                self.area,
                self.draft.is_none(),
                self.draft.as_ref().and_then(|d| d.index),
                &self.bitmap,
            );
            s.pop();
            if let Some(draft) = &self.draft {
                self.draw_draft(&mut s, draft, sel, p, t);
                self.win.view.set(s);
                return;
            }
            if sel.w >= 3.
                && sel.h >= 3.
                && !matches!(
                    self.drag,
                    Some(Drag::Select(_) | Drag::Edge(_, _) | Drag::Move(_, _))
                )
            {
                self.toolbar(&mut s, b, sel, p, t)
            }
        } else if shot {
            s.fill(b, 0., Color(0x05102a, 0.43));
        }
        let help = rect(
            16.,
            b.h - 60.,
            (draw::text_width(tip, 12.5, 0.24) + 73.).min(b.w - 32.),
            44.,
        );
        let overlaps = |r: Rect| {
            let c = r.clip(help);
            c.w > 0. && c.h > 0.
        };
        if !self.selection.is_some_and(|r| shot && overlaps(r))
            && !dimensions.is_some_and(overlaps)
            && !s.hits.iter().any(|(r, _, _)| overlaps(*r))
        {
            s.glass(help, 16., t.badge());
            s.duck(rect(help.x + 8., help.y + 6., 38., 32.), Duck::Head);
            s.text(
                rect(help.x + 53., help.y, help.w - 65., help.h),
                tip,
                12.5,
                0.24,
                WHITE,
            )
        }
        if self.hint
            && let Some((cmd, _)) = &self.hover
            && let Some((r, _, tip)) = s
                .hits
                .iter()
                .rev()
                .find(|(rect, c, _)| c == cmd && rect.contains(self.win.local()))
                .cloned()
            && !tip.is_empty()
        {
            let w = (draw::text_width(&tip, 11.5, 0.22) + 26.).clamp(56., 320.);
            let hint = rect(r.center().x - w / 2., r.top() + 12., w, 28.).inside(b.inset(5.));
            s.capsule(hint, t.hud);
            s.center(hint, tip, 11.5, 0.22, WHITE);
        }
        if self.busy {
            s.hits.clear();
            s.fill(b, 0., BLACK.a(0.27));
            let saving = rect(0., 0., 170., 56.).at(b.center());
            s.glass(saving, 18., t.hud);
            s.duck(rect(saving.x + 9., saving.y + 5., 48., 46.), Duck::Wink);
            s.center(
                rect(saving.x + 56., saving.y, saving.w - 69., saving.h),
                l("正在保存…", "Saving…"),
                17.,
                0.45,
                WHITE,
            )
        }
        self.win.view.set(s);
    }
    fn swatch(&self, s: &mut Scene, p: &Prefs, r: Rect, i: usize, selected: usize) {
        let l = |zh: &'static str, en: &'static str| p.l(zh, en);
        let d = (r.w - 9.).clamp(7., 20.);
        let dot = rect(0., 0., d, d).at(r.center());
        if i == selected {
            s.oval(dot.inset(-3.2), SUN, 2.4);
        } else if self
            .hover
            .as_ref()
            .is_some_and(|(c, _)| c == &Cmd::Swatch(i))
        {
            s.oval(dot.inset(-3.2), WHITE.a(0.6), 1.3);
        }
        s.oval(dot, Color(COLORS[i], 1.), 0.);
        s.oval(dot, WHITE.a(0.5), 0.8);
        let name = [
            l("红色", "Red"),
            l("橙色", "Orange"),
            l("黄色", "Yellow"),
            l("绿色", "Green"),
            l("蓝色", "Blue"),
            l("紫色", "Purple"),
            l("黑色", "Black"),
            l("白色", "White"),
        ][i];
        s.hit(r, Cmd::Swatch(i), name)
    }
    fn toolbar(&self, s: &mut Scene, b: Rect, sel: Rect, p: &Prefs, t: Theme) {
        let l = |zh: &'static str, en: &'static str| p.l(zh, en);
        let mut tools: Vec<(Cmd, &'static str, &'static str)> = vec![];
        for (i, name) in [
            l("选择和移动", "Select and move"),
            l("矩形", "Rectangle"),
            l("椭圆", "Ellipse"),
            l("箭头", "Arrow"),
            l("画笔", "Pen"),
            l("文字", "Text"),
        ]
        .into_iter()
        .enumerate()
        {
            tools.push((Cmd::Tool(i), ICONS[i], name))
        }
        tools.extend([
            (
                Cmd::MoreTools,
                extras::active_icon(self.doc.tool),
                l("更多标注和拼图", "More annotation tools"),
            ),
            (
                Cmd::ReadPicture,
                "text.viewfinder",
                l("在原图上选字 · O", "Select text on image · O"),
            ),
            (Cmd::Undo, "arrow.uturn.backward", l("撤销 ⌘Z", "Undo ⌘Z")),
            (Cmd::Redo, "arrow.uturn.forward", l("重做 ⇧⌘Z", "Redo ⇧⌘Z")),
            (
                Cmd::Delete,
                "eraser",
                l("删除选中标注", "Delete selected annotation"),
            ),
        ]);
        match self.source {
            Source::Shot => tools.extend([
                (Cmd::Reselect, "crop", l("重新框选", "Reselect")),
                (Cmd::Hold, "pin.fill", l("固定到屏幕", "Pin to screen")),
                (
                    Cmd::Save,
                    "square.and.arrow.down",
                    l("另存为 ⌘S", "Save as ⌘S"),
                ),
                (
                    Cmd::Finish,
                    "checkmark",
                    l("复制并挂上 ↩", "Copy and hang ↩"),
                ),
            ]),
            Source::Shelf(_) => tools.extend([
                (
                    Cmd::SaveCopy,
                    "plus.square.on.square",
                    l("另存副本 ⇧⌘S", "Save copy ⇧⌘S"),
                ),
                (
                    Cmd::Save,
                    "square.and.arrow.down",
                    l("覆盖原图 ⌘S", "Overwrite ⌘S"),
                ),
            ]),
            Source::Picture(_) => return,
            Source::Float(_) => tools.push((Cmd::Finish, "checkmark", l("应用修改 ↩", "Apply ↩"))),
        }
        tools.push((Cmd::Close, "xmark", l("取消 Esc", "Cancel Esc")));
        let w = (b.w - 18.).min(652.);
        let y = if !self.shot() {
            24.
        } else if sel.y >= 117. {
            sel.y - 108.
        } else if b.h - sel.top() > 118. {
            sel.top() + 12.
        } else {
            14.
        };
        let bar = rect(sel.center().x - w / 2., y, w, 98.).inside(b.inset(8.));
        // Separate the drawing tools from document actions, so the checkmark
        // and close controls stay at the same end in all three editors.
        let gap = 8.;
        // The transparent padding between tools must never start a new crop.
        s.hit(bar, Cmd::Noop, "");
        let cell = (bar.w - 24. - gap) / tools.len() as f64;
        let first = rect(bar.x, bar.y + 52., 6. * cell + 12., 46.);
        let second = rect(
            first.right() + gap,
            first.y,
            bar.right() - first.right() - gap,
            first.h,
        );
        for card in [first, second] {
            s.glass(card, 16., t.badge());
        }
        for (i, (cmd, icon, name)) in tools.into_iter().enumerate() {
            let x = if i < 6 {
                first.x + 6. + cell * i as f64
            } else {
                second.x + 6. + cell * (i - 6) as f64
            };
            let r = rect(x, first.y + 4., cell, 38.);
            if i == 11 {
                s.line(&[pt(x, r.y + 9.), pt(x, r.top() - 9.)], WHITE.a(0.34), 0.75);
            }
            let selected = matches!(cmd,Cmd::Tool(n) if self.doc.tool==TOOLS[n])
                || cmd == Cmd::MoreTools && (self.extras || TOOLS[6..].contains(&self.doc.tool));
            let active = self.hover.as_ref().is_some_and(|(c, _)| c == &cmd);
            let enabled = match cmd {
                Cmd::Undo => self.doc.can_undo() || !self.parts.is_empty(),
                Cmd::Redo => self.doc.can_redo(),
                Cmd::Delete => self.doc.selected.is_some(),
                _ => true,
            };
            let diameter = (cell - 2.).clamp(10., 35.);
            let disc = rect(0., 0., diameter, diameter).at(r.center());
            let primary = matches!(cmd, Cmd::Finish)
                || (cmd == Cmd::Save && matches!(self.source, Source::Shelf(_)));
            if selected {
                s.sunny(disc, (diameter * 0.32).min(11.), active);
                s.icon(disc.inset(diameter * 0.228), icon, NAVY);
            } else {
                if primary {
                    s.primary_button(disc, active);
                } else if active && enabled {
                    s.oval(
                        disc,
                        if cmd == Cmd::Close {
                            RED
                        } else {
                            WHITE.a(0.24)
                        },
                        0.,
                    );
                }
                let dim = (cell * 0.5).min(19.);
                s.icon(
                    rect(0., 0., dim, dim).at(r.center()),
                    icon,
                    if enabled { WHITE } else { WHITE.a(0.36) },
                );
            }
            s.hit(r, if enabled { cmd } else { Cmd::Noop }, name);
        }
        if self.extras {
            self.extra_tools(s, bar, b, p, t)
        }
        let step = (bar.w - 48. - 2. * gap) / 15.;
        let cy = bar.y + 22.5;
        let widths = rect(bar.x, bar.y, 4. * step + 16., 45.);
        let colors = rect(widths.right() + gap, bar.y, 8. * step + 16., 45.);
        let slider = rect(colors.right() + gap, bar.y, 3. * step + 16., 45.);
        for card in [widths, colors, slider] {
            s.glass(card, 16., t.badge());
        }
        let cell_at =
            |card: Rect, i: usize| rect(card.x + 8. + i as f64 * step, cy - 18., step, 36.);
        for (i, width) in WIDTHS.into_iter().enumerate() {
            let r = cell_at(widths, i);
            let selected = self.doc.width == width;
            let hot = self.hover.as_ref().is_some_and(|(c, _)| c == &Cmd::Size(i));
            let d = (step - 2.).clamp(10., 30.);
            if selected || hot {
                s.oval(
                    rect(0., 0., d, d).at(r.center()),
                    if selected { SUN } else { WHITE.a(0.19) },
                    0.,
                )
            }
            s.oval(
                rect(0., 0., width + 2., width + 2.).at(r.center()),
                if selected { NAVY } else { WHITE },
                0.,
            );
            s.hit(r, Cmd::Size(i), format!("{width} px"))
        }
        for i in 0..COLORS.len() {
            self.swatch(s, p, cell_at(colors, i), i, self.doc.color);
        }
        let track = rect(slider.x + 18., cy - 2.5, slider.w - 36., 5.);
        let x = track.x + track.w * (self.doc.width - 1.) / 39.;
        s.fill(track, 2.5, WHITE.a(0.28));
        s.fill(rect(track.x, track.y, x - track.x, track.h), 2.5, SUN);
        s.shadow(BLACK.a(0.32), 3., -1.);
        s.oval(rect(x - 8., cy - 8., 16., 16.), SUN, 0.);
        s.oval(rect(x - 3., cy - 3., 6., 6.), NAVY, 0.);
        s.pop();
        s.hit(
            track.inset(-SLIDER_MARGIN),
            Cmd::Size(4),
            format!("{} px", self.doc.width),
        );
    }
}

impl App {
    pub fn begin_shot(&mut self) -> Result<()> {
        if self.capturing {
            return Ok(());
        }
        if self.settings.recording.is_some() {
            self.record(None);
        }
        self.focus.cancel();
        // Keep every panel in the frame. The editor is ordered above them
        // only after all of the requested displays have been frozen.
        self.shelf.pause_for_capture();
        self.close_editors();
        self.capturing = true;
        self.board.cancel_pending();
        if self.prefs.isolated {
            // Diagnostics supply synthetic frames, never a real user display.
            return Ok(());
        }
        self.after(100, |a| {
            if !a.capturing || !a.editors.is_empty() || a.capture.is_some() { return; }
            match capture::Capture::begin(a.reading.screen_request) {
                Ok(c) => a.capture = Some(c),
                Err(e) => {
                    a.close_editors();
                    if objc2_core_graphics::CGPreflightScreenCaptureAccess() {
                        a.error(e);
                    } else {
                        let p = &a.prefs;
                        if system::confirm(
                            p, p.l("需要屏幕录制权限", "Screen recording access required"),
                            &format!("{}.app\n{}", p.display_name(), p.l(
                                "请在「录屏与系统录音」中允许上面的应用，然后退出并重新打开这份应用。可在应用设置中点「在访达中显示」定位它。",
                                "Allow this app in Screen Recording. Quit and reopen the same app. Use Show in Finder in Settings to locate it.",
                            )), p.l("打开系统设置", "Open System Settings"),
                        ) {
                            system::open_url(access::SCREEN_SETTINGS);
                        }
                    }
                }
            }
        });
        Ok(())
    }
    pub fn frozen(&mut self, frames: Vec<capture::Frame>) -> Result<()> {
        let mut sessions = vec![];
        for f in frames {
            let n = self.next();
            let editor = Editor::new(n, f.rect, f.bitmap, Source::Shot)?;
            sessions.push((n, editor))
        }
        if sessions.is_empty() {
            return Err("No screenshot frames".into());
        }
        let direct = std::mem::take(&mut self.reading.screen_request);
        let mouse = rp(NSEvent::mouseLocation());
        self.capturing = true;
        if direct {
            // Cover only the display with the pointer. Keep the previously
            // active app frontmost, and do not display screenshot controls.
            let index = sessions
                .iter()
                .position(|(_, e)| e.win.frame().contains(mouse))
                .unwrap_or(0);
            let (n, editor) = sessions.swap_remove(index);
            self.editors.insert(n, editor);
            if let Err(err) = self.start_scan(n, true) {
                self.close_editors();
                return Err(err);
            }
            return Ok(());
        }
        if !self.prefs.isolated {
            ui::activate()
        }
        for (n, editor) in sessions {
            editor.render(&self.prefs);
            if !self.prefs.isolated {
                editor
                    .win
                    .show(editor.selection.is_some() || editor.win.frame().contains(mouse))
            }
            self.editors.insert(n, editor);
        }
        Ok(())
    }
    pub fn edit_image(&mut self, data: Vec<u8>, source: Source) -> Result<()> {
        if self.capturing {
            return Err("Finish the current edit first".into());
        }
        let bitmap = board::decode(&data)?;
        let n = self.next();
        let frame = rr(ui::active_screen().frame());
        let editor = Editor::new(n, frame, bitmap, source)?;
        editor.render(&self.prefs);
        self.capturing = true;
        if !self.prefs.isolated {
            ui::activate();
            editor.win.show(true)
        }
        self.editors.insert(n, editor);
        Ok(())
    }
    pub fn close_editors(&mut self) {
        if self.capturing {
            self.shelf.defer_auto_hide();
        }
        self.capturing = false;
        self.reading.screen_request = false;
        self.cancel_selection_ocr();
        self.close_reader();
        self.capture = None;
        for (_, e) in self.editors.drain() {
            if let Source::Float(key) = e.source
                && let Some(f) = self.floats.get(&key)
                && !self.prefs.isolated
            {
                f.win.show(false)
            }
        }
    }
    pub fn tick_editors(&mut self) {
        if let Some(c) = self.capture.as_mut() {
            match c.poll() {
                Ok(None) => {}
                Ok(Some(frames)) => {
                    self.capture = None;
                    if let Err(e) = self.frozen(frames) {
                        self.close_editors();
                        self.error(e)
                    }
                }
                Err(e) => {
                    self.close_editors();
                    self.error(e)
                }
            }
        }
        for e in self.editors.values_mut() {
            if e.scan.is_some() {
                continue;
            }
            let mouse = e.win.local();
            let hit = e.win.view.hit(mouse);
            if hit.as_ref() != e.hover.as_ref().map(|(c, _)| c) {
                e.hover = hit.map(|c| (c, Instant::now()));
                e.hint = false;
                e.render(&self.prefs)
            } else if !e.hint
                && e.hover
                    .as_ref()
                    .is_some_and(|(_, t)| t.elapsed() > Duration::from_millis(480))
            {
                e.hint = true;
                e.render(&self.prefs)
            }
        }
    }
    pub fn editor_key(&mut self, n: u64, b: Binding) -> Result<()> {
        let Some(e) = self.editors.get_mut(&n) else {
            return Ok(());
        };
        if e.scan.is_some() {
            let command = e.scan_key(b);
            return self.scan_command(n, command);
        }
        if let Some(text) = &e.draft {
            if text.composing() {
                return Ok(());
            }
            let cmd = match (b.code, b.mods) {
                (53, _) | (13, CMD) => Cmd::TextCancel,
                (36 | 76, 0) => Cmd::TextAccept,
                _ => return Ok(()),
            };
            return self.editor_command(n, cmd);
        }
        if e.busy || e.drag.is_some() && b.code != 53 {
            return Ok(());
        }
        let c = match (b.code, b.mods) {
            (53, _) if e.extras => Cmd::MoreTools,
            (53, _) | (13, CMD) => Cmd::Close,
            (36 | 76, _) | (8, CMD) => Cmd::Finish,
            (1, CMD) => Cmd::Save,
            (1, m) if m == (CMD | SHIFT) => Cmd::SaveCopy,
            (51 | 117, _) => Cmd::Delete,
            (6, CMD) => Cmd::Undo,
            (6, m) if m == (CMD | SHIFT) => Cmd::Redo,
            (15, 0) if e.shot() => Cmd::LastRegion,
            (31, 0) if e.selection.is_some() || e.shot() && e.parts.is_empty() => Cmd::ReadPicture,
            (45, 0) if e.selection.is_some() => Cmd::Tool(8),
            (49, _) if e.shot() => {
                let id = self
                    .editors
                    .iter()
                    .find(|(_, e)| e.win.frame().contains(rp(NSEvent::mouseLocation())))
                    .map(|(id, _)| *id)
                    .unwrap_or(n);
                for (key, e) in &mut self.editors {
                    e.doc = Document::default();
                    e.parts.clear();
                    e.extras = false;
                    e.selection = (*key == id).then_some(e.area);
                    if id == *key && !self.prefs.isolated {
                        e.win.show(true)
                    }
                    e.render(&self.prefs)
                }
                return Ok(());
            }
            _ => Cmd::Noop,
        };
        self.editor_command(n, c)
    }
    pub fn editor_input(&mut self, n: u64, k: Mouse, p: Point, event: &NSEvent) -> Result<()> {
        if let Some((&owner, _)) = self.editors.iter().find(|(_, e)| e.scan.is_some()) {
            if owner == n {
                return self.scan_input(n, k, p, event);
            }
            if matches!(k, Mouse::Down | Mouse::Right) {
                self.scan_command(owner, Cmd::EndText)?;
            }
            return Ok(());
        }
        if matches!(k, Mouse::Move | Mouse::Scroll) {
            return Ok(());
        }
        // Resolve a draft on its own display before another display can reset
        // the selection. The first outside click only finishes text editing.
        if let Some((&owner, e)) = self.editors.iter_mut().find(|(_, e)| e.draft.is_some()) {
            let cmd = if k == Mouse::Right {
                Some(Cmd::TextCancel)
            } else if owner != n {
                (k == Mouse::Down).then_some(Cmd::TextAccept)
            } else {
                e.draft_mouse(k, p)
            };
            if let Some(cmd) = cmd {
                self.editor_command(owner, cmd)?;
            }
            return Ok(());
        }
        if k == Mouse::Down {
            for (id, e) in &mut self.editors {
                if *id != n && e.selection.is_some() {
                    e.selection = None;
                    e.parts.clear();
                    e.extras = false;
                    e.doc = Document::default();
                    e.render(&self.prefs)
                }
            }
        }
        let Some(e) = self.editors.get_mut(&n) else {
            return Ok(());
        };
        if e.busy {
            return Ok(());
        }
        if k == Mouse::Right {
            self.close_editors();
            return Ok(());
        }
        let point = pt(
            p.x.clamp(e.area.x, e.area.right()),
            p.y.clamp(e.area.y, e.area.top()),
        );
        let pixel = e.area.map(point, e.pixels);
        let scale = e.pixels.w / e.area.w;
        if k == Mouse::Down {
            e.hint = false;
            if !self.prefs.isolated {
                e.win.panel.makeKeyWindow();
                e.win.panel.makeFirstResponder(Some(&e.win.view));
            }
            if let Some(cmd) = e.win.view.hit(p) {
                if cmd == Cmd::Size(4) {
                    let r = e.win.view.rect(&cmd).unwrap().inset(SLIDER_MARGIN);
                    e.drag = Some(Drag::Width(r));
                    e.doc.begin_style();
                    let w = (1. + 39. * (p.x - r.x) / r.w + 1e-9).round();
                    e.doc.set_style(e.doc.color, w);
                    e.render(&self.prefs)
                } else {
                    e.drag = Some(Drag::Button(cmd))
                }
                return Ok(());
            }
            if e.extras {
                e.extras = false;
                e.render(&self.prefs);
                return Ok(());
            }
            if let Some(sel) = e.selection
                && e.shot()
                && let Some(h) = sel.handle(p, 7.)
            {
                e.drag = Some(Drag::Edge(h, sel));
                return Ok(());
            }
            if let Some(sel) = e.selection
                && sel.contains(p)
            {
                if e.doc.tool == Tool::Text
                    || (e.doc.tool == Tool::Select && event.clickCount() >= 2)
                {
                    let index = e
                        .doc
                        .hit(pixel, 2. * scale)
                        .filter(|&i| e.doc.marks[i].tool == Tool::Text);
                    if e.doc.tool == Tool::Text || index.is_some() {
                        e.begin_text(point, index, &self.prefs);
                        return Ok(());
                    }
                }
                if e.doc.begin(pixel, 7. * scale) {
                    e.drag = Some(Drag::Mark)
                } else if e.shot() && e.doc.tool == Tool::Select {
                    e.drag = Some(Drag::Move(point, sel))
                }
            } else if e.shot() {
                e.drag = Some(Drag::Select(point));
                e.selection = None;
                e.doc = Document::default()
            }
        } else if let Some(drag) = e.drag.clone() {
            match drag {
                Drag::Select(start) => e.selection = Some(Rect::between(start, point).clip(e.area)),
                Drag::Edge(h, start) => {
                    let new = start.resize(h, point).clip(e.area);
                    if new.w >= 3. && new.h >= 3. {
                        e.selection = Some(new)
                    }
                }
                Drag::Move(start, r) => e.selection = Some(r.shift(point - start).inside(e.area)),
                Drag::Mark => {
                    e.doc.update(pixel);
                    e.reflow();
                    if k == Mouse::Up {
                        e.doc.finish()
                    }
                }
                Drag::Button(c) => {
                    if k == Mouse::Up {
                        e.drag = None;
                        if e.win.view.hit(p) == Some(c.clone()) {
                            return self.editor_command(n, c);
                        }
                    }
                }
                Drag::Width(r) => {
                    let w = (1. + 39. * (p.x - r.x) / r.w + 1e-9).round();
                    e.doc.set_style(e.doc.color, w);
                    if k == Mouse::Up {
                        e.doc.finish()
                    }
                }
            }
            if k == Mouse::Up {
                e.drag = None;
                if e.selection.is_some_and(|r| r.w < 3. || r.h < 3.) {
                    e.selection = None
                }
            }
        }
        e.render(&self.prefs);
        Ok(())
    }
    pub fn pause_overlay(&self, hide: bool) {
        for e in self.editors.values() {
            if hide {
                e.win.hide()
            } else if !self.prefs.isolated {
                e.win.show(e.selection.is_some() || e.scan.is_some());
                if let Some(text) = e.draft.as_ref() {
                    text.focus(&e.win);
                }
            }
        }
    }
    pub fn editor_command(&mut self, n: u64, cmd: Cmd) -> Result<()> {
        let isolated = self.prefs.isolated;
        self.editor_action(n, cmd, |name| {
            if isolated {
                None
            } else {
                system::destination(name)
            }
        })
    }
    pub fn editor_action(
        &mut self,
        n: u64,
        cmd: Cmd,
        choose: impl FnOnce(&str) -> Option<PathBuf>,
    ) -> Result<()> {
        let Some(e) = self.editors.get_mut(&n) else {
            return Ok(());
        };
        if e.busy {
            return Ok(());
        }
        if e.scan.is_some() {
            return self.scan_command(n, cmd);
        }
        if e.draft.is_some() {
            e.draft_action(cmd, &self.prefs);
            return Ok(());
        }
        if !matches!(cmd, Cmd::MoreTools | Cmd::RegionAxis) {
            e.extras = false;
        }
        match cmd {
            Cmd::ReadPicture if e.selection.is_some() || e.shot() && e.parts.is_empty() => {
                return self.start_scan(n, false);
            }
            Cmd::MoreTools => e.extras = !e.extras,
            Cmd::RegionAxis => e.horizontal = !e.horizontal,
            Cmd::AddRegion if e.shot() => {
                if e.parts.len() >= 15 {
                    return Err("最多拼接 16 个选区 · Up to 16 regions".into());
                }
                if let Some(r) = e.selection.take() {
                    e.parts.push((r, std::mem::take(&mut e.doc)));
                }
            }
            Cmd::LastRegion if e.shot() && e.parts.is_empty() => {
                if let Some(sel) = self.last_region.and_then(|a| e.previous_area(a)) {
                    e.selection = Some(sel);
                    e.doc = Document::default()
                } else {
                    e.render(&self.prefs);
                    return Err(self
                        .prefs
                        .l(
                            "当前屏幕没有可用的上次选区，请重新框选。",
                            "No saved area on this display. Select an area first.",
                        )
                        .into());
                }
            }
            Cmd::Tool(i) if i < TOOLS.len() => {
                if i == 6 {
                    e.doc.color = 6;
                } else if i == 7 {
                    e.doc.color = 2;
                } else if i == 8 {
                    e.doc.color = 0;
                }
                e.doc.tool = TOOLS[i];
                e.doc.selected = None
            }
            Cmd::Swatch(i) => e.doc.set_style(i, e.doc.width),
            Cmd::Size(i) if i < WIDTHS.len() => e.doc.set_style(e.doc.color, WIDTHS[i]),
            Cmd::Delete => e.doc.delete(),
            Cmd::Undo if !e.doc.can_undo() && !e.parts.is_empty() => {
                if let Some((r, doc)) = e.parts.pop() {
                    e.selection = Some(r);
                    e.doc = doc;
                }
            }
            Cmd::Undo => e.doc.undo(),
            Cmd::Redo => e.doc.redo(),
            Cmd::Close => {
                self.close_editors();
                return Ok(());
            }
            Cmd::Reselect if e.shot() => {
                e.selection = None;
                e.doc = Document::default()
            }
            Cmd::Save | Cmd::SaveCopy | Cmd::Hold | Cmd::Finish => {
                if e.selection.is_none() {
                    return Ok(());
                }
                let source = e.source.clone();
                let (data, origin) = e.output()?;
                if e.shot()
                    && e.parts.is_empty()
                    && let Some(sel) = e.selection
                {
                    let frame = e.win.frame();
                    let last = [
                        frame.x, frame.y, frame.w, frame.h, sel.x, sel.y, sel.w, sel.h,
                    ];
                    self.last_region = Some(last);
                    if !self.prefs.isolated {
                        system::save_region(last)
                    }
                }
                if let Source::Float(i) = source {
                    let f = self.floats.get_mut(&i).ok_or("Floating image was closed")?;
                    f.update(data, &self.prefs)?;
                    self.close_editors();
                    return Ok(());
                }
                if matches!(source, Source::Shot) && cmd == Cmd::Hold {
                    let key = self.next();
                    self.present_float(key, data, None, Some(origin), None)?;
                    self.close_editors();
                    return Ok(());
                }
                let mut title = format!(
                    "{}-{}.png",
                    self.prefs.l("截图", "Screenshot"),
                    pastes::now() as u64
                );
                if cmd == Cmd::SaveCopy || (cmd == Cmd::Save && matches!(source, Source::Shot)) {
                    self.pause_overlay(true);
                    let Some(dest) = choose(&title) else {
                        self.pause_overlay(false);
                        return Ok(());
                    };
                    if !self.external_destination(&dest) {
                        self.pause_overlay(false);
                        return Err("Choose a location outside the managed library".into());
                    }
                    if let Err(err) = pastes::atomic_write(&dest, &data) {
                        self.pause_overlay(false);
                        return Err(err);
                    }
                    if matches!(source, Source::Shot) {
                        self.close_editors();
                        return Ok(());
                    }
                    title = dest
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                }
                let copy = matches!(source, Source::Shot);
                let target = match source {
                    Source::Shelf(i) if cmd != Cmd::SaveCopy => Target::Overwrite {
                        key: i.id,
                        expected: i.digest,
                        returning: false,
                    },
                    _ => Target::Snapshot,
                };
                self.save_edit(n, data, origin, title, target, copy);
                return Ok(());
            }
            _ => {}
        }
        e.render(&self.prefs);
        Ok(())
    }
    fn save_edit(
        &mut self,
        n: u64,
        data: Vec<u8>,
        origin: Rect,
        title: String,
        target: Target,
        copy: bool,
    ) {
        let presentation_epoch = self.presentation_epoch;
        let limit = self.prefs.history;
        let notify = !matches!(target, Target::Overwrite { .. });
        let request = copy.then(|| self.board.request());
        for e in self.editors.values_mut() {
            e.busy = true;
            e.render(&self.prefs)
        }
        self.queue(
            true,
            move |st| {
                let key = st.save_image(&data, &title, target, false, limit)?;
                Ok((key, data))
            },
            move |a, r| match r {
                Ok((key, data)) => {
                    if a.editors.contains_key(&n) {
                        a.close_editors()
                    }
                    a.enable_shelf();
                    if let Some(request) = request {
                        match a.board.commit(request, Ok(board::Prepared::rendered(data))) {
                            Ok(Some(_)) => (),
                            Ok(None) => a.note(a.prefs.l(
                                "截图已保存，已保留较新的剪贴板内容",
                                "Screenshot saved. Newer clipboard content was kept.",
                            )),
                            Err(err) => a.error(err),
                        }
                    }
                    if notify && a.presentation_epoch == presentation_epoch {
                        a.arrive(&key, Some(origin))
                    }
                }
                Err(e) => {
                    for ed in a.editors.values_mut() {
                        ed.busy = false;
                        ed.render(&a.prefs)
                    }
                    a.pause_overlay(true);
                    a.error(e);
                    a.pause_overlay(false)
                }
            },
        )
    }
}
