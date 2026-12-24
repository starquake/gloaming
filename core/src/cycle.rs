//! Day cycles: a scene with a time of day (synthwave or planet) rendered for
//! every hour (and more often around sunrise and sunset), played by GNOME as
//! a timed slideshow that cross-fades from frame to frame. Ported from
//! `gnome-dynamic.py`.
//!
//! [`build`] renders the frames, the right half of each (for one screen, or
//! three and more), and the slideshow XML for both. Setting it as the
//! wallpaper is up to the caller (the CLI runs `gsettings`, the app writes the
//! settings itself).

use crate::metropolis;
use crate::pil::{self, Grain, Image};
use crate::planet;
use crate::save::{self, FileFormat};
use crate::synth;
use crate::{Cancel, Cancelled, RenderError};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// Sunrise and sunset synthgen uses without `--daylight` (about 06:45-19:30).
pub const DEFAULT_DAYLIGHT: (f64, f64) = (6.75, 19.5);
const DAY: i64 = 24 * 60;

/// Minutes after midnight to render: every hour, plus every `dense` minutes
/// around sunrise (from 1h45 before to 1h15 after) and sunset (1h before to
/// 1h30 after), which is when the sky changes.
pub fn frame_times(daylight: Option<(f64, f64)>, dense: u32) -> Vec<u32> {
    let mut times: Vec<i64> = (0..DAY).step_by(60).collect();
    if dense > 0 {
        let d = i64::from(dense);
        let (rise, set) = daylight.unwrap_or(DEFAULT_DAYLIGHT);
        for (a, b) in [(rise - 1.75, rise + 1.25), (set - 1.0, set + 1.5)] {
            let start = (a * 60.0 / f64::from(dense)).floor() as i64 * d;
            let end = (b * 60.0 / f64::from(dense)).ceil() as i64 * d;
            times.extend(
                (start..=end)
                    .step_by(dense as usize)
                    .filter(|t| (0..DAY).contains(t)),
            );
        }
    }
    times.sort_unstable();
    times.dedup();
    times.into_iter().map(|t| t as u32).collect()
}

/// The hour synthgen is given for a frame: `f"{minutes / 60:.6f}"`, so that a
/// frame is the same picture as `gloaming synth --hour` with that text.
///
/// # Panics
///
/// Only if a formatted number did not parse back, which cannot happen.
pub fn frame_hour(minutes: u32) -> f64 {
    format!("{:.6}", f64::from(minutes) / 60.0)
        .parse()
        .expect("formatted hour")
}

/// `HH:MM`.
pub fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The right half of a picture, for when only one screen is connected.
pub fn right_half(img: &Image) -> Image {
    let (w, h) = pil::size(img);
    pil::crop(img, (w - w / 2) as i32, 0, w as i32, h as i32)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn path_text(p: &Path) -> String {
    escape(&p.to_string_lossy())
}

// The XML declaration is not in gnome-dynamic.py. With it, GIO recognises the
// file as XML even without a .xml name, which is how the wallpaper portal
// stores it (~/.config/background), so GNOME Shell still plays it.
const XML_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

/// GNOME timed slideshow from `{minutes: file}`: each frame is shown from its
/// time and cross-fades into the next one during the last `fade` seconds.
pub fn slideshow_xml(frames: &BTreeMap<u32, PathBuf>, fade: f64) -> String {
    let times: Vec<u32> = frames.keys().copied().collect();
    let mut parts = vec![
        XML_HEAD.to_string(),
        "<background>".to_string(),
        "  <!-- Starts at midnight; GNOME repeats it every 24 hours. -->".to_string(),
        "  <starttime><year>2026</year><month>1</month><day>1</day>\
         <hour>0</hour><minute>0</minute><second>0</second></starttime>"
            .to_string(),
    ];
    for (i, &t) in times.iter().enumerate() {
        let nxt = times[(i + 1) % times.len()];
        let gap = (i64::from(nxt) - i64::from(t)).rem_euclid(DAY);
        let length = (if gap == 0 { DAY } else { gap } * 60) as f64;
        let f = fade.min(length / 2.0);
        let (a, b) = (path_text(&frames[&t]), path_text(&frames[&nxt]));
        parts.push(format!("  <!-- {} -->", clock(t)));
        parts.push(format!(
            "  <static><duration>{:.1}</duration><file>{a}</file></static>",
            length - f
        ));
        parts.push(format!(
            "  <transition type=\"overlay\"><duration>{f:.1}</duration>\
             <from>{a}</from><to>{b}</to></transition>"
        ));
    }
    parts.push("</background>\n".to_string());
    parts.join("\n")
}

/// Working hours to squeeze the day into (`--window`), and which part of the
/// day to play in them (`--story`, whole hours).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// Clock hour the window opens, 0 to 24 (8.5 is 08:30).
    pub start: f64,
    /// Clock hour the window closes, after `start`, at most 24.
    pub end: f64,
    /// First and last story hour played in the window, whole hours 0-24.
    pub story: (u32, u32),
}

