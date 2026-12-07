//! A thumbnail for the gallery: a picture cut to a fixed, pleasant shape
//! (16:10) whatever the shape of the wallpaper, filling it the way
//! `ContentFit::Cover` would. It asks for a height that follows the width it
//! is given, so a grid of them reflows with the window.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk};
use std::cell::RefCell;

/// The shape of a tile, width over height.
const ASPECT: (i32, i32) = (16, 10);
/// The narrowest a tile gets, and the width it would like.
const MIN_WIDTH: i32 = 140;
const NATURAL_WIDTH: i32 = 220;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Thumb {
        pub texture: RefCell<Option<gdk::Texture>>,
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
            match orientation {
                gtk::Orientation::Horizontal => (MIN_WIDTH, NATURAL_WIDTH, -1, -1),
                _ => {
                    let width = if for_size < 0 {
                        NATURAL_WIDTH
                    } else {
                        for_size
                    };
                    let height = width * ASPECT.1 / ASPECT.0;
                    (height, height, -1, -1)
                }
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
            // Cover: the picture fills the tile, the middle of it shows.
            let scale = (w / tw).max(h / th);
            let (dw, dh) = (tw * scale, th * scale);
            snapshot.append_scaled_texture(
                &texture,
                gsk::ScalingFilter::Trilinear,
                &graphene::Rect::new((w - dw) / 2.0, (h - dh) / 2.0, dw, dh),
            );
        }
    }
}

glib::wrapper! {
    pub struct Thumb(ObjectSubclass<imp::Thumb>)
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
    pub fn set_texture(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
    }

    pub fn has_texture(&self) -> bool {
        self.imp().texture.borrow().is_some()
    }
}

/// How wide to render a thumbnail of a `width` x `height` wallpaper so
/// the part a tile shows has about as many pixels as the tile on a screen
/// with this scale factor. `None`: the whole picture is small enough.
pub fn draft_width(width: u32, height: u32, scale: i32) -> Option<u32> {
    const STEP: u32 = 240;
    let tile = (NATURAL_WIDTH as u32 + 60) * scale.max(1) as u32;
    // A tile shows a 16:10 slice of a wider picture: render that wide.
    let aspect = f64::from(width) / f64::from(height.max(1));
    let tile_aspect = f64::from(ASPECT.0) / f64::from(ASPECT.1);
    let wanted = (f64::from(tile) * (aspect / tile_aspect).max(1.0)).ceil() as u32;
    let draft = wanted.div_ceil(STEP) * STEP;
    Some(draft.max(2 * STEP)).filter(|&d| d < width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_are_rendered_wide_enough_for_the_slice_they_show() {
        // Two 4K screens: the tile shows less than half the width.
        let wide = draft_width(7680, 2160, 2).unwrap();
        assert!((1200..=1440).contains(&wide), "{wide}");
        // A 16:10 screen: the tile shows all of it.
        assert_eq!(draft_width(2880, 1800, 1), Some(480));
        assert_eq!(draft_width(2880, 1800, 2), Some(720));
        // Smaller than a draft would be: the whole picture.
        assert_eq!(draft_width(400, 250, 2), None);
    }
}
