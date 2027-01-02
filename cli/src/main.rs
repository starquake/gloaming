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

mod studio;

use clap::{Args, Parser, Subcommand};
use gloaming_core::Cancel;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::save;
use gloaming_core::synth::{self, FxSet, Palette, Theme};
use gloaming_core::{cycle, flow, git, metropolis, neon, planet, relief, tangle, topo, trip};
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
    /// Thick round-ended tubes meandering over each other in layers of depth
    #[command(after_help = TANGLE_HELP)]
    Tangle(TangleArgs),
    #[command(flatten)]
    Studio(studio::Studio),
    /// A planet seen from orbit: continents, clouds, city lights at night
    #[command(after_help = PLANET_HELP)]
    Planet(PlanetArgs),
    /// Your git history of the past year as a retrowave skyline
    #[command(visible_alias = "gitscape", after_help = GIT_HELP)]
    Git(GitArgs),
    /// A GNOME day-cycle wallpaper from a scene that has a time of day
    #[command(after_help = CYCLE_HELP)]
    Cycle(CycleArgs),
    /// The built-in wallpapers of the applications, by generator
    Wallpapers(WallpapersArgs),
    /// The shared palettes, which every generator's --palette takes
    Palettes {
        /// Print the notices of the palettes made by others instead
        #[arg(long)]
        notices: bool,
    },
    /// A built-in wallpaper, or any scene from the settings the applications store
    #[command(after_help = wallpaper_help())]
    Wallpaper(WallpaperArgs),
    /// The gallery's pictures of the built-in wallpapers, for an application to take along
    ///
    /// A step of building the applications: they show these instead of
    /// rendering them at every start. A folder that this very program
    /// already filled is left as it is.
    #[command(hide = true)]
    Thumbnails {
        /// The folder to fill
        dir: PathBuf,
    },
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
  gloaming synth --palette ember            # synthwave, miami, vapor, ember, ice,
                                            # or a shared one (gloaming palettes)
  gloaming synth --size 5120x1440 -o out.png";

const TRIP_HELP: &str = "\
Styles:
  liquid    marbled swirls, like oil on water or a liquid light show
  plasma    soft rolling waves crossing each other
  mandala   flower-shaped rings around a centre (one per screen when mirrored)
  lava      blobs that melt into each other, like a lava lamp
  ripple    rings from several points running through each other
  tunnel    a twisting tunnel towards a vanishing point

Palettes: rainbow, acid, sunset, ocean, candy, neon, fire, random (new colours
from the seed), or a shared palette (see gloaming palettes). Looks: bands (flat poster colours), tubes (shaded, 3D),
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
Palettes: neon, acid, sunset, ice, candy, rainbow, or a shared palette (see
gloaming palettes); default: the seed picks.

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

Palettes: ember, frost, aurora, gold, orchid, pastel, or a shared palette (see
gloaming palettes); default: the seed picks.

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

--palette sets the colours of a gas giant, a sun or a moon: one of their own
named above, or for a gas giant or a sun a shared palette (see gloaming
palettes). Other worlds keep their own colours.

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

--theme, --palette, --sun-x, --car and --fx describe a synthwave scene. For a
planet or a city, or for a built-in wallpaper of any of the three, name the
generator, and the scene with --wallpaper and --set as for gloaming wallpaper.

Examples:
  gloaming cycle                              # city theme, seed 7
  gloaming cycle --theme drive --palette miami --activate
  gloaming cycle --daylight 08:45-16:29 --dense 10 --format jpg
  gloaming cycle --theme ridges --seed 2 --window 8-17
  gloaming cycle --generator metropolis --wallpaper \"Harbour Ice 5\"
  gloaming cycle --generator planet --set world=earth --set view=horizon --seed 3";

const WALLPAPER_HELP: &str = "\
Renders what the applications render: a built-in wallpaper by its name (see
gloaming wallpapers), or the generator's usual scene, with its settings
changed by --set as the editor would change them. The names of the settings
are those the applications store; a name that is not one is refused, with
the list.

Examples:
  gloaming wallpaper metropolis \"Harbour Ice 5\"
  gloaming wallpaper planet \"Earth 2\" --hour 21 --size 3840x2160
  gloaming wallpaper relief --set style=hex --set depth=1.4 --seed 8
  gloaming wallpaper neon --set shapes='[\"cube\",\"ball\"]'
  gloaming wallpaper relief \"Blocks Ember 3\" --finish bokeh,haze=0.5";

/// The help of `gloaming wallpaper`, with the effects of every generator.
fn wallpaper_help() -> String {
    let mut help = vec![format!("{WALLPAPER_HELP}\n\nEffects (--finish):")];
    help.extend(Finish::ALL.map(|f| format!("  {:<6} {}", f.name(), f.description())));
    help.push("\nThose that suit each generator:".to_owned());
    help.extend(scenes::kinds().map(|kind| {
        let names: Vec<&str> = kind.finishes.iter().map(|f| f.name()).collect();
        format!("  {:<11} {}", kind.id, names.join(", "))
    }));
    help.join("\n")
}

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
    /// Colours: random = new colours from the seed; auto = the seed picks (see below)
    #[arg(long, default_value = "auto", hide_possible_values = true, value_parser = palette_parser([scenes::trip::palette_names(), vec!["auto"]].concat()))]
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

