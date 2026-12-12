//! `gloaming`: the Gloaming generators from the command line, with the
//! options of the Python scripts they were ported from (same names and
//! defaults).
//!
//! A command turns its options into the settings the applications store
//! (`gloaming_scenes`) and renders from those, so an option means the same
//! here as in the editor. What only the command line has is set on the
//! renderer's parameters afterwards: the flat grain of the test pictures,
//! the order of `--shapes`, cars on the ground without those in the air.

#![forbid(unsafe_code)]

use clap::{Args, Parser, Subcommand};
use gloaming_core::Cancel;
use gloaming_core::pil::Grain;
use gloaming_core::save;
use gloaming_core::synth::{self, FxSet, Palette, Theme};
use gloaming_core::{cycle, flow, git, metropolis, neon, planet, relief, topo, trip};
use gloaming_scenes::generators as scenes;
use gloaming_scenes::generators::common::Clock;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "gloaming",
    version,
    about = "Generate wallpapers for wide desktops"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Synthwave scenes: neon ridges, roads, skylines
    #[command(after_help = SYNTH_HELP)]
    Synth(SynthArgs),
    /// Psychedelic abstract pictures: swirling bands of colour
    #[command(after_help = TRIP_HELP)]
    Trip(TripArgs),
    /// Floating neon wireframe shapes over a shiny floor
    #[command(after_help = NEON_HELP)]
    Neon(NeonArgs),
    /// Thousands of fine glowing lines following invisible currents
    #[command(after_help = FLOW_HELP)]
    Flow(FlowArgs),
    /// A map of an invented landscape in glowing contour lines
    #[command(after_help = TOPO_HELP)]
    Topo(TopoArgs),
    /// A neon city at night seen from above, block after block
    #[command(after_help = METROPOLIS_HELP)]
    Metropolis(MetropolisArgs),
    /// Abstract surfaces in three dimensions: metal blocks, cut paper, stone
    #[command(after_help = RELIEF_HELP)]
    Relief(ReliefArgs),
    /// A planet seen from orbit: continents, clouds, city lights at night
    #[command(after_help = PLANET_HELP)]
    Planet(PlanetArgs),
    /// Your git history of the past year as a retrowave skyline
    #[command(visible_alias = "gitscape", after_help = GIT_HELP)]
    Git(GitArgs),
    /// A GNOME day-cycle wallpaper from a synthwave scene
    #[command(after_help = CYCLE_HELP)]
    Cycle(CycleArgs),
}

const SYNTH_HELP: &str = "\
Themes:
  ridges  layered neon wireframe ridges (abstract; the default)
  road    rolling wireframe dunes, smooth hills and a winding road into the sun
  city    neon skyline with lit windows over rippling water
  drive   city skyline over the dunes and the winding road
  all     render every theme with the same seed

Examples:
  gloaming synth --theme road --seed 7
  gloaming synth --theme all --seed 2       # one file per theme
  gloaming synth --sun-x 0.28               # sun on the left screen instead
  gloaming synth --palette ember            # synthwave, miami, vapor, ember, ice
  gloaming synth --size 5120x1440 -o out.png";

const TRIP_HELP: &str = "\
Styles:
  liquid    marbled swirls, like oil on water or a liquid light show
  plasma    soft rolling waves crossing each other
  mandala   flower-shaped rings around a centre (one per screen when mirrored)
  lava      blobs that melt into each other, like a lava lamp
  ripple    rings from several points running through each other
  tunnel    a twisting tunnel towards a vanishing point

Palettes: rainbow, acid, sunset, ocean, candy, neon, fire, or random (new
colours from the seed). Looks: bands (flat poster colours), tubes (shaded, 3D),
lines (black outlines), smooth (soft gradients).

--mirror x makes the right screen the mirror image of the left; xy also mirrors
top and bottom, which gives kaleidoscope-like figures.

Examples:
  gloaming trip --count 12            # twelve pictures
  gloaming trip --style mandala --palette acid --seed 7
  gloaming trip --size 3840x2160      # one 4K screen";

const NEON_HELP: &str = "\
Shapes: tetra, cube, octa, dodeca, icosa, pyramid, prism, crystal, cone,
cylinder, ball, ring.
Palettes: neon, acid, sunset, ice, candy, rainbow (default: the seed picks).

Some shapes get \"echoes\": larger, fainter copies around them, as if they are
vibrating. --echo 0 switches that off, --echo 1 gives every shape one.

Examples:
  gloaming neon --count 12            # twelve scenes
  gloaming neon --seed 7 --palette acid --objects 30
  gloaming neon --shapes cube,ball,ring
  gloaming neon --size 3840x2160      # one 4K screen";

const FLOW_HELP: &str = "\
Patterns:
  currents  winding currents that meet in bright bands and part into dark calm
  marble    lines that keep to their own level, like wood grain or map contours
  vortex    whirlpools: the lines spiral in towards a few bright eyes
  streams   long streams all running one way, rippling like hair in the wind
  magnet    poles like a magnet's: lines burst out of some and arc into others

