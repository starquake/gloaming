//! A thumbnail for the gallery: a picture cut to a fixed, pleasant shape
//! (16:10) whatever the shape of the wallpaper, filling it the way
//! `ContentFit::Cover` would. Of a picture spanning several screens it shows
//! one screen's part, so the middle of the desktop (where two screens meet)
//! is not what the tile is about. It asks for a height that follows the width it
//! is given, so a grid of them reflows with the window.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// The shape of a tile, width over height.
const ASPECT: (i32, i32) = (16, 10);
/// The narrowest a tile gets, and the width it would like.
const MIN_WIDTH: i32 = 140;
const NATURAL_WIDTH: i32 = 220;

mod imp {
    use super::{ASPECT, MIN_WIDTH, NATURAL_WIDTH};
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};
    use std::cell::{Cell, RefCell};

    pub(crate) struct Thumb {
        pub(crate) texture: RefCell<Option<gdk::Texture>>,
        /// The part of the picture's width to show, as fractions.
        pub(crate) crop: Cell<(f64, f64)>,
    }

    impl Default for Thumb {
        fn default() -> Self {
            Thumb {
                texture: RefCell::default(),
                crop: Cell::new((0.0, 1.0)),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Thumb {
        const NAME: &'static str = "GloamingThumb";
        type Type = super::Thumb;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("thumb");
        }
    }

    impl ObjectImpl for Thumb {
        fn constructed(&self) {
            self.parent_constructed();
            // Rounded corners from the style also cut the picture.
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }
    }

    impl WidgetImpl for Thumb {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                (MIN_WIDTH, NATURAL_WIDTH, -1, -1)
            } else {
                let width = if for_size < 0 {
                    NATURAL_WIDTH
                } else {
                    for_size
                };
                let height = width * ASPECT.1 / ASPECT.0;
                (height, height, -1, -1)
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(texture) = self.texture.borrow().clone() else {
                return;
            };
            let widget = self.obj();
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            let (tw, th) = (
                texture.width().max(1) as f32,
                texture.height().max(1) as f32,
            );
            if w < 1.0 || h < 1.0 {
                return;
            }
            // Cover: the part to show fills the tile, the middle of it
            // shows; the rest of the picture falls outside and is cut off.
            let (left, right) = self.crop.get();
            let (x0, part) = (tw * left as f32, tw * (right - left).max(0.01) as f32);
            let scale = (w / part).max(h / th);
            let (dw, dh) = (tw * scale, th * scale);
            let x = (w - part * scale) / 2.0 - x0 * scale;
            snapshot.append_scaled_texture(
                &texture,
                gsk::ScalingFilter::Trilinear,
                &graphene::Rect::new(x, (h - dh) / 2.0, dw, dh),
            );
        }
    }
}

glib::wrapper! {
    pub(crate) struct Thumb(ObjectSubclass<imp::Thumb>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Thumb {
    fn default() -> Self {
        glib::Object::builder()
            .property("hexpand", true)
            .property("accessible-role", gtk::AccessibleRole::Img)
            .build()
    }
}

impl Thumb {
    pub(crate) fn set_texture(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
    }

    /// Show only this part of the picture's width (fractions).
    pub(crate) fn set_crop(&self, crop: (f64, f64)) {
        if self.imp().crop.replace(crop) != crop {
            self.queue_draw();
        }
    }
}

/// The part of a picture's width that belongs to the rightmost screen, from
/// where the screens meet (fractions of the width). One screen: all of it.
pub(crate) fn screen_crop(dividers: &[f64]) -> (f64, f64) {
    let left = dividers
        .iter()
        .copied()
        .filter(|d| (0.0..1.0).contains(d))
        .fold(0.0, f64::max);
    (left, 1.0)
}

/// How wide to render a thumbnail of a `width` x `height` wallpaper so
/// the part a tile shows (`crop`, see [`screen_crop`]) has about as many
/// pixels as the tile on a screen with this scale factor. `None`: the whole
/// picture is small enough.
pub(crate) fn draft_width(width: u32, height: u32, crop: (f64, f64), scale: i32) -> Option<u32> {
    const STEP: u32 = 240;
    let tile = (NATURAL_WIDTH as u32 + 60) * scale.max(1) as u32;
    // A tile shows a 16:10 slice of the part: render the picture that wide.
    let part = (crop.1 - crop.0).clamp(0.01, 1.0);
    let aspect = f64::from(width) * part / f64::from(height.max(1));
    let tile_aspect = f64::from(ASPECT.0) / f64::from(ASPECT.1);
    let wanted = (f64::from(tile) * (aspect / tile_aspect).max(1.0) / part).ceil() as u32;
    let draft = wanted.div_ceil(STEP) * STEP;
    Some(draft.max(2 * STEP)).filter(|&d| d < width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_are_rendered_wide_enough_for_the_slice_they_show() {
        const ALL: (f64, f64) = (0.0, 1.0);
        // Two 4K screens: the tile shows the right one, less than half.
        let wide = draft_width(7680, 2160, (0.5, 1.0), 2).unwrap();
        assert!((1200..=1440).contains(&wide), "{wide}");
        // A 16:10 screen: the tile shows all of it.
        assert_eq!(draft_width(2880, 1800, ALL, 1), Some(480));
        assert_eq!(draft_width(2880, 1800, ALL, 2), Some(720));
        // Smaller than a draft would be: the whole picture.
        assert_eq!(draft_width(400, 250, ALL, 2), None);
    }

    #[test]
    fn a_tile_shows_the_rightmost_screen() {
        assert_eq!(screen_crop(&[]), (0.0, 1.0));
        assert_eq!(screen_crop(&[0.5]), (0.5, 1.0));
        assert_eq!(screen_crop(&[0.25, 0.75]), (0.75, 1.0));
        // Unsorted, or nonsense at the edges.
        assert_eq!(screen_crop(&[0.6, 0.3, 1.0]), (0.6, 1.0));
    }
}
