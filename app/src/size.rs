//! Picture sizes (`gloaming_scenes::size`), and the screens as GTK knows
//! them.

pub(crate) use gloaming_scenes::size::*;
use gtk::gdk;
use gtk::prelude::*;

/// Measure the connected screens: the bounding box of all monitors, in
/// device pixels. `None` when no monitor is known (no display).
pub(crate) fn screens() -> Option<Screens> {
    if let Some(fake) = crate::dev::fake_screens() {
        return Some(fake);
    }
    let monitors = gdk::Display::default()?.monitors();
    let mut rects = Vec::new();
    let mut each = Vec::new();
    let mut scale: f64 = 1.0;
    for monitor in monitors.iter::<gdk::Monitor>().flatten() {
        let g = monitor.geometry();
        rects.push((g.x(), g.y(), g.width(), g.height()));
        scale = scale.max(monitor.scale());
        let own = |v: i32| ((f64::from(v) * monitor.scale()).round() as u32).clamp(MIN, MAX);
        let size = (own(g.width()), own(g.height()));
        if !each.contains(&size) {
            each.push(size);
        }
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
        each,
        count: rects.len(),
    })
}
