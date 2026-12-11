//! Time of day (`--hour`, `--daylight`): sky colours, sun height, stars, the
//! moon and city lights follow the clock (`set_hour` and friends in synthgen).

use super::canvas::Must;
use super::{Colours, TimeOfDay};
use crate::pymath::{Rgb, hexc, lerp, lerp_col, py_mod, smoothstep};
use cairo::{Context, Operator, RadialGradient};
use std::f64::consts::PI;

/// One keyframe: hour, sky (top .. horizon), haze strength, star brightness,
/// sun height (in sun radii above the horizon; <= -1 is set), lit windows.
/// Sky `None` = the palette's own sky (the classic look, at 19:00).
#[derive(Clone, Copy, Debug)]
struct Key {
    hour: f64,
    sky: Option<[&'static str; 4]>,
    haze: f64,
    stars: f64,
    sun: f64,
    win: f64,
}

const fn key(
    hour: f64,
    sky: Option<[&'static str; 4]>,
    haze: f64,
    stars: f64,
    sun: f64,
    win: f64,
) -> Key {
    Key {
        hour,
        sky,
        haze,
        stars,
        sun,
        win,
    }
}

const TIME_KEYS: [Key; 11] = [
    key(
        0.0,
        Some(["#020107", "#05021a", "#0c0424", "#150732"]),
        0.10,
        1.0,
        -1.6,
        0.55,
    ),
    key(
        3.0,
        Some(["#010005", "#030113", "#08031d", "#0f0529"]),
        0.06,
        1.0,
        -1.6,
        0.15,
    ),
    key(
        5.0,
        Some(["#03021a", "#0a0a33", "#1a1450", "#2e1a5a"]),
        0.12,
        0.7,
        -1.3,
        0.25,
    ),
    key(
        6.5,
        Some(["#0b0d33", "#24205e", "#6a3478", "#c8506e"]),
        0.35,
        0.25,
        -0.25,
        0.35,
    ),
    key(
        8.0,
        Some(["#16245e", "#2e3a8a", "#7a4fa8", "#e87aa0"]),
        0.25,
        0.0,
        0.55,
        0.15,
    ),
    key(
        12.5,
        Some(["#1f2f78", "#3b4fae", "#8a72d0", "#f0a0d0"]),
        0.15,
        0.0,
        0.75,
        0.08,
    ),
    key(
        16.5,
        Some(["#1a2366", "#352d8a", "#9a4a9e", "#f08080"]),
        0.25,
        0.0,
        0.6,
        0.2,
    ),
    key(
        18.0,
        Some(["#0c0526", "#220a44", "#5a1060", "#8a1f62"]),
        0.35,
        0.15,
        0.5,
        0.6,
    ),
    key(19.0, None, 0.30, 1.0, 0.35, 1.0),
    key(
        20.0,
        Some(["#04010a", "#0e0220", "#200638", "#300946"]),
        0.22,
        1.0,
        -0.5,
        1.0,
    ),
    key(
        21.0,
        Some(["#030108", "#08021c", "#12042c", "#1c063a"]),
        0.12,
        1.0,
        -1.3,
        0.9,
    ),
];

/// `TIME_KEYS` re-timed around a real sunrise and sunset (hours, e.g. 8.75).
///
/// Dawn, morning, the golden hour, the classic look, dusk and nightfall all
/// move with the sun. A short day also keeps the sun low at noon: about half
/// as high on the shortest day as on the longest.
fn daylight_keys(sunrise: f64, sunset: f64) -> Vec<Key> {
    let [
        night0,
        deep,
        predawn,
        dawn,
        morning,
        noon,
        afternoon,
        golden,
        classic,
        dusk,
        night,
    ] = TIME_KEYS;
    let length = sunset - sunrise;
    let nh = lerp(0.45, 0.75, 1.0f64.min(0.0f64.max((length - 7.5) / 9.0))); // noon height
    let with_sun = |k: Key, hour: f64, sun: f64| Key { hour, sun, ..k };
    let keys = [
        night0,
        deep,
        with_sun(predawn, sunrise - 1.5, predawn.sun),
        with_sun(dawn, sunrise - 0.3, dawn.sun),
        with_sun(morning, sunrise + 0.9, 0.7 * nh),
        with_sun(noon, (sunrise + sunset) / 2.0, nh),
        with_sun(afternoon, sunset - 1.6, 0.8 * nh),
        with_sun(golden, sunset - 0.9, (classic.sun + 0.8 * nh) / 2.0),
        with_sun(classic, sunset - 0.4, classic.sun),
        with_sun(dusk, sunset + 0.3, dusk.sun),
        with_sun(night, sunset + 1.2, night.sun),
    ];
    // Keep them in order between 03:00 and midnight, whatever the times given
    let mut out = keys[..2].to_vec();
    for k in &keys[2..] {
        let h = 23.9f64.min(k.hour.max(out[out.len() - 1].hour + 0.05));
        out.push(Key { hour: h, ..*k });
    }
    out
}

/// `set_hour(hour, daylight)`: blend between the keyframes. Rewrites the
/// sky and sun colours in `cols` (which hold the palette's colours) and
/// returns the time-of-day values.
pub(super) fn set_hour(cols: &mut Colours, hour: f64, daylight: Option<(f64, f64)>) -> TimeOfDay {
    let mut hour = py_mod(hour, 24.0);
    let base = match daylight {
        None => TIME_KEYS.to_vec(),
        Some((rise, set)) => daylight_keys(rise, set),
    };
    let mut keys = base.clone();
    keys.push(Key {
        hour: base[0].hour + 24.0,
        ..base[0]
    });
    if hour < keys[0].hour {
        hour += 24.0;
    }
    let k = (0..keys.len() - 1)
        .filter(|&i| keys[i].hour <= hour)
        .max()
        .expect("a keyframe before the hour");
    let (k0, k1) = (keys[k], keys[k + 1]);
    let t = (hour - k0.hour) / (k1.hour - k0.hour);
    let own: Vec<Rgb> = cols.sky.iter().map(|(_, c)| *c).collect();
    let sky_of = |k: &Key| -> Vec<Rgb> {
        k.sky
            .map_or_else(|| own.clone(), |s| s.iter().map(|c| hexc(c)).collect())
    };
    let (sky0, sky1) = (sky_of(&k0), sky_of(&k1));
    cols.sky = [0.0, 0.35, 0.55, 0.62]
        .iter()
        .zip(sky0.iter().zip(&sky1))
        .map(|(&off, (a, b))| (off, lerp_col(*a, *b, t)))
        .collect();
    let haze = lerp(k0.haze, k1.haze, t);
    let stars = lerp(k0.stars, k1.stars, t);
    let sun = lerp(k0.sun, k1.sun, t);
    let win = lerp(k0.win, k1.win, t);
    // A high sun turns paler
    let pale = smoothstep(0.35, 0.9, sun) * 0.5;
    for c in [&mut cols.sun_top, &mut cols.sun_mid, &mut cols.sun_bottom] {
        *c = lerp_col(*c, [1.0, 0.96, 0.85], pale);
    }
    // The moon is up from soon after sunset until a while before sunrise
    let moon = match daylight {
        None => (20.5, 5.5),
        Some((rise, set)) => (set + 0.6, rise - 1.2),
    };
    TimeOfDay {
        hour: py_mod(hour, 24.0),
        haze,
        stars,
        sun,
        win,
        sun_vis: smoothstep(-1.0, -0.6, sun),
        moon,
    }
}

/// The moon crosses the other screen during the night window (rise, set).
/// Returns (x, y, radius, alpha), or `None` during the day.
pub(super) fn moon_position(
    hour: f64,
    w: f64,
    h: f64,
    horizon: f64,
    sun_xf: f64,
    window: (f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let (rise, set) = window;
    let length = py_mod(set - rise, 24.0);
    let d = py_mod(hour - rise, 24.0);
    if d > length {
        return None;
    }
    let m = d / length;
    let alpha = smoothstep(0.0, 0.08, m) * smoothstep(1.0, 0.92, m);
    let (x0, x1) = if sun_xf > 0.5 {
        (0.06, 0.42)
    } else {
        (0.58, 0.94)
    };
    let x = w * lerp(x0, x1, m);
    let y = horizon - h * (0.10 + 0.32 * (PI * m).sin());
    Some((x, y, 0.07 * h, alpha))
}

/// A pale crescent moon with a soft halo.
pub(super) fn draw_moon(b: &Context, g: &Context, mx: f64, my: f64, r: f64, alpha: f64) {
    let halo = RadialGradient::new(mx, my, r * 0.8, mx, my, r * 4.0);
    halo.add_color_stop_rgba(0.0, 0.85, 0.8, 1.0, 0.16 * alpha);
    halo.add_color_stop_rgba(1.0, 0.85, 0.8, 1.0, 0.0);
    b.set_source(&halo).must();
    b.paint().must();
    let face = hexc("#f4ecff");
    let crater = hexc("#b9a8e0");
    for (ctx, a) in [(b, alpha), (g, alpha * 0.7)] {
        ctx.push_group();
        ctx.set_source_rgb(face[0], face[1], face[2]);
        ctx.arc(mx, my, r, 0.0, 2.0 * PI);
        ctx.fill().must();
        ctx.set_source_rgba(crater[0], crater[1], crater[2], 0.18);
        for (cx, cy, cr) in [(-0.35, 0.2, 0.18), (-0.5, -0.25, 0.12), (-0.15, 0.55, 0.1)] {
            ctx.arc(mx + cx * r, my + cy * r, cr * r, 0.0, 2.0 * PI);
            ctx.fill().must();
        }
        ctx.set_operator(Operator::Clear);
        ctx.arc(mx + 0.4 * r, my - 0.2 * r, r * 0.9, 0.0, 2.0 * PI);
        ctx.fill().must();
        ctx.set_operator(Operator::Over);
        ctx.pop_group_to_source().must();
        ctx.paint_with_alpha(a).must();
    }
}

/// What is wrong with a `--daylight` text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DaylightError {
    /// Not two times joined by `-`; holds the text given.
    Format(String),
    /// Sunrise is not before sunset, or one is outside 03:30-23:00.
    Order,
}

impl std::fmt::Display for DaylightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DaylightError::Format(text) => write!(
                f,
                "--daylight: expected SUNRISE-SUNSET like 08:45-16:29, got {text:?}"
            ),
            DaylightError::Order => {
                f.write_str("--daylight: sunrise must come before sunset, between 03:30 and 23:00")
            }
        }
    }
}