/// What is wrong with the hours given to [`Window::parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowError {
    /// The text given to `option` is not hours such as `8-17` or `8:30-16:30`.
    Hours {
        /// `--window` or `--story`.
        option: &'static str,
        /// What was given.
        text: String,
    },
    /// The hours do not make a range from start to end within 0-24.
    Range,
}

impl std::fmt::Display for WindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WindowError::Hours { option, text } => write!(
                f,
                "{option}: expected e.g. 8-17 or 8:30-16:30, got {text:?}"
            ),
            WindowError::Range => f.write_str("--window/--story: need start < end within 0-24"),
        }
    }
}

impl std::error::Error for WindowError {}

impl Window {
    /// `--window 8-17` (or `8:30-16:30`) with `--story 6-22`.
    ///
    /// # Errors
    ///
    /// If either text is not two hours joined by `-`, or the hours are not a
    /// range within the day.
    pub fn parse(window: &str, story: &str) -> Result<Window, WindowError> {
        let (start, end) = parse_hours(window, "--window")?;
        let (s0, s1) = parse_hours(story, "--story")?;
        let (s0, s1) = (s0 as u32, s1 as u32);
        if !(0.0 <= start && start < end && end <= 24.0 && s0 < s1 && s1 <= 24) {
            return Err(WindowError::Range);
        }
        Ok(Window {
            start,
            end,
            story: (s0, s1),
        })
    }

    /// `0800-1700`: part of the file names.
    fn tag(&self) -> String {
        let hm = |h: f64| {
            format!(
                "{:02}{:02}",
                h as u32,
                ((h % 1.0) * 60.0).round_ties_even() as u32
            )
        };
        format!("{}-{}", hm(self.start), hm(self.end))
    }

    /// `8-17`, `8:30-16:30`: for the title.
    fn label(&self) -> String {
        let hm = |h: f64| {
            let m = ((h % 1.0) * 60.0).round_ties_even() as u32;
            if m == 0 {
                format!("{}", h as u32)
            } else {
                format!("{}:{m:02}", h as u32)
            }
        };
        format!("{}-{}", hm(self.start), hm(self.end))
    }
}

/// gnome-dynamic.py's `parse_hours`: `8-17`, `8:30-16:30`.
fn parse_hours(text: &str, what: &'static str) -> Result<(f64, f64), WindowError> {
    let bad = || WindowError::Hours {
        option: what,
        text: text.to_string(),
    };
    let parts: Vec<&str> = text.split('-').collect();
    let [a, b] = parts[..] else { return Err(bad()) };
    let num = |x: &str| {
        x.replace(":30", ".5")
            .replace(":00", "")
            .trim()
            .parse::<f64>()
            .map_err(|_| bad())
    };
    Ok((num(a)?, num(b)?))
}

