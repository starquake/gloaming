//! Picture sizes: the connected screens' total, the usual ones, or custom.

use gtk::gdk;
use gtk::prelude::*;

/// Common sizes, widest desktops first, with what they are.
pub const POPULAR: [(u32, u32, &str); 10] = [
    (7680, 2160, "two 4K"),
    (5120, 1440, "two QHD"),
    (3840, 1080, "two Full HD"),
    (5120, 2880, "5K"),
    (3840, 2160, "4K"),
    (3440, 1440, "ultrawide"),
    (2560, 1440, "QHD"),
    (2560, 1600, "16:10"),
    (1920, 1200, "16:10"),
    (1920, 1080, "Full HD"),
];

/// One entry of the size list.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// All connected screens as one desktop.
    Screens,
    /// One of the connected screens on its own.
    Screen(u32, u32),
    Fixed(u32, u32, &'static str),
    Custom,
}

impl Choice {
    /// What the list shows.
    pub fn label(&self, screens: Option<&Screens>) -> String {
        match self {
            Choice::Screens => match screens {
                Some(s) if s.count > 1 => {
                    format!("{} · all screens", label(s.width, s.height))
                }
                Some(s) => format!("{} · this screen", label(s.width, s.height)),
                None => "Connected screens".to_owned(),
            },
            Choice::Screen(w, h) => format!("{} · one screen", label(*w, *h)),
            Choice::Fixed(w, h, what) => format!("{} · {what}", label(*w, *h)),
            Choice::Custom => "Custom".to_owned(),
        }
    }

    /// How the choice is remembered between runs: by what it is, not by its
    /// place in the list, which changes with the screens.
    pub fn name(&self) -> String {
        match self {
            Choice::Screens => "screens".to_owned(),
            Choice::Screen(w, h) | Choice::Fixed(w, h, _) => format!("{w}x{h}"),
            Choice::Custom => "custom".to_owned(),
        }
    }
}

/// The size list for these screens: the screens together, each different
/// screen on its own, the common sizes, and a size of your own.
pub fn choices(screens: Option<&Screens>) -> Vec<Choice> {
    let mut list = vec![Choice::Screens];
    if let Some(s) = screens {
        for &(w, h) in &s.each {
            if (w, h) != (s.width, s.height) {
                list.push(Choice::Screen(w, h));
            }
        }
    }
    list.extend(
        POPULAR
            .iter()
            .map(|&(w, h, what)| Choice::Fixed(w, h, what)),
    );
    list.push(Choice::Custom);
    list
}

/// The entry a remembered name stands for, if the list still has it.
pub fn find(list: &[Choice], name: &str) -> Option<usize> {
    list.iter().position(|c| c.name() == name)
}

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
    /// The size of each screen in device pixels, each different size once.
    pub each: Vec<(u32, u32)>,
    /// How many screens there are.
    pub count: usize,
}

/// Measure the connected screens: the bounding box of all monitors, in
/// device pixels. `None` when no monitor is known (no display).
pub fn screens() -> Option<Screens> {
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

/// Screens side by side from a description like `3840x2160+3840x2160`
/// (device pixels), for trying out screen changes without the hardware.
pub fn side_by_side(text: &str) -> Option<Screens> {
    let sizes: Vec<(u32, u32)> = text
        .trim()
        .split('+')
        .map(|part| {
            let (w, h) = part.trim().split_once('x')?;
            let (w, h): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
            ((MIN..=MAX).contains(&w) && (MIN..=MAX).contains(&h)).then_some((w, h))
        })
        .collect::<Option<_>>()?;
    let width: u32 = sizes.iter().map(|s| s.0).sum();
    let height = sizes.iter().map(|s| s.1).max()?;
    let mut dividers = Vec::new();
    let mut x = 0;
    for &(w, _) in &sizes[..sizes.len() - 1] {
        x += w;
        dividers.push(f64::from(x) / f64::from(width));
    }
    let mut each = Vec::new();
    for size in &sizes {
        if !each.contains(size) {
            each.push(*size);
        }
    }
    Some(Screens {
        width: width.min(MAX),
        height,
        dividers,
        each,
        count: sizes.len(),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn two_4k() -> Screens {
        Screens {
            width: 7680,
            height: 2160,
            dividers: vec![0.5],
            each: vec![(3840, 2160)],
            count: 2,
        }
    }

    #[test]
    fn the_list_offers_the_screens_and_the_common_sizes() {
        let screens = two_4k();
        let list = choices(Some(&screens));
        assert_eq!(list[0], Choice::Screens);
        assert_eq!(list[1], Choice::Screen(3840, 2160));
        assert_eq!(list[0].label(Some(&screens)), "7680 × 2160 · all screens");
        assert_eq!(list[1].label(Some(&screens)), "3840 × 2160 · one screen");
        assert!(list.contains(&Choice::Fixed(1920, 1080, "Full HD")));
        assert_eq!(list.last(), Some(&Choice::Custom));
    }

    #[test]
    fn one_screen_is_listed_once() {
        let screens = Screens {
            width: 2880,
            height: 1920,
            dividers: Vec::new(),
            each: vec![(2880, 1920)],
            count: 1,
        };
        let list = choices(Some(&screens));
        assert_eq!(list[0].label(Some(&screens)), "2880 × 1920 · this screen");
        assert!(matches!(list[1], Choice::Fixed(..)));
    }

    #[test]
    fn a_size_is_found_again_by_name() {
        let screens = two_4k();
        let list = choices(Some(&screens));
        assert_eq!(find(&list, "screens"), Some(0));
        assert_eq!(find(&list, "3840x2160"), Some(1));
        assert_eq!(find(&list, "custom"), Some(list.len() - 1));
        assert_eq!(find(&list, "1234x567"), None);
    }

    #[test]
    fn screens_from_a_description() {
        assert_eq!(side_by_side("3840x2160+3840x2160"), Some(two_4k()));
        let mixed = side_by_side("2880x1920 + 3840x2160\n").unwrap();
        assert_eq!((mixed.width, mixed.height, mixed.count), (6720, 2160, 2));
        assert_eq!(mixed.each, [(2880, 1920), (3840, 2160)]);
        assert_eq!(mixed.dividers, [2880.0 / 6720.0]);
        let one = side_by_side("2880x1920").unwrap();
        assert!(one.dividers.is_empty());
        assert_eq!(side_by_side("2"), None);
        assert_eq!(side_by_side("0x0"), None);
    }
}
