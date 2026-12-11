//! The connected screens, as the Swift side reports them, and what they
//! mean for a picture: its size, where the screens meet, and which part of
//! it a thumbnail shows.
//!
//! macOS has a wallpaper per screen. Gloaming makes one picture for the
//! bounding box of all screens (as it does on GNOME, where the picture is
//! spanned), and the Swift side gives every screen its part.

use gloaming_scenes::size::{MAX, MIN, Screens};
use serde::{Deserialize, Serialize};

/// One screen: its place on the desktop in points, from the top left, and
/// how many pixels a point has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    /// The Swift side's number for the screen.
    pub id: u32,
    /// Left edge, in points.
    pub x: f64,
    /// Top edge, in points.
    pub y: f64,
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
    /// Pixels per point.
    pub scale: f64,
}

/// A screen's part of a picture, in pixels.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    /// The screen's [`Screen::id`].
    pub id: u32,
    /// Left edge, from the picture's left.
    pub x: u32,
    /// Top edge, from the picture's top.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

fn bounds(screens: &[Screen]) -> Option<(f64, f64, f64, f64)> {
    let min = |f: fn(&Screen) -> f64| screens.iter().map(f).reduce(f64::min);
    let max = |f: fn(&Screen) -> f64| screens.iter().map(f).reduce(f64::max);
    Some((
        min(|s| s.x)?,
        min(|s| s.y)?,
        max(|s| s.x + s.width)?,
        max(|s| s.y + s.height)?,
    ))
}

/// The screens as one desktop: the bounding box in device pixels (at the
/// scale of the sharpest screen), and where screens meet. `None` without
/// screens.
pub fn measure(screens: &[Screen]) -> Option<Screens> {
    let (x0, y0, x1, y1) = bounds(screens)?;
    let scale = screens.iter().map(|s| s.scale).fold(1.0, f64::max);
    let px = |v: f64| ((v * scale).round() as u32).clamp(MIN, MAX);
    let mut each = Vec::new();
    for s in screens {
        let own = |v: f64| ((v * s.scale).round() as u32).clamp(MIN, MAX);
        let size = (own(s.width), own(s.height));
        if !each.contains(&size) {
            each.push(size);
        }
    }
    let total = (x1 - x0).max(1.0);
    let mut dividers: Vec<f64> = screens
        .iter()
        .map(|s| s.x)
        .filter(|&x| x > x0)
        .map(|x| (x - x0) / total)
        .collect();
    dividers.sort_by(f64::total_cmp);
    dividers.dedup();
    Some(Screens {
        width: px(x1 - x0),
        height: px(y1 - y0),
        dividers,
        each,
        count: screens.len(),
    })
}

/// Each screen's part of a `width` x `height` picture made for these
/// screens.
pub fn parts(screens: &[Screen], width: u32, height: u32) -> Vec<Part> {
    let Some((x0, y0, x1, y1)) = bounds(screens) else {
        return Vec::new();
    };
    let (kx, ky) = (
        f64::from(width) / (x1 - x0).max(1.0),
        f64::from(height) / (y1 - y0).max(1.0),
    );
    screens
        .iter()
        .map(|s| {
            let x = (((s.x - x0) * kx).round() as u32).min(width.saturating_sub(1));
            let y = (((s.y - y0) * ky).round() as u32).min(height.saturating_sub(1));
            Part {
                id: s.id,
                x,
                y,
                width: ((s.width * kx).round() as u32).clamp(1, width - x),
                height: ((s.height * ky).round() as u32).clamp(1, height - y),
            }
        })
        .collect()
}

/// A line that changes when the screens are arranged differently: a
/// picture made for one arrangement is not the picture for another of the
/// same size. Empty for one screen.
pub fn layout(screens: &[Screen]) -> String {
    if screens.len() < 2 {
        return String::new();
    }
    let Some((x0, y0, ..)) = bounds(screens) else {
        return String::new();
    };
    let mut rects: Vec<String> = screens
        .iter()
        .map(|s| {
            format!(
                "{}x{}+{}+{}",
                s.width.round(),
                s.height.round(),
                (s.x - x0).round(),
                (s.y - y0).round()
            )
        })
        .collect();
    rects.sort();
    rects.join(",")
}

/// The shape of a gallery tile, width over height.
const TILE_ASPECT: f64 = 16.0 / 10.0;
/// About the widest a tile gets, in points.
const TILE_WIDTH: u32 = 280;