/// Play story hours `story.0..story.1` between clock hours `start` and `end`,
/// using the whole-hour frames. The last story frame is held outside the
/// window, then fades back to the first one just before it opens again.
pub fn window_xml(frames: &BTreeMap<u32, PathBuf>, w: &Window, fade: f64) -> String {
    let (s0, s1) = w.story;
    let hours: Vec<u32> = (s0..=s1).collect();
    let step = (w.end - w.start) * 3600.0 / (hours.len() - 1) as f64; // seconds per story hour
    let fade = fade.min(step * 0.5);
    let rest = 24.0 * 3600.0 - (w.end - w.start) * 3600.0; // outside the window
    let back = 600.0f64.min(rest * 0.5); // fade back to sunrise
    let (hh, mm) = (
        w.start as u32,
        ((w.start % 1.0) * 60.0).round_ties_even() as u32,
    );
    let f = |h: u32| path_text(&frames[&((h % 24) * 60)]);
    let mut parts = vec![
        XML_HEAD.to_string(),
        "<background>".to_string(),
        format!("  <!-- Starts at {hh:02}:{mm:02} with story hour {s0}:00; repeats daily. -->"),
        format!(
            "  <starttime><year>2026</year><month>1</month><day>1</day>\
             <hour>{hh}</hour><minute>{mm}</minute><second>0</second></starttime>"
        ),
    ];
    for pair in hours.windows(2) {
        let (a, b) = (f(pair[0]), f(pair[1]));
        parts.push(format!(
            "  <static><duration>{:.1}</duration><file>{a}</file></static>",
            step - fade
        ));
        parts.push(format!(
            "  <transition type=\"overlay\"><duration>{fade:.1}</duration>\
             <from>{a}</from><to>{b}</to></transition>"
        ));
    }
    let (last, first) = (f(s1), f(s0));
    parts.push("  <!-- Window closed: hold the night until just before it opens again. -->".into());
    parts.push(format!(
        "  <static><duration>{:.1}</duration><file>{last}</file></static>",
        rest - back
    ));
    parts.push(format!(
        "  <transition type=\"overlay\"><duration>{back:.1}</duration>\
         <from>{last}</from><to>{first}</to></transition>"
    ));
    parts.push("</background>\n".into());
    parts.join("\n")
}

/// The entry for `~/.local/share/gnome-background-properties`, which lists
/// the slideshow in Settings > Appearance.
pub fn properties_xml(title: &str, xml_path: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE wallpapers SYSTEM "gnome-wp-list.dtd">
<wallpapers>
    <wallpaper deleted="false">
        <name>{}</name>
        <filename>{}</filename>
        <options>spanned</options>
    </wallpaper>
</wallpapers>
"#,
        escape(title),
        path_text(xml_path)
    )
}

/// `file://` URI of an absolute path, as Python's `Path.as_uri()` writes it.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            uri.push(b as char);
        } else {
            let _ = write!(uri, "%{b:02X}");
        }
    }
    uri
}

/// The scene of a day cycle: a generator with a time of day. Its `hour` is
/// ignored; every frame sets its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Scene {
    /// A synthwave picture.
    Synth(synth::Params),
    /// A planet seen from space.
    Planet(planet::Params),
    /// A city seen from above.
    Metropolis(metropolis::Params),
}

/// What a city's name says besides its seed: the style and the district,
/// each only when it is not the usual one.
fn city_parts(m: &metropolis::Params) -> impl Iterator<Item = &'static str> {
    let style = (m.style != metropolis::Style::default()).then(|| m.style.name());
    let district = (m.district != metropolis::District::default()).then(|| m.district.name());
    style.into_iter().chain(district)
}

