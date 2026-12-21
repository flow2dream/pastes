//! A held shelf item is distinct from a transient screenshot. No window is
//! disposed on a failed return. Context menus never activate another Space.
use super::*;
use pastes::library::{Item, Kind, Remove, Target};
use std::time::{Duration, Instant};
pub struct Float {
    pub win: Window,
    pub data: Vec<u8>,
    pub original: Option<Item>,
    image: R<NSImage>,
    pub zoom: Zoom,
    selected: bool,
    drag: Option<(Point, Point)>,
    badge: Option<Instant>,
    pub closing: bool,
    pub dirty: bool,
}
impl Float {
    fn new(n: u64, bytes: Vec<u8>, original: Option<Item>, origin: Option<Rect>) -> Result<Self> {
        let image = board::image(&bytes).ok_or("Invalid floating image")?;
        let size = image.size();
        let screen = rr(ui::active_screen().visibleFrame());
        let r = if let Some(r) = origin {
            r.fit(pt(size.width, size.height), true)
        } else {
            rect(
                0.,
                0.,
                720_f64.min(screen.w - 36.),
                600_f64.min(screen.h - 36.),
            )
            .at(screen.center())
            .fit(pt(size.width, size.height), true)
        };
        let win = Window::new(Id::Floating(n), r.inset(-12.));
        win.panel.setLevel(NSFloatingWindowLevel);
        Ok(Self {
            win,
            data: bytes,
            original,
            image,
            zoom: Zoom::new(r),
            selected: false,
            drag: None,
            badge: None,
            closing: false,
            dirty: false,
        })
    }
    pub fn update(&mut self, data: Vec<u8>, p: &Prefs) -> Result<()> {
        self.image = board::image(&data).ok_or("Invalid edit")?;
        self.data = data;
        self.dirty = true;
        self.render(p);
        Ok(())
    }
    pub fn render(&self, p: &Prefs) {
        let mut s = Scene::default();
        let r = self.win.bounds().inset(12.);
        let radius = (r.w.min(r.h) * 0.075).min(18.);
        let t = Theme::current();
        let mut picture = Scene::default();
        picture.shadow(NAVY.a(0.4), 8., -3.);
        picture.border(r.inset(-1.5), radius + 1.5, WHITE.a(0.82), 2.);
        picture.pop();
        picture.image(r, &self.image, radius);
        self.win.view.set_artwork(picture);
        if self.selected {
            s.border(r.inset(-3.7), radius + 3.7, NAVY.a(0.85), 1.8);
            s.border(r.inset(-2.7), radius + 2.7, SUN, 2.8);
        }
        s.border(r.inset(-0.65), radius + 0.65, WHITE.a(0.88), 1.25);
        if self.badge.is_some() || self.closing {
            let z = self.zoom.scale;
            let label = if self.closing {
                p.l("正在保存…", "Saving…").to_owned()
            } else {
                let bound = if z <= self.zoom.minimum() + 1e-5 {
                    p.l("  最小", "  Min")
                } else if z >= 4. - 1e-5 {
                    p.l("  最大", "  Max")
                } else {
                    ""
                };
                format!("{:.0}%{bound}", z * 100.)
            };
            let width = r.w + 18.;
            let label = if draw::text_width(&label, 12.5, 0.34) + 20. <= width {
                label
            } else if self.closing {
                p.l("保存", "Save").to_string()
            } else {
                format!("{:.0}%", z * 100.)
            };
            let font = if width < 60. { 10. } else { 12.5 };
            let measured = draw::text_width(&label, font, 0.34);
            let symbol = width >= measured + 53. && r.h >= 16.;
            let w = (measured + if symbol { 53. } else { 18. }).min(width);
            let h = (r.h + 18.).min(34.);
            let b = rect(0., 0., w, h).at(pt(r.center().x, (r.y + 30.).min(r.center().y)));
            s.capsule(b, t.badge());
            let text = if symbol {
                s.medallion(
                    rect(b.x + 5., b.center().y - 12., 24., 24.),
                    if self.closing {
                        "square.and.arrow.down"
                    } else {
                        "magnifyingglass"
                    },
                );
                rect(b.x + 32., b.y, b.w - 42., b.h)
            } else {
                b
            };
            s.center(text, label, font, 0.34, if symbol { WHITE } else { SUN });
        }
        self.win.view.set(s)
    }
}
impl App {
    pub fn float_shelf(&mut self, key: &str) -> Result<()> {
        let item = self.item(key).ok_or("Item is not on the shelf")?;
        if item.kind == Kind::File {
            return Err("Only images and videos can float".into());
        }
        let path = self.media_path(&item)?;
        if !path.symlink_metadata()?.is_file() {
            return Err("Invalid file".into());
        }
        if item.kind == Kind::Movie {
            return self.open_movie(&path, true);
        }
        let from = self.shelf.card(key);
        let key = key.to_owned();
        let n = self.next();
        self.queue(
            true,
            move |s| {
                let data = std::fs::read(s.library.path(&key)?)?;
                board::decode(&data)?;
                s.library.take(&key)?;
                Ok(data)
            },
            move |a, r| match r {
                Ok(bytes) => {
                    let k = item.id.clone();
                    if let Err(e) = a.present_float(n, bytes, Some(item), None, from) {
                        a.edit_data(move |s| s.library.give_back(&k));
                        a.error(e)
                    }
                }
                Err(e) => a.error(e),
            },
        );
        Ok(())
    }
    pub fn present_float(
        &mut self,
        n: u64,
        data: Vec<u8>,
        item: Option<Item>,
        origin: Option<Rect>,
        from: Option<Rect>,
    ) -> Result<()> {
        let f = Float::new(n, data, item, origin)?;
        f.render(&self.prefs);
        if !self.prefs.isolated {
            if let Some(source) = from
                && self.shelf.win.visible()
                && !ui::reduce_motion()
            {
                self.fly(
                    f.image.clone(),
                    source,
                    f.win.frame().inset(12.),
                    false,
                    Some(n),
                )
            } else {
                f.win.show(false)
            }
        }
        self.floats.insert(n, f);
        Ok(())
    }
    pub fn deselect(&mut self) {
        for f in self.floats.values_mut() {
            if f.selected {
                f.selected = false;
                f.drag = None;
                f.badge = None;
                f.render(&self.prefs)
            }
        }
    }
    pub fn tick_floats(&mut self) {
        for f in self.floats.values_mut() {
            if f.badge
                .is_some_and(|t| t.elapsed() > Duration::from_millis(930))
            {
                f.badge = None;
                f.render(&self.prefs)
            }
        }
    }
    pub fn zoom(&mut self, n: u64, delta: f64, anchor: Point) -> bool {
        let Some(f) = self.floats.get_mut(&n) else {
            return false;
        };
        if !f.selected
            || f.closing
            || f.drag.is_some()
            || !delta.is_finite()
            || delta <= -1.
            || delta == 0.
        {
            return false;
        }
        let image = f.win.frame().inset(12.);
        let pivot = if image.contains(anchor) {
            anchor
        } else {
            image.center()
        };
        let target = f.zoom.changed(image, delta, pivot);
        if target.w > 0. && target.h > 0. {
            f.win.resize(target.inset(-12.));
            f.zoom.commit(f.win.frame().inset(12.));
            f.badge = Some(Instant::now());
            f.render(&self.prefs);
            return true;
        }
        false
    }
    pub fn float_input(&mut self, n: u64, k: Mouse, p: Point, _e: &NSEvent) -> Result<()> {
        let Some(window) = self.floats.get(&n).filter(|f| !f.closing) else {
            return Ok(());
        };
        let cursor = window.win.frame().origin() + p;
        if matches!(k, Mouse::Down | Mouse::Right) {
            self.deselect()
        }
        let f = self.floats.get_mut(&n).unwrap();
        let prefs = self.prefs.clone();
        match k {
            Mouse::Down => {
                f.selected = true;
                f.drag = Some((cursor, f.win.frame().origin()));
                f.render(&prefs);
                if !prefs.isolated {
                    ui::activate();
                    f.win.show(true);
                }
            }
            Mouse::Up => f.drag = None,
            Mouse::Drag => {
                if let Some((start, origin)) = f.drag {
                    f.win.panel.setFrameOrigin(np(origin + (cursor - start)));
                    f.zoom.rebase(f.win.frame().inset(12.));
                }
            }
            Mouse::Right => {
                // Selecting for a menu must not call activate or makeKeyAndOrderFront.
                f.selected = true;
                f.render(&prefs);
                self.menu(
                    Id::Floating(n),
                    vec![
                        (
                            prefs.l("关闭并挂回图片架", "Close and return to shelf"),
                            Cmd::Return,
                        ),
                        (prefs.l("销毁", "Destroy"), Cmd::Destroy),
                        ("", Cmd::Noop),
                        (prefs.l("编辑…", "Edit…"), Cmd::EditFloat),
                        (prefs.l("复制图片", "Copy image"), Cmd::CopyFloat),
                        (prefs.l("提取图片文字…", "Extract text…"), Cmd::ReadPicture),
                    ],
                    Some(cursor),
                );
            }
            _ => {}
        }
        Ok(())
    }
    pub fn float_command(&mut self, n: u64, cmd: Cmd) -> Result<()> {
        let Some(f) = self.floats.get_mut(&n) else {
            return Ok(());
        };
        if f.closing {
            return Ok(());
        }
        match cmd {
            Cmd::ReadPicture => {
                let data = f.data.clone();
                let placement = f.win.frame().inset(12.);
                self.select_picture(data, Some(placement))?
            }
            Cmd::CopyFloat => {
                self.board.write(&Payload::Image(f.data.clone()))?;
            }
            Cmd::EditFloat => {
                let data = f.data.clone();
                f.win.hide();
                if let Err(e) = self.edit_image(data, editor::Source::Float(n)) {
                    if let Some(f) = self.floats.get(&n)
                        && !self.prefs.isolated
                    {
                        f.win.show(false)
                    }
                    return Err(e);
                }
            }
            Cmd::Destroy | Cmd::Return => {
                let item = f.original.clone();
                let dirty = f.dirty;
                let destroy = cmd == Cmd::Destroy;
                if destroy && item.is_none() {
                    self.floats.remove(&n);
                    return Ok(());
                }
                let origin = f.win.frame().inset(12.);
                let data = if !destroy && (dirty || item.is_none()) {
                    f.data.clone()
                } else {
                    vec![]
                };
                let presentation_epoch = self.presentation_epoch;
                let limit = self.prefs.history;
                let title = self.prefs.l("截图.png", "Screenshot.png").to_owned();
                f.closing = true;
                f.render(&self.prefs);
                self.queue(
                    true,
                    move |s| match item {
                        None => s.save_image(&data, &title, Target::Snapshot, false, limit),
                        Some(i) if destroy => {
                            s.library.remove(&i.id, Remove::One)?;
                            Ok(i.id)
                        }
                        Some(i) if !dirty => {
                            s.library.give_back(&i.id)?;
                            Ok(i.id)
                        }
                        Some(i) => s.save_image(
                            &data,
                            &i.title,
                            Target::Overwrite {
                                key: i.id,
                                expected: i.digest,
                                returning: true,
                            },
                            false,
                            limit,
                        ),
                    },
                    move |a, r| match r {
                        Ok(key) => {
                            a.floats.remove(&n);
                            if !destroy {
                                a.enable_shelf();
                                if a.presentation_epoch == presentation_epoch {
                                    a.arrive(&key, Some(origin))
                                }
                            }
                        }
                        Err(e) => {
                            if let Some(f) = a.floats.get_mut(&n) {
                                f.closing = false;
                                f.render(&a.prefs)
                            }
                            a.error(e)
                        }
                    },
                );
            }
            _ => {}
        }
        Ok(())
    }
}
