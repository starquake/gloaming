//! Picture sizes: the connected screens' total, the usual ones, or custom.

use gtk::gdk;
use gtk::prelude::*;

/// The fixed sizes offered after "Connected screens".
pub const FIXED: [(u32, u32); 3] = [(7680, 2160), (3840, 2160), (5120, 1440)];

/// The smallest and largest picture the size fields accept. The upper limit
/// is what a GPU texture can hold on common hardware.
pub const MIN: u32 = 64;
pub const MAX: u32 = 16384;

/// The connected screens as one desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Screens {
    /// Total size in device pixels.
    pub width: u32,
    pub height: u32,
    /// Where screens meet, as fractions of the width.
    pub dividers: Vec<f64>,
}

/// Measure the connected screens: the bounding box of all monitors, in
/// device pixels. `None` when no monitor is known (no display).
pub fn screens() -> Option<Screens> {
    let monitors = gdk::Display::default()?.monitors();
    let mut rects = Vec::new();
    let mut scale: f64 = 1.0;
    for monitor in monitors.iter::<gdk::Monitor>().flatten() {
        let g = monitor.geometry();
        rects.push((g.x(), g.y(), g.width(), g.height()));
        scale = scale.max(monitor.scale());
    }
    let x0 = rects.iter().map(|r| r.0).min()?;
    let y0 = rects.iter().map(|r| r.1).min()?;
    let x1 = rects.iter().map(|r| r.0 + r.2).max()?;
    let y1 = rects.iter().map(|r| r.1 + r.3).max()?;
    let total = f64::from(x1 - x0);
    let mut dividers: Vec<f64> = rects
        .iter()
        .map(|r| r.0)
        .filter(|&x| x > x0)
        .map(|x| f64::from(x - x0) / total)
        .collect();
    dividers.sort_by(f64::total_cmp);
    dividers.dedup();
    let px = |v: i32| ((f64::from(v) * scale).round() as u32).clamp(MIN, MAX);
    Some(Screens {
        width: px(x1 - x0),
        height: px(y1 - y0),
        dividers,
    })
}

/// Where the screens meet in a picture of a fixed size: in the middle when
/// it is wide enough to be two screens side by side.
pub fn dividers_for(width: u32, height: u32) -> Vec<f64> {
    if f64::from(width) / f64::from(height.max(1)) > 2.4 {
        vec![0.5]
    } else {
        Vec::new()
    }
}

pub fn label(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}