impl Scene {
    /// Width and height of the frames.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Scene::Synth(s) => (s.width, s.height),
            Scene::Planet(p) => (p.width, p.height),
            Scene::Metropolis(m) => (m.width, m.height),
        }
    }

    /// The sun times the frames follow (`None`: the default ones).
    pub fn daylight(&self) -> Option<(f64, f64)> {
        match self {
            Scene::Synth(s) => s.daylight,
            Scene::Planet(p) => p.daylight,
            Scene::Metropolis(m) => m.daylight,
        }
    }

    /// The frame for `hour`.
    ///
    /// # Errors
    ///
    /// As the generator's `render`: cancelled, too small, or no cairo
    /// surface for this size.
    pub fn render(&self, hour: f64, cancel: &Cancel<'_>) -> Result<Image, RenderError> {
        match self {
            Scene::Synth(s) => synth::render(
                &synth::Params {
                    hour: Some(hour),
                    ..s.clone()
                },
                cancel,
            ),
            Scene::Planet(p) => planet::render(
                &planet::Params {
                    hour: Some(hour),
                    ..p.clone()
                },
                cancel,
            )
            .map(|(img, _)| img),
            Scene::Metropolis(m) => metropolis::render(
                &metropolis::Params {
                    hour: Some(hour),
                    ..m.clone()
                },
                cancel,
            )
            .map(|(img, _)| img),
        }
    }

    /// What Settings calls it, without the cycle: `Synthwave City 7`,
    /// `Planet Earth 7`.
    fn title(&self) -> String {
        match self {
            Scene::Synth(s) => {
                let pal = match s.palette_name() {
                    "synthwave" => String::new(),
                    name => format!(" {}", title_case(name)),
                };
                format!("Synthwave {}{pal} {}", title_case(s.theme.name()), s.seed)
            }
            Scene::Planet(p) => {
                let world = planet::resolve(p).world;
                let planet = if world.is_planet() { "Planet " } else { "" };
                format!("{planet}{} {}", world.title(), p.seed)
            }
            Scene::Metropolis(m) => {
                let mut name = "Metropolis".to_owned();
                for part in city_parts(m) {
                    let _ = write!(name, " {}", title_case(part));
                }
                format!("{name} {}", m.seed)
            }
        }
    }

    /// The settings the frames depend on, one line.
    fn settings_text(&self) -> String {
        let hm = |h: f64| clock((h * 60.0).round_ties_even() as u32);
        match self {
            Scene::Synth(s) => {
                let mut a = format!(
                    "--theme {} --seed {} --palette {} --sun-x {} --size {}x{}",
                    s.theme.name(),
                    s.seed,
                    s.palette_name(),
                    s.sun_x,
                    s.width,
                    s.height
                );
                if let Some((rise, set)) = s.daylight {
                    let _ = write!(a, " --daylight {}-{}", hm(rise), hm(set));
                }
                if s.car && matches!(s.theme, synth::Theme::Road | synth::Theme::Drive) {
                    a += " --car";
                }
                if !s.fx.is_empty() {
                    let names: Vec<&str> = s.fx.iter().map(synth::Fx::name).collect();
                    let _ = write!(a, " --fx {}", names.join(","));
                }
                if s.grain == Grain::Flat {
                    a += " --flat-grain";
                }
                a + "\n"
            }
            Scene::Planet(p) => {
                // What the seed picks is written out: the same picture.
                let picked = planet::resolve(p);
                let mut a = format!(
                    "planet --world {} --view {} --seed {} --clouds {} --size {}x{}",
                    picked.world.name(),
                    picked.view.name(),
                    p.seed,
                    p.clouds,
                    p.width,
                    p.height
                );
                if let Some((rise, set)) = p.daylight {
                    let _ = write!(a, " --daylight {}-{}", hm(rise), hm(set));
                }
                if !p.moon {
                    a += " --no-moon";
                }
                if !p.city_lights {
                    a += " --no-city-lights";
                }
                if picked.rings {
                    a += " --rings";
                }
                if p.grain == Grain::Flat {
                    a += " --flat-grain";
                }
                a + "\n"
            }
            Scene::Metropolis(m) => {
                let mut a = format!(
                    "metropolis --district {} --palette {} --seed {} --height {} --lights {} --glow {} --size {}x{}",
                    m.district.name(),
                    m.shared.map_or_else(
                        || {
                            m.palette
                                .unwrap_or_else(|| metropolis::seed_palette(m.seed))
                                .name()
                        },
                        |s| s.name
                    ),
                    m.seed,
                    m.height_scale,
                    m.lights,
                    m.glow,
                    m.width,
                    m.height
                );
                // Only when it is another: a cycle rendered before there were
                // styles is still the same.
                if m.style != metropolis::Style::default() {
                    let _ = write!(a, " --style {}", m.style.name());
                }
                if let Some((rise, set)) = m.daylight {
                    let _ = write!(a, " --daylight {}-{}", hm(rise), hm(set));
                }
                for (off, flag) in [
                    (!m.traffic, " --no-traffic"),
                    (!m.flying, " --no-flying"),
                    (!m.hyperloop, " --no-hyperloop"),
                    (m.grain == Grain::Flat, " --flat-grain"),
                ] {
                    if off {
                        a += flag;
                    }
                }
                if !m.fx.is_empty() {
                    let names: Vec<String> =
                        m.fx.iter()
                            .map(|f| match m.fx_amount[f as usize] {
                                a if (a - 1.0).abs() < 0.005 => f.name().to_owned(),
                                a => format!("{}={a:.2}", f.name()),
                            })
                            .collect();
                    let _ = write!(a, " --fx {}", names.join(","));
                }
                a + "\n"
            }
        }
    }
}