Palettes: ember, frost, aurora, gold, orchid, pastel (default: the seed picks).

The lines follow a smooth field that the seed makes, in the shape --pattern
sets; where the field gathers them, they bunch together into bright bands.
--swirl sets how much the field turns: low gives long lazy streams, high
tight eddies.

Examples:
  gloaming flow --count 12            # twelve pictures
  gloaming flow --seed 7 --palette frost
  gloaming flow --pattern vortex --palette orchid --seed 5
  gloaming flow --lines 2 --swirl 0.5 --glow 1.5
  gloaming flow --size 3840x2160      # one 4K screen";

const PLANET_HELP: &str = "\
Worlds:
  earth   blue seas, green and brown land, snow on the peaks
  desert  rust and ochre under a thin pale sky, dry dark seabeds, few clouds
  ice     white-blue land and frozen seas, pale cyan sky
  ocean   almost all water with small islands, heavy cloud
  neon    deep violet seas, magenta and teal land, cyan city lights
  lava    black basalt with glowing cracks and seas of magma that light the night side
  gas     a gas giant: curling bands and oval storms in colours the seed picks
          (jovian, ice-giant or neon), about half with rings (--rings, --no-rings);
          no land, so no city lights
  sun     a star: granulation, sunspots, corona and prominences, in colours the seed
          picks (yellow, red-dwarf, blue-white or neon); it has no time of day
  moon    airless cratered rock in relief under a low sun (lunar, tan or icy)

Views:
  horizon a huge planet whose edge arcs across the lower part of the picture
  globe   the whole planet; on two screens side by side it stays on one of them

Without --world or --view the seed picks. --hour turns the sun around the
planet: noon lights the whole face, sunset leaves the left half lit, midnight
shows the city lights. Without --hour the light is late afternoon.

Examples:
  gloaming planet --count 8                  # eight planets
  gloaming planet --world earth --view horizon --seed 4127
  gloaming planet --world neon --view globe --hour 21
  gloaming planet --hour 16 --daylight 08:45-16:29 --clouds 0.6
  gloaming planet --size 3840x2160 -o planet.png";

const GIT_HELP: &str = "\
One building per week, oldest on the left, this week on the right with a
beacon. Its seven columns of windows are the days, Monday first, and every lit
window is one commit of that day, coloured by the repository it went into. A
week is as tall as its busiest day, so busy weeks are towers and quiet ones
are low.

Examples:
  gloaming git                          # repos under ~/src, the past 365 days
  gloaming git --root ~/code --days 180
  gloaming git --author someone@example.com -o city.png

Only commit dates and repository names are read; nothing leaves this machine.";

const CYCLE_HELP: &str = "\
Renders a frame for every hour, writes a GNOME timed slideshow that shows the
right frame for the time of day and cross-fades into the next one, and lists
it in Settings > Appearance. A second slideshow of the right halves is for one
screen (or three and more).

--dense N adds a frame every N minutes around sunrise and sunset, where the
sky changes fastest. --window squeezes the day into your working hours instead
of following the real clock. Frames already rendered with the same settings
are reused, so a second run only rewrites the slideshow.

Examples:
  gloaming cycle                              # city theme, seed 7
  gloaming cycle --theme drive --palette miami --activate
  gloaming cycle --daylight 08:45-16:29 --dense 10 --format jpg
  gloaming cycle --theme ridges --seed 2 --window 8-17";

/// Options every generator has.
#[derive(Args)]
struct Common {
    /// WxH
    #[arg(long, default_value = "7680x2160")]
    size: String,
    /// Random seed (default: random)
    #[arg(long, allow_negative_numbers = true)]
    seed: Option<i64>,
    /// Flat grey film grain instead of noise, as in the test pictures
    #[arg(long)]
    flat_grain: bool,
}

impl Common {
    fn grain(&self) -> Grain {
        if self.flat_grain {
            Grain::Flat
        } else {
            Grain::Random
        }
    }

    fn first_seed(&self) -> i64 {
        self.seed
            .unwrap_or_else(|| rand::random_range(0..1_000_000))
    }
}

/// The time-of-day settings for `--hour` and `--daylight`.
fn clock(hour: Option<f64>, daylight: Option<(f64, f64)>) -> Clock {
    // Sun times are stored in minutes, which is what `--daylight` gives.
    let minutes = |hours: f64| (hours * 60.0).round() as u32;
    let usual = Clock::default();
    Clock {
        time_of_day: hour.is_some(),
        hour: hour.unwrap_or(usual.hour),
        custom_sun_times: daylight.is_some(),
        sunrise: daylight.map_or(usual.sunrise, |(rise, _)| minutes(rise)),
        sunset: daylight.map_or(usual.sunset, |(_, set)| minutes(set)),
    }
}

