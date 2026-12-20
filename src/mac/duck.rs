//! Artwork shared by the heads-up display and panels. Keep these out of the
//! screenshot / annotation export layers. Decode each pose at most once.
use super::*;
use std::cell::OnceCell;

pub const NAVY: Color = Color(0x17294b, 1.);
pub const SUN: Color = Color(0xffd547, 1.);
pub const AMBER: Color = Color(0xffaf22, 1.);

#[derive(Clone, Copy)]
pub enum Duck {
    Head,
    Wave,
    Wink,
    Look,
}

impl Duck {
    pub fn menu_image() -> R<NSImage> {
        // NSMenu uses the image's intrinsic point size. Keep a separate small
        // representation so the sizing of the panel and prompt art is stable.
        thread_local! {
            static MENU: R<NSImage> = {
                let icon=board::image(include_bytes!("../../assets/Duck/Head.png")).expect("duck menu icon");
                icon.setSize(NSSize::new(21.,16.));
                icon
            };
        }
        MENU.with(Clone::clone)
    }
    pub fn image(self) -> R<NSImage> {
        thread_local! {
            static POSES: [OnceCell<R<NSImage>>; 4] = const { [const { OnceCell::new() }; 4] };
        }
        POSES.with(|poses| {
            poses[self as usize]
                .get_or_init(|| {
                    let bytes: &[u8] = match self {
                        Self::Head => include_bytes!("../../assets/Duck/Head.png"),
                        Self::Wave => include_bytes!("../../assets/Duck/Wave.png"),
                        Self::Wink => include_bytes!("../../assets/Duck/Wink.png"),
                        Self::Look => include_bytes!("../../assets/Duck/Look.png"),
                    };
                    board::image(bytes).expect("embedded Pastes duck artwork")
                })
                .clone()
        })
    }
}
impl Scene {
    pub fn duck(&mut self, frame: Rect, pose: Duck) {
        let image = pose.image();
        let size = image.size();
        self.image(frame.fit(pt(size.width, size.height), true), &image, 0.);
    }
    // Amber is always paired with dark ink, even on a dark desktop.
    pub fn sunny(&mut self, frame: Rect, radius: f64, hot: bool) {
        let warm = if hot { AMBER } else { Color(0xffc427, 1.) };
        self.gradient(
            frame,
            radius,
            warm,
            if hot { SUN } else { Color(0xffe979, 1.) },
            90.,
        );
        self.border(
            frame.inset(0.4),
            (radius - 0.4).max(0.),
            Color(0xcf7a08, 0.41),
            0.8,
        );
    }
    pub fn medallion(&mut self, r: Rect, icon: &'static str) {
        self.sunny(r, r.h * 0.5, false);
        self.icon(r.inset(r.w * 0.235), icon, NAVY);
    }
    pub fn primary_button(&mut self, r: Rect, hot: bool) {
        let radius = (r.h * 0.5).min(14.);
        self.gradient(
            r,
            radius,
            if hot {
                Color(0x1235b6, 1.)
            } else {
                Color(0x2044d4, 1.)
            },
            if hot { BLUE } else { Color(0x286bf1, 1.) },
            78.,
        );
        self.border(r.inset(0.5), radius - 0.5, WHITE.a(0.26), 1.);
    }
}