/// A day cycle to build.
#[derive(Clone, Debug)]
pub struct Cycle {
    /// What the frames show; its hour is replaced by each frame's.
    pub scene: Scene,
    /// Short name, used for the files (default from [`Cycle::default_name`]).
    pub name: String,
    /// Where the frames and XML go.
    pub dir: PathBuf,
    /// Extra frames every this many minutes around sunrise and sunset (0: off).
    pub dense: u32,
    /// Seconds of cross-fade into the next frame.
    pub fade: f64,
    /// Play the day within working hours instead of the real clock.
    pub window: Option<Window>,
    /// File format of the frames.
    pub format: FileFormat,
    /// Also make the right half of every frame, and a slideshow of those.
    pub right_half: bool,
    /// Frames rendered at the same time (each needs several hundred MB).
    pub jobs: usize,
    /// Render frames again even if they exist.
    pub force: bool,
    /// Finishes laid over every frame, each with its amount (see [`crate::finish`]).
    pub finish: Vec<(crate::finish::Finish, f64)>,
}

impl Cycle {
    /// `synthwave-<theme>[-<palette>]-<seed>`, `planet-<world>-<seed>`.
    pub fn default_name(scene: &Scene) -> String {
        match scene {
            Scene::Synth(s) => format!(
                "synthwave-{}{}-{}",
                s.theme.name(),
                palette_suffix(s.palette_name()),
                s.seed
            ),
            Scene::Planet(p) => {
                format!("planet-{}-{}", planet::resolve(p).world.name(), p.seed)
            }
            Scene::Metropolis(m) => {
                let mut name = "metropolis".to_owned();
                for part in city_parts(m) {
                    let _ = write!(name, "-{part}");
                }
                format!("{name}-{}", m.seed)
            }
        }
    }

    /// Cross-fade from minutes as `--fade` gives it (clamped to 0.1-59).
    pub fn fade_from_minutes(minutes: f64) -> f64 {
        minutes.clamp(0.1, 59.0) * 60.0
    }

    /// What Settings shows: `Synthwave City 7 (day cycle)`.
    pub fn title(&self) -> String {
        let label = match &self.window {
            Some(w) => format!(" ({})", w.label()),
            None => " (day cycle)".into(),
        };
        format!("{}{label}", self.scene.title())
    }

    /// Six hex digits that change with the scene's settings and its size.
    pub fn tag(&self) -> String {
        settings_tag(&self.settings_text())
    }

    /// The file of every frame, by minutes after midnight.
    pub fn frame_files(&self) -> BTreeMap<u32, PathBuf> {
        let tag = self.tag();
        let ext = self.format.extension();
        frame_times(self.scene.daylight(), self.dense)
            .into_iter()
            .map(|t| {
                let file = format!("{}-{:02}{:02}-{tag}.{ext}", self.name, t / 60, t % 60);
                (t, self.dir.join(file))
            })
            .collect()
    }

    /// The slideshow of whole pictures, if [`build`] has nothing left to
    /// do: every frame is there (and its right half, when asked for), made
    /// with these settings.
    pub fn built(&self) -> Option<PathBuf> {
        let stamp = std::fs::read_to_string(self.dir.join(".frame-settings")).ok()?;
        if stamp != self.settings_text() {
            return None;
        }
        let right_dir = self.dir.join("right");
        let complete = self.frame_files().values().all(|f| {
            f.exists()
                && (!self.right_half || f.file_name().is_some_and(|n| right_dir.join(n).exists()))
        });
        let name = match &self.window {
            Some(w) => format!("{}-{}", self.name, w.tag()),
            None => self.name.clone(),
        };
        let xml = self.dir.join(format!("{name}.xml"));
        (complete && xml.exists()).then_some(xml)
    }

    /// The scene settings the frames depend on, one line. Stored next to the
    /// frames, and hashed into their names.
    fn settings_text(&self) -> String {
        let mut text = self.scene.settings_text();
        if !self.finish.is_empty() {
            let names: Vec<String> = self
                .finish
                .iter()
                .map(|(f, amount)| format!("{}={amount:.2}", f.name()))
                .collect();
            text.push_str(" --finish ");
            text.push_str(&names.join(","));
        }
        text
    }
}

fn palette_suffix(name: &str) -> String {
    match name {
        "synthwave" => String::new(),
        name => format!("-{name}"),
    }
}

fn title_case(word: &str) -> String {
    let mut c = word.chars();
    c.next()
        .map_or_default(|f| f.to_uppercase().chain(c).collect())
}