/// The output file for one of `count` pictures, named as the Python scripts
/// tripgen.py and neongen.py named it: `{seed}` is replaced, and added before the extension when
/// several pictures are made and the name has no `{seed}`.
fn seeded_name(output: Option<&str>, default: &str, count: u32, seed: i64) -> String {
    let mut out = output.unwrap_or(default).to_string();
    if count > 1 && !out.contains("{seed}") {
        out = match out.rsplit_once('.') {
            Some((stem, ext)) => format!("{stem}-{{seed}}.{ext}"),
            None => format!("{out}-{{seed}}"),
        };
    }
    out.replace("{seed}", &seed.to_string())
}

#[derive(Args)]
struct TripArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Pattern
    #[arg(long, default_value = "random", value_parser = ["liquid", "plasma", "mandala", "lava", "ripple", "tunnel", "random"])]
    style: String,
    /// Colours: random = new colours from the seed; auto = the seed picks
    #[arg(long, default_value = "auto", value_parser = ["rainbow", "acid", "sunset", "ocean", "candy", "neon", "fire", "random", "auto"])]
    palette: String,
    /// How the bands are drawn
    #[arg(long, default_value = "random", value_parser = ["bands", "tubes", "lines", "smooth", "random"])]
    look: String,
    /// Mirror the left screen to the right (x), and also top to bottom (xy)
    #[arg(long, default_value = "random", value_parser = ["none", "x", "xy", "random"])]
    mirror: String,
    /// Output file (default trip-<seed>.png; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn trip(a: &TripArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::trip::Settings {
        style: a.style.clone(),
        palette: a.palette.clone(),
        look: a.look.clone(),
        mirror: a.mirror.clone(),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = trip::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = trip::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), "trip-{seed}.png", a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

#[derive(Args)]
struct NeonArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks)
    #[arg(long, value_parser = ["neon", "acid", "sunset", "ice", "candy", "rainbow"])]
    palette: Option<String>,
    /// How many shapes to try to fit
    #[arg(long, default_value_t = 22)]
    objects: u32,
    /// Only these shapes, comma-separated: tetra, cube, octa, icosa, dodeca, pyramid, prism,
    /// crystal, cone, cylinder, ball, ring
    #[arg(long, value_name = "LIST")]
    shapes: Option<String>,
    /// Share of the shapes that get echoes, 0-1
    #[arg(long, default_value_t = 0.3)]
    echo: f64,
    /// Output file (default neon-<seed>.png; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn neon(a: &NeonArgs) -> Result<(), String> {
    let shapes = a
        .shapes
        .as_deref()
        .map(neon::Shape::parse_list)
        .transpose()
        .map_err(|e| e.to_string())?;
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::neon::Settings {
        palette: a.palette.clone().unwrap_or_default(),
        objects: a.objects,
        echo: a.echo,
        shapes: Vec::new(),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = neon::Params {
            // In the order given, which the editor's list does not have.
            shapes: shapes.clone(),
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = neon::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), "neon-{seed}.png", a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

#[derive(Args)]
struct FlowArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks)
    #[arg(long, value_parser = ["ember", "frost", "aurora", "gold", "orchid", "pastel"])]
    palette: Option<String>,
    /// The shape the lines follow (see below)
    #[arg(long, default_value = "currents", value_parser = ["currents", "marble", "vortex", "streams", "magnet"])]
    pattern: String,
    /// How many lines, 0.25-2 (1 is the usual number)
    #[arg(long, default_value_t = 1.0, value_parser = in_range(flow::LINES))]
    lines: f64,
    /// How much the field turns, 0.3-2
    #[arg(long, default_value_t = 1.0, value_parser = in_range(flow::SWIRL))]
    swirl: f64,
    /// Strength of the glow, 0-1.5
    #[arg(long, default_value_t = 1.0, value_parser = in_range(flow::GLOW))]
    glow: f64,
    /// Output file (default flow-<seed>.png, or flow-<pattern>-<seed>.png for another pattern
    /// than currents; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

const TOPO_HELP: &str = "\
Terrains:
  range      a mountain range winding across the sheet, a lower one beside it
  islands    islands in open water
  highlands  high ground all over, cut by valleys, with a lake here and there

Palettes: neon, ember, glacier, forest, orchid, blueprint (default: the seed
picks).

The seed makes the land. The map has a line along every level and a brighter
one at every fifth, coloured by height; water is dark with a bright shore.
The sheet adds a grid, the summits with their heights in metres, and a scale
bar; --no-sheet leaves them off.

Examples:
  gloaming topo --count 12            # twelve maps
  gloaming topo --seed 7 --palette glacier
  gloaming topo --terrain islands --palette forest --seed 5
  gloaming topo --lines 2 --relief 0.5 --no-sheet
  gloaming topo --size 3840x2160      # one 4K screen";

