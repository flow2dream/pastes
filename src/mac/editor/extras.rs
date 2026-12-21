//! Additional tools stay behind one expandable strip. All saved image parts
//! use the original frozen frame, not a second screenshot of the controls.
use super::*;

const SECONDARY: [&str; 5] = [
    "rectangle.fill",
    "highlighter",
    "1.circle",
    "square.grid.3x3.fill",
    "eraser",
];
pub(super) fn active_icon(tool: Tool) -> &'static str {
    TOOLS[6..]
        .iter()
        .position(|t| *t == tool)
        .map_or("ellipsis.circle", |i| SECONDARY[i])
}
/// Downsample one crop, then draw with nearest-neighbor filtering. A failure
/// is rendered as a solid block rather than revealing the selection.
pub(super) fn pixelate(
    bitmap: &NSBitmapImageRep,
    bounds: Rect,
    width: f64,
) -> Option<(Rect, R<NSImage>)> {
    let px = rect(
        0.,
        0.,
        bitmap.pixelsWide() as f64,
        bitmap.pixelsHigh() as f64,
    );
    let crop = bounds.integral().clip(px);
    if crop.w < 1. || crop.h < 1. {
        return None;
    }
    let block = (width * 3.).clamp(8., 80.);
    let w = (crop.w / block).ceil();
    let h = (crop.h / block).ceil();
    if w * h > 4_000_000. {
        return None;
    }
    let im = bitmap.CGImage()?;
    let part = CGImage::with_image_in_rect(
        Some(&im),
        nr(rect(crop.x, px.h - crop.top(), crop.w, crop.h)),
    )?;
    let small = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(NSBitmapImageRep::alloc(),std::ptr::null_mut(),w as isize,h as isize,8,4,true,false,NSDeviceRGBColorSpace,0,0)
    }?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&small)?;
    let original =
        NSImage::initWithCGImage_size(NSImage::alloc(), &part, NSSize::new(crop.w, crop.h));
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    ctx.setImageInterpolation(NSImageInterpolation::High);
    original.drawInRect(nr(rect(0., 0., w, h)));
    NSGraphicsContext::restoreGraphicsState_class();
    Some((
        crop,
        NSImage::initWithCGImage_size(NSImage::alloc(), &*small.CGImage()?, NSSize::new(w, h)),
    ))
}
impl Editor {
    pub(super) fn extra_tools(&self, s: &mut Scene, bar: Rect, b: Rect, p: &Prefs, t: Theme) {
        let mut choices = vec![
            (Cmd::Tool(6), SECONDARY[0], p.l("遮盖", "Cover")),
            (Cmd::Tool(7), SECONDARY[1], p.l("高亮", "Highlight")),
            (Cmd::Tool(8), SECONDARY[2], p.l("编号", "Number")),
            (Cmd::Tool(9), SECONDARY[3], p.l("马赛克", "Mosaic")),
            (Cmd::Tool(10), SECONDARY[4], p.l("橡皮擦", "Eraser")),
        ];
        if self.shot() {
            choices.push((
                Cmd::AddRegion,
                "rectangle.stack.badge.plus",
                p.l("追加选区", "Add area"),
            ));
            choices.push((
                Cmd::RegionAxis,
                if self.horizontal {
                    "rectangle.split.2x1"
                } else {
                    "rectangle.split.1x2"
                },
                if self.horizontal {
                    p.l("横向拼图", "Across")
                } else {
                    p.l("纵向拼图", "Down")
                },
            ));
            if self.parts.is_empty() {
                choices.push((
                    Cmd::LastRegion,
                    "clock.arrow.circlepath",
                    p.l("上次选区", "Last area"),
                ))
            }
        }
        let w = bar.w.min(choices.len() as f64 * 80. + 16.);
        let y = if bar.y >= 80. && self.shot() {
            bar.y - 72.
        } else {
            bar.top() + 7.
        };
        let panel = rect(bar.center().x - w / 2., y, w, 64.).inside(b.inset(6.));
        s.glass(panel, 17., t.hud);
        s.hit(panel, Cmd::Noop, "");
        let step = (w - 12.) / choices.len() as f64;
        for (i, (cmd, icon, name)) in choices.into_iter().enumerate() {
            let r = rect(panel.x + 6. + i as f64 * step, panel.y + 5., step, 54.);
            let active = matches!(cmd,Cmd::Tool(index) if TOOLS[index]==self.doc.tool);
            if active {
                s.sunny(r.inset(1.), 12., false)
            } else if self.hover.as_ref().is_some_and(|(k, _)| *k == cmd) {
                s.fill(r.inset(1.), 12., WHITE.a(0.16))
            }
            let tint = if active { NAVY } else { WHITE };
            s.icon(rect(r.center().x - 9., r.y + 27., 18., 18.), icon, tint);
            s.center(
                rect(r.x + 1., r.y + 3., r.w - 2., 19.),
                name,
                11.5,
                0.28,
                tint,
            );
            s.hit(r, cmd, name);
        }
    }
    pub(super) fn collage(&self, selection: Rect) -> Result<(Vec<u8>, Rect)> {
        let mut width: f64 = 0.;
        let mut height: f64 = 0.;
        let mut total = 0.;
        let mut layers = Vec::new();
        for (r, doc) in self
            .parts
            .iter()
            .map(|(r, d)| (*r, d))
            .chain(std::iter::once((selection, &self.doc)))
        {
            let c = crop(r, self.area, self.pixels.size()).ok_or("Invalid crop")?;
            if self.horizontal {
                width += c.w;
                height = height.max(c.h)
            } else {
                height += c.h;
                width = width.max(c.w)
            }
            total += c.w * c.h;
            if width * height > 64_000_000.
                || total > 64_000_000.
                || width > 32768.
                || height > 32768.
            {
                return Err("拼图过大 · Reduce the selection size".into());
            }
            let image =
                board::image(&self.render_area(r, doc)?.0).ok_or("Invalid selected image")?;
            layers.push((c, image));
        }
        let mut result = Scene::default();
        let mut x = 0.;
        let mut y = height;
        for (c, image) in layers {
            result.image(rect(x, y - c.h, c.w, c.h), &image, 0.);
            if self.horizontal { x += c.w } else { y -= c.h }
        }
        Ok((
            raster(pt(width, height), &result)?,
            selection.shift(self.win.frame().origin()),
        ))
    }
    pub(super) fn reflow(&mut self) {
        let Some(i) = self.doc.selected else { return };
        let Some(m) = self.doc.marks.get_mut(i).filter(|m| m.tool == Tool::Text) else {
            return;
        };
        let r = m.bounds();
        let px = self
            .area
            .map_rect(self.selection.unwrap_or(self.area), self.pixels);
        let width = r.w.max(m.font_size + 4.).min(px.w);
        let h = draw::label_extent(&m.text, m.font_size, width).y;
        let r = rect(r.x, r.top() - h, width, h).inside(px);
        m.start = r.origin();
        m.end = pt(r.right(), r.top());
    }
}