impl TripArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::trip::Settings {
        scenes::trip::Settings {
            style: self.style.clone(),
            palette: self.palette.clone(),
            look: self.look.clone(),
            mirror: self.mirror.clone(),
        }
    }
}

fn trip(a: &TripArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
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
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::neon::palette_names()))]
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

impl NeonArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::neon::Settings {
        scenes::neon::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            objects: self.objects,
            echo: self.echo,
            shapes: Vec::new(),
        }
    }
}

fn neon(a: &NeonArgs) -> Result<(), String> {
    let shapes = a
        .shapes
        .as_deref()
        .map(neon::Shape::parse_list)
        .transpose()
        .map_err(|e| e.to_string())?;
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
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
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::flow::palette_names()))]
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

Palettes: neon, ember, glacier, forest, orchid, blueprint, or a shared palette
(see gloaming palettes); default: the seed picks.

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
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::topo::palette_names()))]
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

impl TopoArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::topo::Settings {
        scenes::topo::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            terrain: self.terrain.clone(),
            lines: self.lines,
            relief: self.relief,
            glow: self.glow,
            sheet: !self.no_sheet,
        }
    }
}

fn topo(a: &TopoArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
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
Styles:
  classic    clean boxes of dark glass, their edges drawn as lines
  cyberpunk  worn towers of concrete, steel and glass under signs, screens and
             holograms, with smog in the streets that takes on their light

Districts:
  downtown   clusters of towers with lower streets between them
  highrise   tall buildings all over
  harbour    a city on the water, with quays and bridges

Palettes: neon, ember, ice, toxic, sunset, mono, or a shared palette (see
gloaming palettes); default: the seed picks.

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

Extras (--fx, comma-separated, or all):
  rain                  rain in the air; wet streets and water mirror the
                        lights
  haze                  the far city fades into lit air
  bokeh                 out of focus above and below, where lights turn into
                        soft discs
  searchlights          beams of light from some roofs
  lens                  streaks across the brightest lights
  chromatic-aberration  colour fringes that grow towards the sides

Examples:
  gloaming metropolis --count 12      # twelve cities
  gloaming metropolis --seed 7 --palette ice
  gloaming metropolis --district harbour --palette sunset --seed 5
  gloaming metropolis --style cyberpunk --palette neon --fx rain
  gloaming metropolis --height 1.5 --lights 0.9
  gloaming metropolis --size 3840x2160  # one 4K screen";

#[derive(Args)]
struct MetropolisArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::metropolis::palette_names()))]
    palette: Option<String>,
    /// How the city is drawn (see below)
    #[arg(long, default_value = "classic", value_parser = ["classic", "cyberpunk"])]
    style: String,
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
    /// Extras, comma-separated or 'all' (see below)
    #[arg(long, default_value = "", value_name = "LIST")]
    fx: String,
    /// Output file (default metropolis-<seed>.png, with -<style> before the seed for
    /// another style than classic, -<district> for another district than downtown and
    /// -fx with extras; with --count, {seed} in the
    /// name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

impl MetropolisArgs {
    /// The settings the applications would store for these options.
    fn settings(
        &self,
        daylight: Option<(f64, f64)>,
        fx: Vec<String>,
    ) -> scenes::metropolis::Settings {
        scenes::metropolis::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            style: self.style.clone(),
            district: self.district.clone(),
            height: self.height,
            lights: self.lights,
            glow: self.glow,
            traffic: !self.no_traffic,
            hyperloop: !self.no_hyperloop,
            fx,
            clock: clock(self.hour, daylight),
        }
    }
}

fn metropolis(a: &MetropolisArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()
        .map_err(|e| e.to_string())?;
    let fx = scenes::metropolis::parse_fx(&a.fx).map_err(|wrong| {
        format!(
            "--fx: {} is not an extra (rain, haze, bokeh, searchlights, lens, \
             chromatic-aberration, or all), \
             or not with an amount from 0 to 2 (as in rain=0.5)",
            wrong.join(", ")
        )
    })?;
    let with = if fx.is_empty() { "" } else { "-fx" };
    let settings = a.settings(daylight, fx);
    let default_name = format!("{}{with}-{{seed}}.png", settings.stem());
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

Palettes: ember, ice, neon, gold, jade, mono, or a shared palette (see
gloaming palettes); default: the seed picks.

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
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::relief::palette_names()))]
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

impl ReliefArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::relief::Settings {
        scenes::relief::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            style: self.style.clone(),
            depth: self.depth,
            scale: self.scale,
            glow: self.glow,
        }
    }
}