#[derive(Args)]
struct TopoArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks)
    #[arg(long, value_parser = ["neon", "ember", "glacier", "forest", "orchid", "blueprint"])]
    palette: Option<String>,
    /// The kind of land (see below)
    #[arg(long, default_value = "range", value_parser = ["range", "islands", "highlands"])]
    terrain: String,
    /// How many contour lines, 0.5-2 (1 is the usual number)
    #[arg(long, default_value_t = 1.0, value_parser = in_range(topo::LINES))]
    lines: f64,
    /// How rough the land is, 0.4-2
    #[arg(long, default_value_t = 1.0, value_parser = in_range(topo::RELIEF))]
    relief: f64,
    /// Strength of the glow, 0-1.5
    #[arg(long, default_value_t = 1.0, value_parser = in_range(topo::GLOW))]
    glow: f64,
    /// Leave off the grid, the summits' heights and the scale bar
    #[arg(long)]
    no_sheet: bool,
    /// Output file (default topo-<seed>.png, or topo-<terrain>-<seed>.png for another terrain
    /// than range; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn topo(a: &TopoArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::topo::Settings {
        palette: a.palette.clone().unwrap_or_default(),
        terrain: a.terrain.clone(),
        lines: a.lines,
        relief: a.relief,
        glow: a.glow,
        sheet: !a.no_sheet,
    };
    let terrain = settings.terrain();
    let default_name = match terrain {
        topo::Terrain::Range => "topo-{seed}.png".to_owned(),
        other => format!("topo-{}-{{seed}}.png", other.name()),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = topo::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = topo::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), &default_name, a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

const METROPOLIS_HELP: &str = "\
Districts:
  downtown   clusters of towers with lower streets between them
  highrise   tall buildings all over
  harbour    a city on the water, with quays and bridges

Palettes: neon, ember, ice, toxic, sunset, mono (default: the seed picks).

The seed lays out the streets and puts a building on every lot. The city is
seen from above at an angle: dark glass with lit windows, neon along the
edges of some buildings, lamps at the crossings and cars in the streets, a
police car or a fire engine among them. More cars fly over the streets, and
a hyperloop runs in a glass tube over some of the avenues. There are boats
on the water, containers and cranes on the quays, a stadium or a power plant
on a large lot, screens on roofs, helicopters and an airship. --no-traffic
leaves out the cars and boats, --no-flying all that flies, --no-hyperloop
the hyperloop.

--hour sets the time of day: daylight on painted walls, a warm low sun,
the lit evening, and the small hours when most windows are dark and the
streets are nearly empty. Homes and offices keep their own hours. Without
--hour it is the classic night with every light on.

Examples:
  gloaming metropolis --count 12      # twelve cities
  gloaming metropolis --seed 7 --palette ice
  gloaming metropolis --district harbour --palette sunset --seed 5
  gloaming metropolis --height 1.5 --lights 0.9
  gloaming metropolis --size 3840x2160  # one 4K screen";

#[derive(Args)]
struct MetropolisArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks)
    #[arg(long, value_parser = ["neon", "ember", "ice", "toxic", "sunset", "mono"])]
    palette: Option<String>,
    /// The kind of city (see below)
    #[arg(long, default_value = "downtown", value_parser = ["downtown", "highrise", "harbour"])]
    district: String,
    /// How tall the towers are, 0.5-1.6 (1 is the usual height)
    #[arg(long, default_value_t = 1.0, value_parser = in_range(metropolis::HEIGHT))]
    height: f64,
    /// How many windows are lit, 0.1-1
    #[arg(long, default_value_t = 0.55, value_parser = in_range(metropolis::LIGHTS))]
    lights: f64,
    /// Strength of the glow, 0-1.5
    #[arg(long, default_value_t = 1.0, value_parser = in_range(metropolis::GLOW))]
    glow: f64,
    /// Leave the cars out of the streets
    #[arg(long)]
    no_traffic: bool,
    /// Time of day, 0-24 (16.5 = 16:30): daylight, dusk, the lit evening, the dark small
    /// hours (default: the classic night with every light on)
    #[arg(long)]
    hour: Option<f64>,
    /// With --hour: sun times to follow, e.g. 08:45-16:29 (default: ~06:45-19:30)
    #[arg(long)]
    daylight: Option<String>,
    /// Leave out the cars that fly over the streets
    #[arg(long)]
    no_flying: bool,
    /// Leave out the hyperloop and its trains
    #[arg(long)]
    no_hyperloop: bool,
    /// Output file (default metropolis-<seed>.png, or metropolis-<district>-<seed>.png for
    /// another district than downtown; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn metropolis(a: &MetropolisArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()
        .map_err(|e| e.to_string())?;
    let settings = scenes::metropolis::Settings {
        palette: a.palette.clone().unwrap_or_default(),
        district: a.district.clone(),
        height: a.height,
        lights: a.lights,
        glow: a.glow,
        traffic: !a.no_traffic,
        hyperloop: !a.no_hyperloop,
        clock: clock(a.hour, daylight),
    };
    let district = settings.district();
    let default_name = match district {
        metropolis::District::Downtown => "metropolis-{seed}.png".to_owned(),
        other => format!("metropolis-{}-{{seed}}.png", other.name()),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = metropolis::Params {
            // The editor has one switch for all that moves; here the cars
            // in the air have their own.
            flying: !a.no_flying,
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = metropolis::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), &default_name, a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

const RELIEF_HELP: &str = "\
Styles:
  blocks  a field of metal blocks of all heights, coloured light in the gaps
  paper   layers of cut paper with wavy edges and soft shadows
  facets  a wall of dark matte solids with flat facets
  stone   slabs of cracked stone, each tilted its own way
  hex     glossy hexagonal tiles at all heights, lit from two sides

Palettes: ember, ice, neon, gold, jade, mono (default: the seed picks).

The seed lays out the surface. It is lit by a key light and two coloured
lights from the sides, with soft shadows, haze and blur with distance.

Examples:
  gloaming relief --count 12            # twelve fields of blocks
  gloaming relief --style paper --palette ice --seed 7
  gloaming relief --style hex --depth 1.6 --glow 1.4
  gloaming relief --style stone --scale 0.7
  gloaming relief --size 3840x2160      # one 4K screen";

#[derive(Args)]
struct ReliefArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks)
    #[arg(long, value_parser = ["ember", "ice", "neon", "gold", "jade", "mono"])]
    palette: Option<String>,
    /// The kind of surface (see below)
    #[arg(long, default_value = "blocks", value_parser = ["blocks", "paper", "facets", "stone", "hex"])]
    style: String,
    /// How far the pieces rise and sink, 0.4-2 (1 is the usual)
    #[arg(long, default_value_t = 1.0, value_parser = in_range(relief::DEPTH))]
    depth: f64,
    /// The size of the pieces, 0.5-2
    #[arg(long, default_value_t = 1.0, value_parser = in_range(relief::SCALE))]
    scale: f64,
    /// Strength of the coloured light, 0-1.5
    #[arg(long, default_value_t = 1.0, value_parser = in_range(relief::GLOW))]
    glow: f64,
    /// Output file (default relief-<seed>.png, or relief-<style>-<seed>.png for another style
    /// than blocks; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn relief(a: &ReliefArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::relief::Settings {
        palette: a.palette.clone().unwrap_or_default(),
        style: a.style.clone(),
        depth: a.depth,
        scale: a.scale,
        glow: a.glow,
    };
    let style = settings.style();
    let default_name = match style {
        relief::Style::Blocks => "relief-{seed}.png".to_owned(),
        other => format!("relief-{}-{{seed}}.png", other.name()),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = relief::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = relief::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), &default_name, a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

