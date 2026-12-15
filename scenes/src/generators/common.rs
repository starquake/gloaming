//! Small pieces the generators' settings share.

use gloaming_core::palettes::{self, Shared};

/// "ridges" -> "Ridges".
pub fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "Ice Giant" for "ice-giant", "Lagoon" for "lagoon": what a list calls a
/// palette.
pub fn palette_title(name: &str) -> String {
    name.split('-')
        .map(title_case)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A generator's own palette names followed by those of the shared
/// palettes ([`gloaming_core::palettes`]): what its palette list, its
/// Surprise Me list and its `--palette` offer.
pub fn with_shared(own: impl IntoIterator<Item = &'static str>) -> Vec<&'static str> {
    own.into_iter().chain(palettes::names()).collect()
}

/// The shared palette a setting names, unless the generator has one of its
/// own by that name (`own`), which wins. No shared palette has a
/// generator's name, so this only makes sure of it.
pub fn shared_palette(name: &str, own: bool) -> Option<&'static Shared> {
    if own { None } else { palettes::shared(name) }
}

/// What a list shows for "let the seed choose".
pub const SEED_PICKS: &str = "The Seed Picks";

// --- Time of day ------------------------------------------------------------------

/// The shortest day in the Netherlands, as in `make-favorites.sh`.
const SHORTEST_DAY: (u32, u32) = (8 * 60 + 45, 16 * 60 + 29);

/// The time-of-day settings of a generator that has one. Stored flattened
/// into the generator's settings: `time_of_day`, `hour`, `custom_sun_times`,
/// `sunrise`, `sunset`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Clock {
    /// Off is the generator's classic light, which is not any hour.
    pub time_of_day: bool,
    /// The hour shown with `time_of_day`, 0-24 (16.5 is 16:30).
    pub hour: f64,
    /// Off uses the default sun times (about 06:45 and 19:30).
    pub custom_sun_times: bool,
    /// Minutes after midnight.
    pub sunrise: u32,
    /// Minutes after midnight, after `sunrise`.
    pub sunset: u32,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            time_of_day: false,
            hour: 16.5,
            custom_sun_times: false,
            sunrise: SHORTEST_DAY.0,
            sunset: SHORTEST_DAY.1,
        }
    }
}

impl Clock {
    /// The hour, if one is set.
    pub fn hour(&self) -> Option<f64> {
        self.time_of_day.then_some(self.hour)
    }

    /// The own sun times, whether or not an hour is set: a wallpaper that
    /// follows the clock uses them too.
    pub fn sun_times(&self) -> Option<(f64, f64)> {
        // Hours plus minutes over sixty, the way `--daylight 08:45-16:29` is
        // read, so the picture matches the command line to the last bit.
        let hours = |minutes: u32| f64::from(minutes / 60) + f64::from(minutes % 60) / 60.0;
        self.custom_sun_times
            .then(|| (hours(self.sunrise), hours(self.sunset)))
    }

    /// The sun times for a picture at the hour set (none without one).
    pub fn daylight(&self) -> Option<(f64, f64)> {
        self.sun_times().filter(|_| self.time_of_day)
    }

    /// The same at another hour.
    #[must_use]
    pub fn at(&self, hour: f64) -> Clock {
        Clock {
            time_of_day: true,
            hour,
            ..self.clone()
        }
    }
}

/// `HH:MM` for minutes after midnight, rounded to the minute.
pub fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{:02}:{:02}", m.div_euclid(60), m.rem_euclid(60))
}

/// Minutes after midnight from `HH:MM` or `HH`; `None` unless it is a time
/// of day.
pub fn parse_clock(text: &str) -> Option<f64> {
    let (h, m) = text.trim().split_once(':').unwrap_or((text.trim(), "0"));
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then(|| f64::from(h * 60 + m))
}

/// Under the Time of Day settings: where the hour comes from otherwise.
pub const TIME_HINT: &str =
    "With Live or Day Cycle chosen in the gallery, the wallpaper’s hour comes from the clock";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text() {
        assert_eq!(clock(525.0), "08:45");
        assert_eq!(parse_clock("16:29"), Some(989.0));
        assert_eq!(parse_clock(" 7 "), Some(420.0));
        assert_eq!(parse_clock("25:00"), None);
        assert_eq!(parse_clock("soon"), None);
    }

    #[test]
    fn sun_times_follow_the_switches() {
        let mut c = Clock {
            custom_sun_times: true,
            ..Clock::default()
        };
        assert_eq!(c.hour(), None);
        assert_eq!(c.daylight(), None, "no hour, no sun times for the picture");
        assert_eq!(c.sun_times(), Some((8.75, 16.0 + 29.0 / 60.0)));
        c = c.at(21.5);
        assert_eq!((c.hour(), c.daylight().is_some()), (Some(21.5), true));
    }
}
