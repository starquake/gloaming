//! The preview: one picture, either scaled to fit with its aspect ratio
//! kept, or at actual size (one picture pixel on one screen pixel) and
//! dragged around. Optional thin lines show where the screens meet.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// A press that moves less than this many pixels is a click, not a drag.
const CLICK_SLOP: f64 = 4.0;

type ZoomChanged = Box<dyn Fn(bool)>;

mod imp {
    use super::{CLICK_SLOP, ZoomChanged};
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk};
    use std::cell::{Cell, RefCell};

    pub(crate) struct Preview {
        pub(crate) texture: RefCell<Option<gdk::Texture>>,
        /// Size of the finished picture in pixels. The texture may be a
        /// smaller draft of it.
        pub(crate) picture_size: Cell<(u32, u32)>,
        /// Where screens meet, as fractions of the width.
        pub(crate) dividers: RefCell<Vec<f64>>,
        pub(crate) show_dividers: Cell<bool>,
        /// Actual size instead of fitted.
        pub(crate) zoom: Cell<bool>,
        /// The point of the picture in the middle of the view while zoomed,
        /// as fractions of its width and height.
        pub(crate) centre: Cell<(f64, f64)>,
        pub(crate) drag_start: Cell<(f64, f64)>,
        pub(crate) zoom_changed: RefCell<Option<ZoomChanged>>,
    }

    impl Default for Preview {
        fn default() -> Self {
            Preview {
                texture: RefCell::default(),
                picture_size: Cell::default(),
                dividers: RefCell::default(),
                show_dividers: Cell::default(),
                zoom: Cell::default(),
                centre: Cell::new((0.5, 0.5)),
                drag_start: Cell::default(),
                zoom_changed: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Preview {
        const NAME: &'static str = "GloamingPreview";
        type Type = super::Preview;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Preview {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_overflow(gtk::Overflow::Hidden);
            obj.set_cursor_from_name(Some("zoom-in"));

            // Drag to move the picture while zoomed; a click switches
            // between fitted and actual size at the point clicked.
            let drag = gtk::GestureDrag::new();
            drag.connect_drag_begin(glib::clone!(
                #[weak]
                obj,
                move |_, _, _| {
                    let imp = obj.imp();
                    imp.drag_start.set(imp.centre.get());
                    if imp.zoom.get() {
                        obj.set_cursor_from_name(Some("grabbing"));
                    }
                }
            ));
            drag.connect_drag_update(glib::clone!(
                #[weak]
                obj,
                move |_, dx, dy| {
                    let imp = obj.imp();
                    if !imp.zoom.get() {
                        return;
                    }
                    let (_, _, w, h) = imp.rect();
                    let (cx, cy) = imp.drag_start.get();
                    imp.centre
                        .set((cx - dx / f64::from(w), cy - dy / f64::from(h)));
                    obj.queue_draw();
                }
            ));
            drag.connect_drag_end(glib::clone!(
                #[weak]
                obj,
                move |gesture, dx, dy| {
                    let imp = obj.imp();
                    if dx.abs() < CLICK_SLOP && dy.abs() < CLICK_SLOP {
                        let at = gesture.start_point().map(|(px, py)| {
                            let (x, y, w, h) = imp.rect();
                            (
                                ((px - f64::from(x)) / f64::from(w)).clamp(0.0, 1.0),
                                ((py - f64::from(y)) / f64::from(h)).clamp(0.0, 1.0),
                            )
                        });
                        obj.set_zoom_at(!imp.zoom.get(), at);
                    } else {
                        // Keep the point that is actually in the middle, so
                        // the next drag starts from what is on screen.
                        imp.centre.set(imp.clamped_centre());
                    }
                    obj.update_cursor();
                }
            ));
            obj.add_controller(drag);
        }
    }

    impl Preview {
        /// Where the picture is drawn: x, y, width, height in widget
        /// coordinates.
        pub(crate) fn rect(&self) -> (f32, f32, f32, f32) {
            let widget = self.obj();
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            let (pw, ph) = self.picture_size.get();
            let (pw, ph) = (pw.max(1) as f32, ph.max(1) as f32);
            if self.zoom.get() {
                // One picture pixel on one screen pixel.
                let scale = widget.scale_factor().max(1) as f32;
                let (dw, dh) = (pw / scale, ph / scale);
                let (cx, cy) = self.clamped_centre_for(w, h, dw, dh);
                (
                    (w / 2.0 - cx as f32 * dw).round(),
                    (h / 2.0 - cy as f32 * dh).round(),
                    dw,
                    dh,
                )
            } else {
                let scale = (w / pw).min(h / ph);
                let (dw, dh) = ((pw * scale).round(), (ph * scale).round());
                (((w - dw) / 2.0).floor(), ((h - dh) / 2.0).floor(), dw, dh)
            }
        }

        /// The centre, moved so the view does not leave the picture; a
        /// picture smaller than the view is centred.
        fn clamped_centre_for(&self, w: f32, h: f32, dw: f32, dh: f32) -> (f64, f64) {
            let fit = |centre: f64, view: f32, size: f32| {
                let half = f64::from(view / size) / 2.0;
                if half >= 0.5 {
                    0.5
                } else {
                    centre.clamp(half, 1.0 - half)
                }
            };
            let (cx, cy) = self.centre.get();
            (fit(cx, w, dw), fit(cy, h, dh))
        }

        pub(crate) fn clamped_centre(&self) -> (f64, f64) {
            let widget = self.obj();
            let (pw, ph) = self.picture_size.get();
            let scale = widget.scale_factor().max(1) as f32;
            self.clamped_centre_for(
                widget.width() as f32,
                widget.height() as f32,
                pw.max(1) as f32 / scale,
                ph.max(1) as f32 / scale,
            )
        }
    }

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
            if widget.width() < 1 || widget.height() < 1 {
                return;
            }
            let (x, y, dw, dh) = self.rect();
            // Trilinear: fitted, the picture is usually shown smaller than
            // it is, and thin neon lines shimmer without mipmaps.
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
    pub(crate) struct Preview(ObjectSubclass<imp::Preview>)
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
    /// Show `texture` as a picture of `width` x `height` pixels. The texture
    /// may be smaller than that (a draft); it is scaled to the picture.
    pub(crate) fn set_picture(&self, texture: gdk::Texture, width: u32, height: u32) {
        self.imp().texture.replace(Some(texture));
        self.imp().picture_size.set((width, height));
        self.queue_draw();
    }

    pub(crate) fn has_picture(&self) -> bool {
        self.imp().texture.borrow().is_some()
    }

    /// Where the screens meet, as fractions of the picture's width.
    pub(crate) fn set_dividers(&self, dividers: Vec<f64>) {
        self.imp().dividers.replace(dividers);
        self.queue_draw();
    }

    pub(crate) fn set_show_dividers(&self, show: bool) {
        self.imp().show_dividers.set(show);
        self.queue_draw();
    }

    pub(crate) fn is_zoomed(&self) -> bool {
        self.imp().zoom.get()
    }

    /// Switch between fitted and actual size.
    pub(crate) fn set_zoom(&self, zoom: bool) {
        self.set_zoom_at(zoom, None);
    }

    /// Call `f` when the zoom is switched, by a click or by `set_zoom`.
    pub(crate) fn connect_zoom_changed(&self, f: impl Fn(bool) + 'static) {
        self.imp().zoom_changed.replace(Some(Box::new(f)));
    }

    /// Switch the zoom; `at` is the point of the picture to put in the
    /// middle of the view, as fractions of its size.
    fn set_zoom_at(&self, zoom: bool, at: Option<(f64, f64)>) {
        let imp = self.imp();
        if imp.zoom.get() == zoom {
            return;
        }
        imp.zoom.set(zoom);
        if let (true, Some(at)) = (zoom, at) {
            imp.centre.set(at);
        }
        self.update_cursor();
        self.queue_draw();
        if let Some(f) = imp.zoom_changed.borrow().as_ref() {
            f(zoom);
        }
    }

    fn update_cursor(&self) {
        self.set_cursor_from_name(Some(if self.is_zoomed() { "grab" } else { "zoom-in" }));
    }
}