/// A parser for a number between `lo` and `hi`.
fn in_range((lo, hi): (f64, f64)) -> impl Fn(&str) -> Result<f64, String> + Clone {
    move |text| {
        let v: f64 = text.parse().map_err(|_| format!("not a number: {text}"))?;
        if (lo..=hi).contains(&v) {
            Ok(v)
        } else {
            Err(format!("must be between {lo} and {hi}"))
        }
    }
}

fn flow(a: &FlowArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::flow::Settings {
        palette: a.palette.clone().unwrap_or_default(),
        pattern: a.pattern.clone(),
        lines: a.lines,
        swirl: a.swirl,
        glow: a.glow,
    };
    let pattern = settings.pattern();
    let default_name = match pattern {
        flow::Pattern::Currents => "flow-{seed}.png".to_owned(),
        other => format!("flow-{}-{{seed}}.png", other.name()),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = flow::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = flow::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        let out = seeded_name(a.output.as_deref(), &default_name, a.count, seed);
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

#[derive(Args)]
struct PlanetArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Kind of planet (default: the seed picks)
    #[arg(long, value_parser = ["earth", "desert", "ice", "ocean", "neon", "lava", "gas", "sun", "moon"])]
    world: Option<String>,
    /// Where the planet is (default: the seed picks)
    #[arg(long, value_parser = ["horizon", "globe"])]
    view: Option<String>,
    /// Time of day 0-24: the sun goes round the planet (default: late afternoon light)
    #[arg(long, allow_negative_numbers = true)]
    hour: Option<f64>,
    /// With --hour: sun times to follow, e.g. 08:45-16:29 (default: ~06:45-19:30)
    #[arg(long, value_name = "SUNRISE-SUNSET")]
    daylight: Option<String>,
    /// How much of the sky is cloud, 0-1 (the world adds or takes some)
    #[arg(long, default_value_t = planet::DEFAULT_CLOUDS)]
    clouds: f64,
    /// Leave out the moon
    #[arg(long = "no-moon")]
    no_moon: bool,
    /// Leave out the city lights on the night side
    #[arg(long = "no-city-lights")]
    no_city_lights: bool,
    /// Give a gas giant rings (default: the seed decides, about half)
    #[arg(long, conflicts_with = "no_rings")]
    rings: bool,
    /// No rings round a gas giant
    #[arg(long = "no-rings")]
    no_rings: bool,
    /// Output file (default planet-<world>-<seed>[-h<hour>].png; with --count, {seed} in the
    /// name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

fn planet(a: &PlanetArgs) -> Result<(), String> {
    if !(0.0..=1.0).contains(&a.clouds) {
        return Err("--clouds: expected a number from 0 to 1".into());
    }
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()
        .map_err(|e| e.to_string())?;
    let (width, height) = parse_size(&a.common.size)?;
    let settings = scenes::planet::Settings {
        world: a.world.clone().unwrap_or_default(),
        view: a.view.clone().unwrap_or_default(),
        clouds: a.clouds,
        moon: !a.no_moon,
        city_lights: !a.no_city_lights,
        rings: match (a.rings, a.no_rings) {
            (true, _) => "yes",
            (_, true) => "no",
            _ => "",
        }
        .to_owned(),
        clock: clock(a.hour, daylight),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = planet::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let world = planet::resolve(&p).world;
        // A sun shines the same at every hour: no hour in its name.
        let p = if world.has_time_of_day() || p.hour.is_none() {
            p
        } else {
            eprintln!(
                "gloaming: seed {seed} is a sun, which has no time of day; --hour is ignored"
            );
            planet::Params {
                hour: None,
                daylight: None,
                ..p
            }
        };
        let hour = p
            .hour
            .map_or(String::new(), |h| format!("-h{h:05.2}").replace(".00", ""));
        let default = format!("planet-{}-{{seed}}{hour}.png", world.name());
        let out = seeded_name(a.output.as_deref(), &default, a.count, seed);
        let (img, what) = planet::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, seed {seed}: {what})");
    }
    Ok(())
}

#[derive(Args)]
struct GitArgs {
    /// Folder to search for repositories
    #[arg(long, default_value = "~/src")]
    root: String,
    /// How deep to search
    #[arg(long, default_value_t = 8)]
    depth: u32,
    /// Author e-mail (default: git config user.email)
    #[arg(long)]
    author: Option<String>,
    /// How far back, in days
    #[arg(long, default_value_t = 365, value_parser = clap::value_parser!(u32).range(1..))]
    days: u32,
    /// WxH
    #[arg(long, default_value = "7680x2160")]
    size: String,
    /// Leave out the repository names at the bottom
    #[arg(long = "no-legend")]
    no_legend: bool,
    /// Output file
    #[arg(short, long, default_value = "gitscape.png")]
    output: String,
    /// Flat grey film grain instead of noise, as in the test pictures
    #[arg(long)]
    flat_grain: bool,
}

/// `~` and `~/…` to the home folder, as `Path.expanduser` does.
fn expand_home(path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix('~'), home) {
        (Some(""), Some(h)) => h,
        (Some(rest), Some(h)) if rest.starts_with('/') => h.join(&rest[1..]),
        _ => PathBuf::from(path),
    }
}