/// The part of a picture's width that belongs to the rightmost screen, from
/// where the screens meet (fractions of the width). One screen: all of it.
pub fn screen_crop(dividers: &[f64]) -> (f64, f64) {
    let left = dividers
        .iter()
        .copied()
        .filter(|d| (0.0..1.0).contains(d))
        .fold(0.0, f64::max);
    (left, 1.0)
}

/// How wide to render a thumbnail of a `width` x `height` wallpaper so the
/// part a tile shows (`crop`) has about as many pixels as the tile on a
/// screen with this scale factor. `None`: the whole picture is small
/// enough.
pub fn draft_width(width: u32, height: u32, crop: (f64, f64), scale: u32) -> Option<u32> {
    const STEP: u32 = 240;
    let tile = TILE_WIDTH * scale.max(1);
    // A tile shows a 16:10 slice of the part: render the picture that wide.
    let part = (crop.1 - crop.0).clamp(0.01, 1.0);
    let aspect = f64::from(width) * part / f64::from(height.max(1));
    let wanted = (f64::from(tile) * (aspect / TILE_ASPECT).max(1.0) / part).ceil() as u32;
    let draft = wanted.div_ceil(STEP) * STEP;
    Some(draft.max(2 * STEP)).filter(|&d| d < width)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: u32, x: f64, y: f64, width: f64, height: f64, scale: f64) -> Screen {
        Screen {
            id,
            x,
            y,
            width,
            height,
            scale,
        }
    }

    #[test]
    fn one_screen_is_its_own_size_in_pixels() {
        let laptop = [screen(1, 0.0, 0.0, 1728.0, 1117.0, 2.0)];
        let s = measure(&laptop).unwrap();
        assert_eq!((s.width, s.height, s.count), (3456, 2234, 1));
        assert_eq!(s.dividers, Vec::<f64>::new());
        assert_eq!(layout(&laptop), "");
        let parts = parts(&laptop, 3456, 2234);
        assert_eq!(
            (parts[0].x, parts[0].y, parts[0].width, parts[0].height),
            (0, 0, 3456, 2234)
        );
        assert_eq!(measure(&[]), None);
    }

    #[test]
    fn two_screens_side_by_side_share_one_picture() {
        let two = [
            screen(1, 0.0, 0.0, 1920.0, 1080.0, 2.0),
            screen(2, 1920.0, 0.0, 1920.0, 1080.0, 2.0),
        ];
        let s = measure(&two).unwrap();
        assert_eq!((s.width, s.height), (7680, 2160));
        assert_eq!(s.dividers, [0.5]);
        assert_eq!(s.each, [(3840, 2160)]);
        let parts = parts(&two, 7680, 2160);
        assert_eq!((parts[0].x, parts[0].width), (0, 3840));
        assert_eq!((parts[1].x, parts[1].width), (3840, 3840));
        // The other way round is another picture for each screen.
        let swapped = [
            screen(2, 0.0, 0.0, 1920.0, 1080.0, 2.0),
            screen(1, 1920.0, 0.0, 1920.0, 1080.0, 2.0),
        ];
        assert_eq!(layout(&two), layout(&swapped));
        let stacked = [
            screen(1, 0.0, 0.0, 1920.0, 1080.0, 2.0),
            screen(2, 0.0, 1080.0, 1920.0, 1080.0, 2.0),
        ];
        assert_ne!(layout(&two), layout(&stacked));
    }

    #[test]
    fn screens_of_different_sizes_get_their_place_in_the_box() {
        // A laptop under the left part of a wide screen above it.
        let mixed = [
            screen(1, 0.0, 1440.0, 1728.0, 1117.0, 2.0),
            screen(2, 0.0, 0.0, 3440.0, 1440.0, 1.0),
        ];
        let s = measure(&mixed).unwrap();
        assert_eq!((s.width, s.height), (6880, 5114));
        let parts = parts(&mixed, s.width, s.height);
        assert_eq!(
            (parts[0].x, parts[0].y, parts[0].width, parts[0].height),
            (0, 2880, 3456, 2234)
        );
        assert_eq!(
            (parts[1].x, parts[1].y, parts[1].width, parts[1].height),
            (0, 0, 6880, 2880)
        );
    }

    #[test]
    fn thumbnails_show_the_rightmost_screen_and_are_wide_enough() {
        assert_eq!(screen_crop(&[]), (0.0, 1.0));
        assert_eq!(screen_crop(&[0.6, 0.3, 1.0]), (0.6, 1.0));
        let wide = draft_width(7680, 2160, (0.5, 1.0), 2).unwrap();
        assert!((1200..=1440).contains(&wide), "{wide}");
        assert_eq!(draft_width(400, 250, (0.0, 1.0), 2), None);
    }
}