impl std::error::Error for DaylightError {}

/// `parse_daylight("08:45-16:29")` = (8.75, 16.483…), with synthgen's checks.
///
/// # Errors
///
/// [`DaylightError::Format`] if the text is not two times such as `08:45`
/// or `7` joined by `-`, [`DaylightError::Order`] if they are not a sunrise
/// before a sunset between 03:30 and 23:00.
pub fn parse_daylight(text: &str) -> Result<(f64, f64), DaylightError> {
    let bad = || DaylightError::Format(text.to_string());
    let hours = |s: &str| -> Result<f64, DaylightError> {
        let (hh, mm) = s.trim().split_once(':').unwrap_or((s.trim(), ""));
        let hh: i64 = hh.parse().map_err(|_| bad())?;
        let mm: i64 = if mm.is_empty() {
            0
        } else {
            mm.parse().map_err(|_| bad())?
        };
        Ok(hh as f64 + mm as f64 / 60.0)
    };
    let parts: Vec<&str> = text.split('-').collect();
    let [rise, set] = parts[..] else {
        return Err(bad());
    };
    let (rise, set) = (hours(rise)?, hours(set)?);
    if !(3.5 < rise && rise < set && set < 23.0) {
        return Err(DaylightError::Order);
    }
    Ok((rise, set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_parsing() {
        assert_eq!(
            parse_daylight("08:45-16:29"),
            Ok((8.75, 16.0 + 29.0 / 60.0))
        );
        assert_eq!(parse_daylight("7-19"), Ok((7.0, 19.0)));
        assert!(parse_daylight("19:00-07:00").is_err());
        assert!(parse_daylight("nonsense").is_err());
    }
}