fn gitscape(a: &GitArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.size)?;
    let author = match &a.author {
        Some(author) => author.clone(),
        None => std::process::Command::new("git")
            .args(["config", "--global", "user.email"])
            .output()
            .map_or_default(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()),
    };
    if author.is_empty() {
        return Err("No author: set git config user.email or pass --author".into());
    }
    let today = chrono::Local::now().date_naive();
    let since = today - chrono::Days::new(u64::from(a.days - 1));
    let days = git::collect(&expand_home(&a.root), &author, since, a.depth)
        .map_err(|e| format!("running git: {e}"))?;
    let p = git::Params {
        width,
        height,
        today,
        span: a.days,
        legend: !a.no_legend,
        grain: if a.flat_grain {
            Grain::Flat
        } else {
            Grain::Random
        },
    };
    let img = git::render(&p, &days, &Cancel::NEVER).map_err(|e| e.to_string())?;
    let out = &a.output;
    save::save(&img, &PathBuf::from(out)).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out} ({width}x{height}: {} commits on {} days, {} repositories)",
        days.commit_count(),
        days.day_count(),
        days.repo_count()
    );
    Ok(())
}

#[derive(Args)]
struct CycleArgs {
    /// What to draw
    #[arg(long, default_value = "city", value_parser = ["ridges", "road", "city", "drive"])]
    theme: String,
    /// Random seed
    #[arg(long, default_value_t = 7, allow_negative_numbers = true)]
    seed: i64,
    /// Colour scheme
    #[arg(long, default_value = "synthwave", value_parser = ["synthwave", "miami", "vapor", "ember", "ice"])]
    palette: String,
    /// Sun position as a fraction of the width
    #[arg(long = "sun-x", default_value_t = 0.72, allow_negative_numbers = true)]
    sun_x: f64,
    /// WxH
    #[arg(long, default_value = "7680x2160")]
    size: String,
    /// Follow these sun times, e.g. 08:45-16:29 (default: ~06:45-19:30)
    #[arg(long, value_name = "SUNRISE-SUNSET")]
    daylight: Option<String>,
    /// Add a car on the road (road and drive themes)
    #[arg(long)]
    car: bool,
    /// Extras, comma-separated or 'all' (see gloaming synth --help)
    #[arg(long, default_value = "", value_name = "LIST")]
    fx: String,
    /// Extra frames every MINUTES around sunrise and sunset (0: off)
    #[arg(long, default_value_t = 0, value_name = "MINUTES")]
    dense: u32,
    /// Frame format; jpg is ~7x smaller
    #[arg(long, default_value = "png", value_parser = ["png", "jpg"])]
    format: String,
    /// Short name (default synthwave-<theme>[-<palette>]-<seed>)
    #[arg(long)]
    name: Option<String>,
    /// Where to put frames and XML (default ~/Pictures/Wallpapers/Generated/dynamic/<name>)
    #[arg(long)]
    dir: Option<String>,
    /// Play the day within these clock hours, e.g. 8-17 (default: the real 24-hour clock)
    #[arg(long)]
    window: Option<String>,
    /// With --window: which part of the day to play (default: sunrise to moonrise)
    #[arg(long, default_value = "6-22")]
    story: String,
    /// Minutes of cross-fade into the next frame (longer fades show two suns at once)
    #[arg(long, default_value_t = 1.0)]
    fade: f64,
    /// Frames rendered in parallel; each needs several hundred MB of memory
    #[arg(long, default_value_t = 2)]
    jobs: usize,
    /// Render frames again even if they exist
    #[arg(long)]
    force: bool,
    /// Do not make the single-screen version (the right half of every frame)
    #[arg(long = "no-right-half")]
    no_right_half: bool,
    /// Also set it as the current wallpaper (spanned) with gsettings
    #[arg(long)]
    activate: bool,
    /// Flat grey film grain instead of noise, as in the test pictures
    #[arg(long)]
    flat_grain: bool,
}