/// Six hex digits from the settings (FNV-1a). GNOME keeps images in memory by
/// file name and does not notice when a file changes, so frames rendered with
/// other settings need new names to show up.
fn settings_tag(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:06x}", h & 0xff_ffff)
}

/// How far [`build`] got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Frames finished so far (rendered or already there).
    pub done: usize,
    /// Frames in the cycle.
    pub total: usize,
}

/// What [`build`] made.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    /// The slideshow of whole pictures (spanned over two screens).
    pub xml: PathBuf,
    /// The slideshow of right halves, if they were made.
    pub right_xml: Option<PathBuf>,
    /// File name stem for this cycle (with the window, if any).
    pub name: String,
    /// What Settings shows (see [`Cycle::title`]).
    pub title: String,
    /// Frames in the cycle.
    pub frames: usize,
    /// Frames rendered by this run; the others were already there.
    pub rendered: usize,
    /// Frames of this cycle that the new timeline no longer uses, deleted.
    pub removed: usize,
}

/// Why [`build`] stopped.
#[derive(Debug)]
pub enum Error {
    /// Reading or writing this file or folder failed.
    Io(PathBuf, io::Error),
    /// The build was cancelled.
    Cancelled,
    /// A frame could not be rendered (other than by cancelling).
    Render(RenderError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(p, e) => write!(f, "{}: {e}", p.display()),
            Error::Cancelled => Cancelled.fmt(f),
            Error::Render(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(_, e) => Some(e),
            Error::Render(e) => Some(e),
            Error::Cancelled => None,
        }
    }
}

impl From<Cancelled> for Error {
    fn from(_: Cancelled) -> Error {
        Error::Cancelled
    }
}

impl From<RenderError> for Error {
    fn from(e: RenderError) -> Error {
        match e {
            RenderError::Cancelled => Error::Cancelled,
            e => Error::Render(e),
        }
    }
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |e| Error::Io(path.to_path_buf(), e)
}

/// Write a small text file in one go, so GNOME never reads half of it.
fn write_atomic(path: &Path, text: &str) -> Result<(), Error> {
    let name = path.file_name().map_or_default(|n| n.to_string_lossy());
    let tmp = path.with_file_name(format!(".{name}.part"));
    std::fs::write(&tmp, text).map_err(io_at(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io_at(path))
}

/// `<name>-HHMM[-tag].png|jpg`: one of this cycle's frames (any settings).
fn is_frame_of(file: &str, name: &str) -> bool {
    let Some(rest) = file.strip_prefix(name).and_then(|r| r.strip_prefix('-')) else {
        return false;
    };
    let Some((stem, ext)) = rest.rsplit_once('.') else {
        return false;
    };
    if ext != "png" && ext != "jpg" {
        return false;
    }
    let (time, tag) = stem.split_once('-').unwrap_or((stem, ""));
    let digits = |s: &str, ok: fn(u8) -> bool| s.bytes().all(ok);
    matches!(time.len(), 2 | 4)
        && digits(time, |b| b.is_ascii_digit())
        && (tag.is_empty()
            || (tag.len() == 6 && digits(tag, |b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))))
}