fn relief(a: &ReliefArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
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

const TANGLE_HELP: &str = "\
Styles:
  worms    fat tubes running up and down with lazy bends and hooks
  ribbons  fewer, much longer strands sweeping across in wide curves
  curls    tight bends, loops and hooks, every way

Palettes: neon, ember, ocean, candy, aurora, mono, or a shared palette (see
gloaming palettes); default: the seed picks.

The seed lays out the tubes in layers: dim ones at the back, bright ones in
front, each running through two or three colours and casting a soft shadow
on what lies under it.

Examples:
  gloaming tangle --count 12            # twelve tangles of worms
  gloaming tangle --style curls --palette candy --seed 7
  gloaming tangle --style ribbons --thickness 1.5 --glow 1.3
  gloaming tangle --density 0.6         # fewer tubes, more dark ground
  gloaming tangle --size 3840x2160      # one 4K screen";

#[derive(Args)]
struct TangleArgs {
    #[command(flatten)]
    common: Common,
    /// How many pictures (seeds count up)
    #[arg(long, default_value_t = 1)]
    count: u32,
    /// Colours (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::tangle::palette_names()))]
    palette: Option<String>,
    /// How the tubes run (see below)
    #[arg(long, default_value = "worms", value_parser = ["worms", "ribbons", "curls"])]
    style: String,
    /// The width of the tubes, 0.5-2 (1 is the usual)
    #[arg(long, default_value_t = 1.0, value_parser = in_range(tangle::THICKNESS))]
    thickness: f64,
    /// How many tubes, 0.4-2
    #[arg(long, default_value_t = 1.0, value_parser = in_range(tangle::DENSITY))]
    density: f64,
    /// Brightness of the tubes in front and their glow, 0-1.5
    #[arg(long, default_value_t = 1.0, value_parser = in_range(tangle::GLOW))]
    glow: f64,
    /// Output file (default tangle-<seed>.png, or tangle-<style>-<seed>.png for another style
    /// than worms; with --count, {seed} in the name is replaced)
    #[arg(short, long)]
    output: Option<String>,
}

impl TangleArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::tangle::Settings {
        scenes::tangle::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            style: self.style.clone(),
            thickness: self.thickness,
            density: self.density,
            glow: self.glow,
        }
    }
}