fn day_cycle(a: &CycleArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.size)?;
    let scene = synth::Params {
        width,
        height,
        seed: a.seed,
        sun_x: a.sun_x,
        theme: Theme::from_name(&a.theme).expect("clap accepts only theme names"),
        palette: Palette::from_name(&a.palette).expect("clap accepts only palette names"),
        hour: None,
        daylight: a
            .daylight
            .as_deref()
            .map(synth::parse_daylight)
            .transpose()
            .map_err(|e| e.to_string())?,
        car: a.car,
        fx: FxSet::parse(&a.fx).map_err(|e| e.to_string())?,
        grain: if a.flat_grain {
            Grain::Flat
        } else {
            Grain::Random
        },
    };
    let window = a
        .window
        .as_deref()
        .map(|w| cycle::Window::parse(w, &a.story))
        .transpose()
        .map_err(|e| e.to_string())?;
    let scene = cycle::Scene::Synth(scene);
    let name = a
        .name
        .clone()
        .unwrap_or_else(|| cycle::Cycle::default_name(&scene));
    let dir = expand_home(
        &a.dir
            .clone()
            .unwrap_or_else(|| format!("~/Pictures/Wallpapers/Generated/dynamic/{name}")),
    );
    let dir = std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let c = cycle::Cycle {
        scene,
        name,
        dir: dir.clone(),
        dense: a.dense,
        fade: cycle::Cycle::fade_from_minutes(a.fade),
        window,
        format: if a.format == "jpg" {
            save::FileFormat::Jpeg
        } else {
            save::FileFormat::Png
        },
        right_half: !a.no_right_half,
        jobs: a.jobs,
        force: a.force,
    };
    let first = std::sync::Once::new();
    let report = |p: cycle::Progress| {
        first.call_once(|| {
            println!(
                "Rendering {} of {} frames into {}",
                p.total - p.done,
                p.total,
                dir.display()
            );
        });
        if p.done > 0 {
            println!("  {}/{}", p.done, p.total);
        }
    };
    let built = cycle::build(&c, &Cancel::NEVER, &report).map_err(|e| e.to_string())?;
    if built.removed > 0 {
        println!("Removed {} old frames no longer used", built.removed);
    }

    let props_dir = expand_home("~/.local/share/gnome-background-properties");
    std::fs::create_dir_all(&props_dir).map_err(|e| format!("{}: {e}", props_dir.display()))?;
    let props = props_dir.join(format!("{}.xml", built.name));
    std::fs::write(&props, cycle::properties_xml(&built.title, &built.xml))
        .map_err(|e| format!("{}: {e}", props.display()))?;
    println!("Slideshow: {}", built.xml.display());
    if let Some(right) = &built.right_xml {
        println!("Single screen: {}", right.display());
    }
    println!(
        "Listed in Settings > Appearance as \"{}\" ({})",
        built.title,
        props.display()
    );

    let uri = cycle::file_uri(&built.xml);
    let keys = [
        ("picture-uri", uri.as_str()),
        ("picture-uri-dark", uri.as_str()),
        ("picture-options", "spanned"),
    ];
    if a.activate {
        for (key, value) in keys {
            let ok = std::process::Command::new("gsettings")
                .args(["set", "org.gnome.desktop.background", key, value])
                .status()
                .map_err(|e| format!("gsettings: {e}"))?
                .success();
            if !ok {
                return Err(format!("gsettings could not set {key}"));
            }
        }
        println!("Set as the current wallpaper.");
    } else {
        println!("To use it now:");
        for (key, value) in keys {
            println!("  gsettings set org.gnome.desktop.background {key} '{value}'");
        }
    }
    Ok(())
}

