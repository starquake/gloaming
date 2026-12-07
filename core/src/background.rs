//! Rules for Gloaming as a background wallpaper generator
//! (`docs/background.md`): which size to render for the connected screens,
//! which moment of the day a live picture shows, when a new pick is due,
//! and which favourite comes next.
//!
//! Everything here is plain data in, plain data out. The application reads
//! the screens, the clock and its settings, and acts on the answers.

/// A live time-of-day picture is rendered anew every this many minutes.
pub const LIVE_MINUTES: u32 = 10;
/// The same in power-saver mode.
pub const SAVER_MINUTES: u32 = 60;
/// From this minute of the day on, tomorrow's day cycle is built ahead.
pub const EVENING: u32 = 20 * 60;

/// The size to render for the screens.
///
/// With `spanned` (GNOME's settings are reachable) one picture covers the
/// bounding box of all screens. Otherwise (the wallpaper portal) every
/// screen shows the same picture, so the largest screen decides.
pub fn native_size(bounding: (u32, u32), each: &[(u32, u32)], spanned: bool) -> (u32, u32) {
    if spanned {
        return bounding;
    }
    each.iter()
        .copied()
        // The first of the largest, so equal screens give a stable answer.
        .rev()
        .max_by_key(|&(w, h)| u64::from(w) * u64::from(h))
        .unwrap_or(bounding)
}

/// The minute of the day a live picture shows at `now` (minutes after
/// midnight): the start of the current ten minutes, or of the current hour
/// in power-saver mode.
pub fn live_slot(now: u32, power_saver: bool) -> u32 {
    let step = if power_saver {
        SAVER_MINUTES
    } else {
        LIVE_MINUTES
    };
    (now % (24 * 60)) / step * step
}

/// Whether a new pick is due: there is none yet, or the picks change daily
/// and the one there was made on another day.
pub fn pick_is_due(pick_day: Option<&str>, today: &str, daily: bool) -> bool {
    match pick_day {
        None => true,
        Some(day) => daily && day != today,
    }
}

/// Whether tomorrow's day cycle should be built now, so it is ready at
/// midnight.
pub fn build_ahead(now: u32, daily: bool, prerendered: bool) -> bool {
    daily && prerendered && now >= EVENING
}

/// The favourite after `last` among the ticked ones, going round. Without a
/// last one (or when it is no longer ticked) the first.
pub fn next_favourite<'a>(ticked: &'a [String], last: Option<&str>) -> Option<&'a str> {
    let first = ticked.first()?;
    let next = last
        .and_then(|last| ticked.iter().position(|t| t == last))
        .map(|i| &ticked[(i + 1) % ticked.len()])
        .unwrap_or(first);
    Some(next)
}

/// One of `all` that is allowed, chosen by `roll(n)` (a number below `n`).
/// An empty `allowed`, or one naming nothing in `all`, allows everything.
pub fn choose<'a>(
    all: &[&'a str],
    allowed: &[String],
    roll: &mut dyn FnMut(usize) -> usize,
) -> Option<&'a str> {
    let mut pool: Vec<&'a str> = all
        .iter()
        .copied()
        .filter(|name| allowed.iter().any(|a| a == name))
        .collect();
    if pool.is_empty() {
        pool = all.to_vec();
    }
    if pool.is_empty() {
        return None;
    }
    let n = pool.len();
    Some(pool[roll(n).min(n - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanned_takes_the_box_and_the_portal_the_largest_screen() {
        let each = [(2880, 1920), (3840, 2160)];
        assert_eq!(native_size((6720, 2160), &each, true), (6720, 2160));
        assert_eq!(native_size((6720, 2160), &each, false), (3840, 2160));
        // One screen: the same either way.
        assert_eq!(
            native_size((2880, 1920), &[(2880, 1920)], false),
            (2880, 1920)
        );
        // Nothing known about the screens: the box.
        assert_eq!(native_size((7680, 2160), &[], false), (7680, 2160));
        // Equal areas: the first listed.
        assert_eq!(
            native_size((1, 1), &[(1920, 1080), (1080, 1920)], false),
            (1920, 1080)
        );
    }

    #[test]
    fn live_pictures_follow_ten_minutes_or_the_hour() {
        assert_eq!(live_slot(16 * 60 + 37, false), 16 * 60 + 30);
        assert_eq!(live_slot(16 * 60 + 37, true), 16 * 60);
        assert_eq!(live_slot(0, false), 0);
        assert_eq!(live_slot(24 * 60 - 1, false), 23 * 60 + 50);
        assert_eq!(live_slot(24 * 60 + 5, false), 0);
    }

    #[test]
    fn picks_are_kept_unless_daily_on_a_new_day() {
        assert!(pick_is_due(None, "2026-12-07", false));
        assert!(!pick_is_due(Some("2026-12-06"), "2026-12-07", false));
        assert!(pick_is_due(Some("2026-12-06"), "2026-12-07", true));
        assert!(!pick_is_due(Some("2026-12-07"), "2026-12-07", true));
    }

    #[test]
    fn tomorrow_is_built_in_the_evening() {
        assert!(!build_ahead(19 * 60 + 59, true, true));
        assert!(build_ahead(20 * 60, true, true));
        assert!(!build_ahead(22 * 60, false, true));
        assert!(!build_ahead(22 * 60, true, false));
    }

    #[test]
    fn favourites_go_round() {
        let ticked: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(next_favourite(&ticked, None), Some("a"));
        assert_eq!(next_favourite(&ticked, Some("a")), Some("b"));
        assert_eq!(next_favourite(&ticked, Some("c")), Some("a"));
        // The last one was unticked since.
        assert_eq!(next_favourite(&ticked, Some("x")), Some("a"));
        assert_eq!(next_favourite(&[], Some("a")), None);
    }

    #[test]
    fn choices_stay_within_what_is_allowed() {
        let all = ["ridges", "road", "city"];
        let allowed: Vec<String> = ["city", "road", "gone"].map(String::from).to_vec();
        let mut seen = Vec::new();
        for i in 0..6 {
            seen.push(choose(&all, &allowed, &mut |n| i % n).unwrap());
        }
        assert!(seen.iter().all(|s| *s == "road" || *s == "city"));
        assert!(seen.contains(&"road") && seen.contains(&"city"));
        // Nothing ticked, or only names that no longer exist: everything.
        assert_eq!(choose(&all, &[], &mut |_| 0), Some("ridges"));
        assert_eq!(choose(&all, &["gone".to_owned()], &mut |_| 2), Some("city"));
        // A roll that is too high does not fall off the end.
        assert_eq!(choose(&all, &[], &mut |_| 99), Some("city"));
        assert_eq!(choose(&[], &[], &mut |_| 0), None);
    }
}