fn tangle(a: &TangleArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
    let style = settings.style();
    let default_name = match style {
        tangle::Style::Worms => "tangle-{seed}.png".to_owned(),
        other => format!("tangle-{}-{{seed}}.png", other.name()),
    };
    let first = a.common.first_seed();
    for seed in (first..).take(a.count.max(1) as usize) {
        let p = tangle::Params {
            grain: a.common.grain(),
            ..settings.params(width, height, seed)
        };
        let (img, what) = tangle::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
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

impl FlowArgs {
    /// The settings the applications would store for these options.
    fn settings(&self) -> scenes::flow::Settings {
        scenes::flow::Settings {
            palette: self.palette.clone().unwrap_or_default(),
            pattern: self.pattern.clone(),
            lines: self.lines,
            swirl: self.swirl,
            glow: self.glow,
        }
    }
}

fn flow(a: &FlowArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.common.size)?;
    let settings = a.settings();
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
    /// Colours of a gas giant, a sun or a moon (default: the seed picks; see below)
    #[arg(long, hide_possible_values = true, value_parser = palette_parser(scenes::planet::palette_names()))]
    palette: Option<String>,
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

impl PlanetArgs {
    /// The settings the applications would store for these options.
    fn settings(&self, daylight: Option<(f64, f64)>) -> scenes::planet::Settings {
        scenes::planet::Settings {
            world: self.world.clone().unwrap_or_default(),
            view: self.view.clone().unwrap_or_default(),
            clouds: self.clouds,
            moon: !self.no_moon,
            city_lights: !self.no_city_lights,
            rings: match (self.rings, self.no_rings) {
                (true, _) => "yes",
                (_, true) => "no",
                _ => "",
            }
            .to_owned(),
            palette: self.palette.clone().unwrap_or_default(),
            clock: clock(self.hour, daylight),
        }
    }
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
    let settings = a.settings(daylight);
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
    /// The generator of the scene
    #[arg(long, default_value = "synth", value_parser = CYCLE_GENERATORS)]
    generator: String,
    /// A built-in wallpaper of the generator, by name (see gloaming wallpapers)
    #[arg(long, value_name = "NAME")]
    wallpaper: Option<String>,
    /// Change a setting of the scene, as for gloaming wallpaper; may be repeated
    #[arg(long = "set", value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// What to draw
    #[arg(long, default_value = "city", value_parser = ["ridges", "road", "city", "drive"])]
    theme: String,
    /// Random seed (default: 7, or the wallpaper's)
    #[arg(long, allow_negative_numbers = true)]
    seed: Option<i64>,
    /// Colour scheme: synthwave, miami, vapor, ember, ice, or a shared palette (gloaming palettes)
    #[arg(long, default_value = "synthwave", hide_possible_values = true, value_parser = palette_parser(scenes::synth::palette_names()))]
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
    /// Effects laid over every frame, as for gloaming wallpaper
    #[arg(long, default_value = "", value_name = "LIST")]
    finish: String,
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

/// The generators `gloaming cycle` takes: those with a scene for a day
/// cycle. A test holds this list to the scenes crate's.
const CYCLE_GENERATORS: [&str; 3] = ["synth", "planet", "metropolis"];

/// The scene of a day cycle from stored settings: a built-in wallpaper or
/// the generator's usual scene, with `--set` applied.
fn stored_scene(a: &CycleArgs, width: u32, height: u32) -> Result<cycle::Scene, String> {
    let usual = SynthCycle::default();
    if (a.theme.as_str(), a.palette.as_str(), a.car, a.fx.as_str()) != usual.flags()
        || a.sun_x.to_bits() != usual.sun_x.to_bits()
    {
        return Err(
            "--theme, --palette, --sun-x, --car and --fx are for a synthwave scene given \
             without --wallpaper or --set; set them with --set"
                .into(),
        );
    }
    let kind = kind(&a.generator)?;
    // Without a wallpaper a synthwave scene starts from the theme the
    // options start from.
    let mut sets = Vec::new();
    if kind.id == "synth" && a.wallpaper.is_none() {
        sets.push(format!("theme={}", usual.theme));
    }
    sets.extend(a.set.iter().cloned());
    let (settings, seed) = stored(kind, a.wallpaper.as_deref(), &sets)?;
    let seed = a.seed.or(seed).unwrap_or(7);
    let Some(scene) = kind.cycle_scene else {
        return Err(format!("{} has no day cycle", kind.title));
    };
    if !kind.has_time_of_day(&settings, seed) {
        return Err(format!(
            "{} has no time of day, so no day cycle",
            (kind.label)(&settings, seed)
        ));
    }
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()
        .map_err(|e| e.to_string())?;
    let grain = if a.flat_grain {
        Grain::Flat
    } else {
        Grain::Random
    };
    // The sun times and the grain of the command line, over the scene's own.
    Ok(match scene(&settings, width, height, seed) {
        cycle::Scene::Synth(p) => cycle::Scene::Synth(synth::Params {
            daylight: daylight.or(p.daylight),
            grain,
            ..p
        }),
        cycle::Scene::Planet(p) => cycle::Scene::Planet(planet::Params {
            daylight: daylight.or(p.daylight),
            grain,
            ..p
        }),
        cycle::Scene::Metropolis(p) => cycle::Scene::Metropolis(metropolis::Params {
            daylight: daylight.or(p.daylight),
            grain,
            ..p
        }),
    })
}

/// The synthwave options of `gloaming cycle` as they are when none is given.
struct SynthCycle {
    theme: &'static str,
    palette: &'static str,
    sun_x: f64,
}

impl Default for SynthCycle {
    fn default() -> Self {
        SynthCycle {
            theme: "city",
            palette: "synthwave",
            sun_x: 0.72,
        }
    }
}

impl SynthCycle {
    fn flags(&self) -> (&'static str, &'static str, bool, &'static str) {
        (self.theme, self.palette, false, "")
    }
}

fn day_cycle(a: &CycleArgs) -> Result<(), String> {
    let (width, height) = parse_size(&a.size)?;
    let stored = a.generator != "synth" || a.wallpaper.is_some() || !a.set.is_empty();
    let scene = if stored {
        stored_scene(a, width, height)?
    } else {
        synth_scene(a, width, height)?
    };
    build_cycle(a, scene)
}

/// The scene of a day cycle from the synthwave options.
fn synth_scene(a: &CycleArgs, width: u32, height: u32) -> Result<cycle::Scene, String> {
    Ok(cycle::Scene::Synth(synth::Params {
        width,
        height,
        seed: a.seed.unwrap_or(7),
        sun_x: a.sun_x,
        theme: Theme::from_name(&a.theme).expect("clap accepts only theme names"),
        // Clap takes the own palettes and the shared ones only.
        palette: Palette::from_name(&a.palette).unwrap_or(Palette::Synthwave),
        shared: gloaming_core::palettes::shared(&a.palette),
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
    }))
}

fn build_cycle(a: &CycleArgs, scene: cycle::Scene) -> Result<(), String> {
    let window = a
        .window
        .as_deref()
        .map(|w| cycle::Window::parse(w, &a.story))
        .transpose()
        .map_err(|e| e.to_string())?;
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
        finish: finishes(kind(&a.generator)?, &a.finish)?,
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
    /// Colour scheme: synthwave, miami, vapor, ember, ice, or a shared palette (gloaming palettes)
    #[arg(long, default_value = "synthwave", hide_possible_values = true, value_parser = palette_parser(scenes::synth::palette_names()))]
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

impl SynthArgs {
    /// The settings the applications would store for these options.
    fn settings(
        &self,
        theme: Theme,
        fx: FxSet,
        daylight: Option<(f64, f64)>,
    ) -> scenes::synth::Settings {
        scenes::synth::Settings {
            theme: theme.name().to_owned(),
            palette: self.palette.clone(),
            sun_x: self.sun_x,
            car: self.car,
            fx: fx.iter().map(|f| f.name().to_owned()).collect(),
            clock: clock(self.hour, daylight),
        }
    }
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
        let settings = a.settings(theme, fx, daylight);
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

#[derive(Args)]
struct WallpapersArgs {
    /// Only this generator's (default: all of them)
    generator: Option<String>,
}

#[derive(Args)]
struct WallpaperArgs {
    /// The generator (see gloaming wallpapers)
    generator: String,
    /// The name of a built-in wallpaper (default: the generator's usual scene)
    name: Option<String>,
    /// Change a setting, e.g. --set palette=ice; may be repeated
    #[arg(long = "set", value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Effects laid over the picture, comma-separated, of those that suit
    /// the generator (see below); each may have an amount from 0 to 2, as
    /// in bokeh=0.5,bloom (1 is the usual amount)
    #[arg(long, default_value = "", value_name = "LIST")]
    finish: String,
    /// Random seed (default: the wallpaper's, or random)
    #[arg(long, allow_negative_numbers = true)]
    seed: Option<i64>,
    /// Time of day, 0-24 (16.5 = 16:30), for a scene that has one
    #[arg(long)]
    hour: Option<f64>,
    /// WxH
    #[arg(long, default_value = "7680x2160")]
    size: String,
    /// Output file (default: the name the applications give it, e.g. metropolis-harbour-5.png)
    #[arg(short, long)]
    output: Option<String>,
}

/// The generator with this id.
fn kind(id: &str) -> Result<&'static scenes::Kind, String> {
    let kinds = scenes::kinds();
    kinds.iter().copied().find(|k| k.id == id).ok_or_else(|| {
        let ids: Vec<&str> = kinds.iter().map(|k| k.id).collect();
        format!("no generator {id}; choose from {}", ids.join(", "))
    })
}

/// Stored settings for a generator: those of a built-in wallpaper (with
/// its seed) or none, which are the generator's usual ones, with every
/// `name=value` of `sets` put in.
fn stored(
    kind: &scenes::Kind,
    wallpaper: Option<&str>,
    sets: &[String],
) -> Result<(serde_json::Value, Option<i64>), String> {
    let favourites = (kind.favourites)();
    let (mut settings, seed) = match wallpaper {
        None => (serde_json::Map::new(), None),
        Some(name) => {
            let found = favourites
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    let names: Vec<&str> = favourites.iter().map(|p| p.name.as_str()).collect();
                    format!(
                        "{} has no wallpaper {name:?}; choose from {}",
                        kind.title,
                        names.join(", ")
                    )
                })?;
            let settings = found.settings.as_object().cloned().unwrap_or_default();
            (settings, Some(found.seed))
        }
    };
    // What a setting is called and what kind of value it holds, from a
    // wallpaper of the generator: they all store every setting.
    let known = favourites
        .first()
        .and_then(|p| p.settings.as_object())
        .cloned()
        .unwrap_or_default();
    let usual = scenes::strict(kind.id, &serde_json::Value::Object(serde_json::Map::new()))?;
    for set in sets {
        let (name, text) = set
            .split_once('=')
            .ok_or_else(|| format!("--set {set}: expected NAME=VALUE"))?;
        let Some(example) = known.get(name) else {
            let names: Vec<&str> = known.keys().map(String::as_str).collect();
            return Err(format!(
                "--set {name}: {} has no such setting; choose from {}",
                kind.title,
                names.join(", ")
            ));
        };
        // A number, a switch or a list as JSON writes it; anything else is
        // the text itself, so a name needs no quotes.
        let value = match serde_json::from_str::<serde_json::Value>(text) {
            Ok(value) if !example.is_string() => value,
            _ => serde_json::Value::String(text.to_owned()),
        };
        if std::mem::discriminant(&value) != std::mem::discriminant(example) {
            return Err(format!(
                "--set {set}: expected {}, like {example}",
                match example {
                    serde_json::Value::Bool(_) => "true or false",
                    serde_json::Value::Number(_) => "a number",
                    serde_json::Value::Array(_) => "a list",
                    _ => "a value",
                }
            ));
        }
        check_names(kind, name, &value, &usual[name]).map_err(|e| format!("--set {set}: {e}"))?;
        settings.insert(name.to_owned(), value);
        // Read as the generator reads them, which says what does not fit:
        // a generator's own reading would take its usual scene instead,
        // and drop the rest of what was asked for with it.
        scenes::strict(kind.id, &serde_json::Value::Object(settings.clone()))
            .map_err(|e| format!("--set {set}: {e}"))?;
    }
    let settings = scenes::strict(kind.id, &serde_json::Value::Object(settings))?;
    if settings["time_of_day"] == true
        && !settings["hour"]
            .as_f64()
            .is_some_and(|h| (0.0..=24.0).contains(&h))
    {
        return Err("--set hour: expected a number from 0 to 24".into());
    }
    Ok((settings, seed))
}

/// The names a setting may hold that the generator's lists of options do
/// not give: `None` for a setting that is not a name.
fn other_names(generator: &str, setting: &str) -> Option<Vec<&'static str>> {
    let names = |all: &mut dyn Iterator<Item = &'static str>| all.collect::<Vec<_>>();
    Some(match (generator, setting) {
        // The scripts' words for "the seed picks".
        ("trip", "style") => vec!["random"],
        ("trip", "palette") => vec!["random", "auto"],
        ("trip", "look") => names(&mut trip::Look::ALL.iter().map(|l| l.name()).chain(["random"])),
        ("trip", "mirror") => {
            names(&mut trip::Mirror::ALL.iter().map(|m| m.name()).chain(["random"]))
        }
        ("planet", "rings") => vec!["yes", "no"],
        ("synth", "fx") => names(&mut synth::Fx::ALL.iter().map(|f| f.name())),
        ("metropolis", "fx") => names(&mut metropolis::Fx::ALL.iter().map(|f| f.name())),
        ("neon", "shapes") => names(&mut neon::Shape::ALL.iter().map(|s| s.name())),
        _ => return None,
    })
}

/// Whether `value` for the setting called `name` is one of its names, if it
/// is a setting that holds names. `usual` is what the setting holds when
/// nothing is set: only a setting that is empty then may be left empty,
/// which leaves the choice to the seed.
fn check_names(
    kind: &scenes::Kind,
    name: &str,
    value: &serde_json::Value,
    usual: &serde_json::Value,
) -> Result<(), String> {
    let listed = (kind.options)().into_iter().find(|o| o.key == name);
    let other = other_names(kind.id, name);
    if listed.is_none() && other.is_none() {
        return Ok(());
    }
    let mut names = listed.map_or_else(Vec::new, |l| l.names);
    names.extend(other.unwrap_or_default());
    let given: Vec<&str> = match value {
        serde_json::Value::String(text) => vec![text],
        serde_json::Value::Array(list) => list
            .iter()
            .map(|v| v.as_str().unwrap_or("something that is not a name"))
            .collect(),
        _ => Vec::new(),
    };
    for text in given {
        let empty_is_fine = text.is_empty() && usual.as_str() == Some("");
        if !empty_is_fine && !names.contains(&text) {
            return Err(format!("choose from {}", names.join(", ")));
        }
    }
    Ok(())
}

/// What `--palette` of a generator takes: `names`, its own palettes and
/// the shared ones, from the scenes crate. The help lists the generator's
/// own; `gloaming palettes` lists the shared ones.
fn palette_parser(names: Vec<&'static str>) -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(names)
}

/// `gloaming palettes`: every shared palette, its colours and where it
/// comes from.
fn palettes() {
    use gloaming_core::palettes::SHARED;
    let width = SHARED.iter().map(|p| p.name.len()).max().unwrap_or(0);
    for p in SHARED {
        let order = if p.ordered {
            ""
        } else {
            "  (a set, in no order)"
        };
        println!("{:<width$}  {}{order}", p.name, p.stops.join(" "));
        if let Some(c) = p.credit {
            println!(
                "{:<width$}  by {}, {}: {}",
                "", c.author, c.licence, c.source
            );
        }
    }
    println!(
        "\nEvery generator takes these with --palette (and --set palette=NAME), after its own.\n\
         The terms of the palettes made by others: gloaming palettes --notices"
    );
}

fn thumbnails(dir: &std::path::Path) -> Result<(), String> {
    use std::io::Write;
    let progress = |done: usize, total: usize| {
        // Every now and then, for a build's log.
        if done.is_multiple_of(32) || done == total {
            let _ = writeln!(std::io::stderr(), "thumbnails: {done} of {total}");
        }
    };
    match gloaming_scenes::thumbs::render_bundled(dir, &progress)? {
        0 => println!("The thumbnails in {} are up to date", dir.display()),
        made => println!("Rendered {made} thumbnails into {}", dir.display()),
    }
    Ok(())
}

fn wallpapers(a: &WallpapersArgs) -> Result<(), String> {
    let kinds: Vec<&scenes::Kind> = match &a.generator {
        Some(id) => vec![kind(id)?],
        None => scenes::kinds().to_vec(),
    };
    for kind in kinds {
        println!("{} ({})", kind.id, kind.title);
        for preset in (kind.favourites)() {
            println!("  {:<28} seed {}", preset.name, preset.seed);
        }
    }
    Ok(())
}

/// `--finish` for a generator.
fn finishes(kind: &scenes::Kind, list: &str) -> Result<Vec<(Finish, f64)>, String> {
    kind.parse_finishes(list)
        .map_err(|e| format!("--finish: {e}"))
}

fn wallpaper(a: &WallpaperArgs) -> Result<(), String> {
    let kind = kind(&a.generator)?;
    let (width, height) = parse_size(&a.size)?;
    let (settings, seed) = stored(kind, a.name.as_deref(), &a.set)?;
    let seed = a
        .seed
        .or(seed)
        .unwrap_or_else(|| rand::random_range(0..1_000_000));
    let settings = match (a.hour, kind.at_hour) {
        (None, _) => settings,
        (Some(hour), Some(at_hour)) if kind.has_time_of_day(&settings, seed) => {
            if !(0.0..=24.0).contains(&hour) {
                return Err("--hour: expected a number from 0 to 24".into());
            }
            at_hour(&settings, hour)
        }
        (Some(_), None) => {
            return Err(format!(
                "{} has no time of day; leave out --hour",
                kind.title
            ));
        }
        // A scene of a generator that has one may have none (a sun, which
        // the seed may have picked): draw it as it is, as its command does.
        (Some(_), Some(_)) => {
            eprintln!(
                "gloaming: {} has no time of day; --hour is ignored",
                (kind.label)(&settings, seed)
            );
            settings
        }
    };
    let settings = match finishes(kind, &a.finish)? {
        set if set.is_empty() => settings,
        set => kind.with_finishes(settings, &set),
    };
    let out = a
        .output
        .clone()
        .unwrap_or_else(|| format!("{}.png", (kind.file_stem)(&settings, seed)));
    let img =
        kind.job(&settings)(width, height, seed, None, &Cancel::NEVER).map_err(|e| match e {
            gloaming_scenes::render::Stop::Failed(why) => why,
            gloaming_scenes::render::Stop::Cancelled => "cancelled".to_owned(),
        })?;
    save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out} ({width}x{height}, seed {seed}: {})",
        (kind.label)(&settings, seed)
    );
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
        Command::Tangle(a) => tangle(&a),
        Command::Studio(a) => a.run(),
        Command::Planet(a) => planet(&a),
        Command::Git(a) => gitscape(&a),
        Command::Cycle(a) => day_cycle(&a),
        Command::Wallpapers(a) => wallpapers(&a),
        Command::Palettes { notices } => {
            if notices {
                print!("{}", gloaming_core::palettes::NOTICES);
            } else {
                palettes();
            }
            Ok(())
        }
        Command::Wallpaper(a) => wallpaper(&a),
        Command::Thumbnails { dir } => thumbnails(&dir),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gloaming: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &[&str]) -> Command {
        Cli::parse_from(std::iter::once("gloaming").chain(line.iter().copied())).command
    }

    /// A command without options draws what the editor draws when nothing
    /// is changed in it: the defaults are the same in both.
    #[test]
    fn the_defaults_are_those_of_the_applications() {
        let size = (640, 360, 5);
        let (w, h, seed) = size;
        for name in [
            "synth",
            "trip",
            "neon",
            "flow",
            "topo",
            "metropolis",
            "relief",
            "tangle",
            "planet",
        ] {
            match args(&[name]) {
                Command::Synth(a) => assert_eq!(
                    a.settings(Theme::Ridges, FxSet::NONE, None)
                        .params(w, h, seed),
                    scenes::synth::Settings::default().params(w, h, seed)
                ),
                Command::Trip(a) => assert_eq!(
                    a.settings().params(w, h, seed),
                    scenes::trip::Settings::default().params(w, h, seed)
                ),
                Command::Neon(a) => assert_eq!(
                    a.settings().params(w, h, seed),
                    scenes::neon::Settings::default().params(w, h, seed)
                ),
                Command::Flow(a) => assert_eq!(a.settings(), scenes::flow::Settings::default()),
                Command::Topo(a) => assert_eq!(a.settings(), scenes::topo::Settings::default()),
                Command::Relief(a) => {
                    assert_eq!(a.settings(), scenes::relief::Settings::default());
                }
                Command::Tangle(a) => {
                    assert_eq!(a.settings(), scenes::tangle::Settings::default());
                }
                Command::Metropolis(a) => {
                    assert_eq!(
                        a.settings(None, scenes::metropolis::parse_fx(&a.fx).unwrap()),
                        scenes::metropolis::Settings::default()
                    );
                }
                Command::Planet(a) => {
                    assert_eq!(a.settings(None), scenes::planet::Settings::default());
                }
                _ => unreachable!("{name} is a generator"),
            }
        }
        for set in gloaming_core::studio::SETS {
            let Command::Studio(a) = args(&[set.id]) else {
                unreachable!("{} is one of the studio's", set.id)
            };
            assert_eq!(*a.settings(), scenes::studio::Settings::usual(set));
        }
    }

    /// The hour and the sun times reach the settings as the editor stores
    /// them, and come out of them as they were given.
    #[test]
    fn the_clock_keeps_the_hour_and_the_sun_times() {
        let daylight = synth::parse_daylight("08:45-16:29").unwrap();
        let set = clock(Some(19.25), Some(daylight));
        assert_eq!(set.hour(), Some(19.25));
        assert_eq!(set.daylight(), Some(daylight));
        // Sun times without an hour are kept for a day cycle, not used.
        let unset = clock(None, Some(daylight));
        assert_eq!((unset.hour(), unset.daylight()), (None, None));
        assert_eq!(unset.sun_times(), Some(daylight));
        assert_eq!(clock(None, None), Clock::default());
    }

    /// `gloaming cycle` offers every generator that has a day cycle.
    #[test]
    fn cycle_offers_every_generator_with_a_day_cycle() {
        let with: Vec<&str> = scenes::kinds()
            .iter()
            .filter(|k| k.cycle_scene.is_some())
            .map(|k| k.id)
            .collect();
        assert_eq!(with, CYCLE_GENERATORS);
    }

    #[test]
    fn set_changes_stored_settings_and_refuses_what_is_not_one() {
        let relief = kind("relief").unwrap();
        let sets = |list: &[&str]| {
            let list: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
            stored(relief, None, &list)
        };
        let (settings, seed) = sets(&["style=hex", "depth=1.4"]).unwrap();
        assert_eq!(seed, None);
        let read = scenes::relief::read(&settings);
        assert_eq!((read.style.as_str(), read.depth), ("hex", 1.4));
        assert_eq!(read.scale, scenes::relief::Settings::default().scale);
        for bad in [
            "nope=1",
            "depth=deep",
            "style=1",
            "style=nope",
            "style=",
            "depth",
        ] {
            assert!(sets(&[bad]).is_err(), "{bad} was taken");
        }
        // The palette is the seed's choice when it is left empty.
        assert!(sets(&["palette="]).is_ok());
        // A built-in wallpaper by name, whatever the capitals, with its seed.
        let (settings, seed) = stored(relief, Some("hex neon 6"), &[]).unwrap();
        assert_eq!(seed, Some(6));
        assert_eq!(scenes::relief::read(&settings).style, "hex");
        assert!(stored(relief, Some("nope"), &[]).is_err());
        assert!(kind("nope").is_err());
    }

    /// What does not fit is refused, and never drawn as the usual scene
    /// instead: a number where a whole one belongs, a name that is none.
    #[test]
    fn a_setting_that_does_not_fit_is_refused() {
        let sets = |id: &str, wallpaper: Option<&str>, list: &[&str]| {
            let list: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
            stored(kind(id).unwrap(), wallpaper, &list)
        };
        for (id, bad) in [
            ("metropolis", "sunrise=8.5"),
            ("metropolis", "hour=99"),
            ("neon", "objects=3.5"),
            ("neon", "objects=-1"),
            ("neon", "shapes=[\"nope\"]"),
            ("synth", "fx=[1]"),
            ("synth", "fx=[\"wett\"]"),
            ("synth", "theme="),
            ("synth", "palette="),
            ("planet", "rings=maybe"),
            ("planet", "rings=true"),
            ("trip", "look=nope"),
            ("trip", "mirror=nope"),
        ] {
            let wallpaper = (id == "metropolis").then_some("Harbour Ice 5");
            let extra = if bad.starts_with("hour") {
                "time_of_day=true"
            } else {
                "glow=1"
            };
            let list: &[&str] = if id == "metropolis" {
                &[extra, bad]
            } else {
                &[bad]
            };
            assert!(sets(id, wallpaper, list).is_err(), "{id} took {bad}");
        }
        for (id, good) in [
            ("trip", "style=random"),
            ("trip", "palette=auto"),
            ("trip", "look=tubes"),
            ("trip", "mirror=xy"),
            ("planet", "rings=yes"),
            ("planet", "rings="),
            ("synth", "fx=[\"wet\",\"haze\"]"),
            ("neon", "shapes=[\"cube\",\"ball\"]"),
            ("metropolis", "sunrise=525"),
        ] {
            assert!(sets(id, None, &[good]).is_ok(), "{id} refused {good}");
        }
        // What was asked for besides stays.
        let (settings, _) = sets("metropolis", Some("Harbour Ice 5"), &["glow=0.5"]).unwrap();
        let read = scenes::metropolis::read(&settings);
        assert_eq!(
            (read.district.as_str(), read.palette.as_str(), read.glow),
            ("harbour", "ice", 0.5)
        );
    }

    /// Every setting that holds a name is checked against its names: a
    /// text setting is in the generator's lists of options or in
    /// `other_names`.
    #[test]
    fn every_name_has_its_list() {
        for kind in scenes::kinds() {
            let listed: Vec<&str> = (kind.options)().iter().map(|o| o.key).collect();
            let preset = (kind.favourites)().remove(0).settings;
            for (name, value) in preset.as_object().unwrap() {
                if value.is_string() || value.is_array() {
                    assert!(
                        listed.contains(&name.as_str()) || other_names(kind.id, name).is_some(),
                        "{} {name} is not checked",
                        kind.id
                    );
                }
            }
        }
    }
}