#[derive(Args)]
struct SynthArgs {
    /// What to draw
    #[arg(long, default_value = "ridges", value_parser = ["ridges", "road", "city", "drive", "all"])]
    theme: String,
    /// Colour scheme
    #[arg(long, default_value = "synthwave", value_parser = ["synthwave", "miami", "vapor", "ember", "ice"])]
    palette: String,
    /// Add a car on the road (road and drive themes)
    #[arg(long)]
    car: bool,
    /// Extras, comma-separated, or 'all': wet, haze, sky, palms, city, stars, mountain, retro, teal
    #[arg(long, default_value = "", value_name = "LIST")]
    fx: String,
    /// Time of day 0-24: sky, sun height, stars, moon and city lights follow the clock
    /// (default: the classic evening look)
    #[arg(long, allow_negative_numbers = true)]
    hour: Option<f64>,
    /// With --hour: real sun times to follow, e.g. 08:45-16:29 for the shortest day in the
    /// Netherlands (default: ~06:45-19:30)
    #[arg(long, value_name = "SUNRISE-SUNSET")]
    daylight: Option<String>,
    /// WxH
    #[arg(long, default_value = "7680x2160")]
    size: String,
    /// Random seed (default: random)
    #[arg(long, allow_negative_numbers = true)]
    seed: Option<i64>,
    /// Sun position as a fraction of the width (0.72 = right screen)
    #[arg(long = "sun-x", default_value_t = 0.72, allow_negative_numbers = true)]
    sun_x: f64,
    /// Output file (default synthwave-<theme>[-<palette>]-<seed>.png; with --theme all,
    /// {theme} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
    /// Flat grey film grain instead of noise, as in the test pictures
    #[arg(long)]
    flat_grain: bool,
}

fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let lower = text.to_lowercase();
    let (w, h) = lower
        .split_once('x')
        .ok_or_else(|| format!("--size: expected WxH, got {text:?}"))?;
    let parse = |v: &str| v.trim().parse::<u32>().ok().filter(|&n| n >= 16);
    match (parse(w), parse(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(format!(
            "--size: expected WxH of at least 16x16, got {text:?}"
        )),
    }
}

/// The file name the Python script synthgen.py chose.
fn default_name(theme: Theme, a: &SynthArgs, fx: FxSet, seed: i64) -> String {
    let pal = if a.palette == "synthwave" {
        String::new()
    } else {
        format!("-{}", a.palette)
    };
    let hr = a
        .hour
        .map_or(String::new(), |h| format!("-h{h:05.2}").replace(".00", ""));
    let car = if a.car && matches!(theme, Theme::Road | Theme::Drive) {
        "-car"
    } else {
        ""
    };
    let fx = if fx.is_empty() { "" } else { "-fx" };
    format!("synthwave-{}{pal}{car}{fx}-{seed}{hr}.png", theme.name())
}

fn synth(a: &SynthArgs) -> Result<(), String> {
    let fx = FxSet::parse(&a.fx).map_err(|e| e.to_string())?;
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()
        .map_err(|e| e.to_string())?;
    let (width, height) = parse_size(&a.size)?;
    let seed = a.seed.unwrap_or_else(|| rand::random_range(0..1_000_000));
    let themes: Vec<Theme> = if a.theme == "all" {
        Theme::ALL.to_vec()
    } else {
        vec![Theme::from_name(&a.theme).expect("clap accepts only theme names and all")]
    };
    for &theme in &themes {
        let out = match &a.output {
            Some(o) => {
                let mut out = o.replace("{theme}", theme.name());
                if themes.len() > 1 && out == *o {
                    out = match o.rsplit_once('.') {
                        Some((stem, ext)) => format!("{stem}-{}.{ext}", theme.name()),
                        None => format!("{o}-{}", theme.name()),
                    };
                }
                out
            }
            None => default_name(theme, a, fx, seed),
        };
        let settings = scenes::synth::Settings {
            theme: theme.name().to_owned(),
            palette: a.palette.clone(),
            sun_x: a.sun_x,
            car: a.car,
            fx: fx.iter().map(|f| f.name().to_owned()).collect(),
            clock: clock(a.hour, daylight),
        };
        let p = synth::Params {
            grain: if a.flat_grain {
                Grain::Flat
            } else {
                Grain::Random
            },
            ..settings.params(width, height, seed)
        };
        let img = synth::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
        save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
        println!("{out} ({width}x{height}, {}, seed {seed})", theme.name());
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Synth(a) => synth(&a),
        Command::Trip(a) => trip(&a),
        Command::Neon(a) => neon(&a),
        Command::Flow(a) => flow(&a),
        Command::Topo(a) => topo(&a),
        Command::Metropolis(a) => metropolis(&a),
        Command::Relief(a) => relief(&a),
        Command::Planet(a) => planet(&a),
        Command::Git(a) => gitscape(&a),
        Command::Cycle(a) => day_cycle(&a),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gloaming: {e}");
            ExitCode::from(2)
        }
    }
}
