//! The preview: one picture, scaled to fit with its aspect ratio kept, and
//! optional thin lines where the screens meet.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Preview {
        pub texture: RefCell<Option<gdk::Texture>>,
        /// Where screens meet, as fractions of the width.
        pub dividers: RefCell<Vec<f64>>,
        pub show_dividers: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Preview {
        const NAME: &'static str = "GloamingPreview";
        type Type = super::Preview;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Preview {}

    impl WidgetImpl for Preview {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            // Any size works; the picture is fitted into what the window gives.
            match orientation {
                gtk::Orientation::Horizontal => (240, 960, -1, -1),
                _ => (120, 400, -1, -1),
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(texture) = self.texture.borrow().clone() else {
                return;
            };
            let widget = self.obj();
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            let (tw, th) = (texture.width() as f32, texture.height() as f32);
            if w < 1.0 || h < 1.0 || tw < 1.0 || th < 1.0 {
                return;
            }
            let scale = (w / tw).min(h / th);
            let (dw, dh) = ((tw * scale).round(), (th * scale).round());
            let (x, y) = (((w - dw) / 2.0).floor(), ((h - dh) / 2.0).floor());
            // Trilinear: the picture is usually shown several times smaller
            // than it is, and thin neon lines shimmer without mipmaps.
            snapshot.append_scaled_texture(
                &texture,
                gsk::ScalingFilter::Trilinear,
                &graphene::Rect::new(x, y, dw, dh),
            );
            if self.show_dividers.get() {
                let dark = gdk::RGBA::new(0.0, 0.0, 0.0, 0.35);
                let light = gdk::RGBA::new(1.0, 1.0, 1.0, 0.75);
                for f in self.dividers.borrow().iter() {
                    let lx = (x + dw * *f as f32).round();
                    snapshot.append_color(&dark, &graphene::Rect::new(lx - 1.0, y, 3.0, dh));
                    snapshot.append_color(&light, &graphene::Rect::new(lx, y, 1.0, dh));
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Preview(ObjectSubclass<imp::Preview>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Preview {
    fn default() -> Self {
        glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .property("accessible-role", gtk::AccessibleRole::Img)
            .build()
    }
}

impl Preview {
    pub fn set_texture(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
    }

    pub fn has_texture(&self) -> bool {
        self.imp().texture.borrow().is_some()
    }

    /// Where the screens meet, as fractions of the picture's width.
    pub fn set_dividers(&self, dividers: Vec<f64>) {
        self.imp().dividers.replace(dividers);
        self.queue_draw();
    }

    pub fn set_show_dividers(&self, show: bool) {
        self.imp().show_dividers.set(show);
        self.queue_draw();
    }
}