/// Render the frames that are missing (or all with `force`), cut their right
/// halves, remove frames the timeline no longer uses, and write the slideshow
/// XML. Frames already rendered with the same settings are kept, so a second
/// run only rewrites the XML.
///
/// # Errors
///
/// [`Error::Io`] if a frame, the XML or the folder cannot be written (the
/// frames finished before stay), [`Error::Cancelled`] if `cancel` was set,
/// [`Error::Render`] if a frame cannot be rendered at this size.
///
/// # Panics
///
/// If a frame's render panicked: the panic is passed on.
pub fn build(
    c: &Cycle,
    cancel: &Cancel<'_>,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Built, Error> {
    let dir = &c.dir;
    std::fs::create_dir_all(dir).map_err(io_at(dir))?;
    let settings = c.settings_text();
    let frames = c.frame_files();
    let right_dir = dir.join("right");
    let right: BTreeMap<u32, PathBuf> = frames
        .iter()
        .map(|(&t, f)| {
            let name = f.file_name().expect("frame_files names every frame");
            (t, right_dir.join(name))
        })
        .collect();

    // Frames made with other settings are rendered again
    let stamp = dir.join(".frame-settings");
    let force = c.force || std::fs::read_to_string(&stamp).is_ok_and(|s| s != settings);
    if c.right_half {
        std::fs::create_dir_all(&right_dir).map_err(io_at(&right_dir))?;
    }
    let todo: Vec<u32> = frames
        .keys()
        .copied()
        .filter(|t| force || !frames[t].exists() || (c.right_half && !right[t].exists()))
        .collect();
    let total = frames.len();
    let done = AtomicUsize::new(total - todo.len());
    progress(Progress {
        done: done.load(Ordering::Relaxed),
        total,
    });

    // Render, a few frames at a time
    let next = AtomicUsize::new(0);
    let failure: Mutex<Option<Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..c.jobs.clamp(1, todo.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= todo.len()
                        || failure
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .is_some()
                    {
                        return;
                    }
                    let t = todo[i];
                    let result = (|| -> Result<(), Error> {
                        cancel.check()?;
                        let img = c.scene.render(frame_hour(t), cancel)?;
                        let img = crate::finish::apply(img, &c.finish, cancel)?;
                        save::save(&img, &frames[&t]).map_err(io_at(&frames[&t]))?;
                        if c.right_half {
                            save::save(&right_half(&img), &right[&t]).map_err(io_at(&right[&t]))?;
                        }
                        Ok(())
                    })();
                    match result {
                        Ok(()) => progress(Progress {
                            done: done.fetch_add(1, Ordering::Relaxed) + 1,
                            total,
                        }),
                        Err(e) => {
                            failure
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .get_or_insert(e);
                            return;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(e);
    }
    write_atomic(&stamp, &settings)?;

    // Remove this cycle's old frames that the new timeline no longer uses
    let keep: Vec<&PathBuf> = frames.values().collect();
    let mut removed = 0;
    for entry in std::fs::read_dir(dir).map_err(io_at(dir))?.flatten() {
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().into_owned();
        if is_frame_of(&file, &c.name) && !keep.contains(&&path) {
            std::fs::remove_file(&path).map_err(io_at(&path))?;
            removed += 1;
        }
    }
    if c.right_half {
        let keep: Vec<&PathBuf> = right.values().collect();
        for entry in std::fs::read_dir(&right_dir)
            .map_err(io_at(&right_dir))?
            .flatten()
        {
            let path = entry.path();
            if !keep.contains(&&path) {
                std::fs::remove_file(&path).map_err(io_at(&path))?;
            }
        }
    } else if right_dir.is_dir() {
        std::fs::remove_dir_all(&right_dir).map_err(io_at(&right_dir))?;
    }

    let (name, xml, right_text) = match &c.window {
        Some(w) => {
            let name = format!("{}-{}", c.name, w.tag());
            let xml = window_xml(&frames, w, c.fade);
            (name, xml, window_xml(&right, w, c.fade))
        }
        None => (
            c.name.clone(),
            slideshow_xml(&frames, c.fade),
            slideshow_xml(&right, c.fade),
        ),
    };
    let xml_path = dir.join(format!("{name}.xml"));
    write_atomic(&xml_path, &xml)?;
    // Not listed in Settings: used when one screen (or three) is connected
    let right_path = dir.join(format!("{name}-right.xml"));
    let right_xml = if c.right_half {
        write_atomic(&right_path, &right_text)?;
        Some(right_path)
    } else {
        let _ = std::fs::remove_file(&right_path);
        None
    };
    Ok(Built {
        xml: xml_path,
        right_xml,
        name,
        title: c.title(),
        frames: total,
        rendered: todo.len(),
        removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_times_like_the_script() {
        // gnome-dynamic.frame_times(parse_daylight("08:45-16:29"), 10)
        let want = [
            0, 60, 120, 180, 240, 300, 360, 420, 430, 440, 450, 460, 470, 480, 490, 500, 510, 520,
            530, 540, 550, 560, 570, 580, 590, 600, 660, 720, 780, 840, 900, 920, 930, 940, 950,
            960, 970, 980, 990, 1000, 1010, 1020, 1030, 1040, 1050, 1060, 1070, 1080, 1140, 1200,
            1260, 1320, 1380,
        ];
        let daylight = synth::parse_daylight("08:45-16:29").unwrap();
        assert_eq!(frame_times(Some(daylight), 10), want);
        assert_eq!(frame_times(None, 0).len(), 24);
        // frame_times(None, 15)[:12]
        assert_eq!(
            frame_times(None, 15)[..12],
            [0, 60, 120, 180, 240, 300, 315, 330, 345, 360, 375, 390]
        );
    }

    #[test]
    fn hours_are_rounded_to_six_decimals() {
        assert_eq!(frame_hour(10), 0.166_667);
        assert_eq!(frame_hour(990), 16.5);
    }

    #[test]
    fn slideshow_wraps_round_midnight() {
        let frames: BTreeMap<u32, PathBuf> =
            [(0, "/a/x&y.png"), (60, "/a/b.png"), (1380, "/a/c.png")]
                .into_iter()
                .map(|(t, p)| (t, PathBuf::from(p)))
                .collect();
        // gnome-dynamic.slideshow_xml(frames, 60.0), after our XML declaration
        let want = r#"<background>
  <!-- Starts at midnight; GNOME repeats it every 24 hours. -->
  <starttime><year>2026</year><month>1</month><day>1</day><hour>0</hour><minute>0</minute><second>0</second></starttime>
  <!-- 00:00 -->
  <static><duration>3540.0</duration><file>/a/x&amp;y.png</file></static>
  <transition type="overlay"><duration>60.0</duration><from>/a/x&amp;y.png</from><to>/a/b.png</to></transition>
  <!-- 01:00 -->
  <static><duration>79140.0</duration><file>/a/b.png</file></static>
  <transition type="overlay"><duration>60.0</duration><from>/a/b.png</from><to>/a/c.png</to></transition>
  <!-- 23:00 -->
  <static><duration>3540.0</duration><file>/a/c.png</file></static>
  <transition type="overlay"><duration>60.0</duration><from>/a/c.png</from><to>/a/x&amp;y.png</to></transition>
</background>
"#;
        let xml = slideshow_xml(&frames, 60.0);
        assert_eq!(xml, format!("{XML_HEAD}\n{want}"));
    }

    #[test]
    fn window_squeezes_the_story() {
        let frames: BTreeMap<u32, PathBuf> = (0..24)
            .map(|h| (h * 60, PathBuf::from(format!("/f/{h}.png"))))
            .collect();
        let w = Window::parse("8-17", "6-22").unwrap();
        assert_eq!(w.tag(), "0800-1700");
        assert_eq!(w.label(), "8-17");
        let xml = window_xml(&frames, &w, 60.0);
        // 9 hours for 16 story hours: 2025 s per story hour
        assert!(xml.contains("<static><duration>1965.0</duration><file>/f/6.png</file></static>"));
        assert!(xml.contains("<hour>8</hour><minute>0</minute>"));
        assert!(xml.contains("<from>/f/22.png</from><to>/f/6.png</to>"));
        assert_eq!(
            Window::parse("8:30-16:30", "6-22").unwrap().label(),
            "8:30-16:30"
        );
        assert!(Window::parse("17-8", "6-22").is_err());
    }

    #[test]
    fn names_and_uris() {
        let scene = Scene::Synth(synth::Params {
            theme: synth::Theme::Drive,
            palette: synth::Palette::Miami,
            seed: 13,
            ..synth::Params::default()
        });
        assert_eq!(Cycle::default_name(&scene), "synthwave-drive-miami-13");
        let world = Scene::Planet(planet::Params {
            world: Some(planet::World::Ice),
            seed: 4,
            ..planet::Params::default()
        });
        assert_eq!(Cycle::default_name(&world), "planet-ice-4");
        assert_eq!(
            file_uri(Path::new("/home/a b/ü.xml")),
            "file:///home/a%20b/%C3%BC.xml"
        );
        assert!(is_frame_of("city-0845-0a1b2c.jpg", "city"));
        assert!(is_frame_of("city-08.png", "city"));
        assert!(!is_frame_of("city-0845-0a1b2c.jpg", "cit"));
        assert!(!is_frame_of("city-right.xml", "city"));
        assert_eq!(settings_tag("x").len(), 6);
    }

    #[test]
    fn right_half_takes_the_right_side() {
        let data: Vec<u8> = (0..5u8).flat_map(|x| [x, x, x]).collect();
        let img = pil::from_bytes("RGB", 5, 1, &data);
        assert_eq!(pil::bytes(&right_half(&img)), [3, 3, 3, 4, 4, 4]);
    }
}
