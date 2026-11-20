//! `gloaming`: the Gloaming generators from the command line, with the
//! options of the Python scripts (same names and defaults).

use clap::{Args, Parser, Subcommand};
use gloaming_core::Cancel;
use gloaming_core::pil::Grain;
use gloaming_core::save;
use gloaming_core::synth::{self, FxSet, Palette, Theme};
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
    /// Synthwave scenes: neon ridges, roads, skylines (synthgen.py)
    #[command(after_help = SYNTH_HELP)]
    Synth(SynthArgs),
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
    /// Flat grey film grain instead of noise, as in the reference pictures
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

/// The file name synthgen.py would choose.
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

fn synth(a: SynthArgs) -> Result<(), String> {
    let fx = FxSet::parse(&a.fx)?;
    let daylight = a
        .daylight
        .as_deref()
        .map(synth::parse_daylight)
        .transpose()?;
    let (width, height) = parse_size(&a.size)?;
    let seed = a.seed.unwrap_or_else(|| rand::random_range(0..1_000_000));
    let themes: Vec<Theme> = if a.theme == "all" {
        Theme::ALL.to_vec()
    } else {
        vec![Theme::from_name(&a.theme).unwrap()]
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
            None => default_name(theme, &a, fx, seed),
        };
        let p = synth::Params {
            width,
            height,
            seed,
            sun_x: a.sun_x,
            theme,
            palette: Palette::from_name(&a.palette).unwrap(),
            hour: a.hour,
            daylight: a.hour.and(daylight),
            car: a.car,
            fx,
            grain: if a.flat_grain {
                Grain::Flat
            } else {
                Grain::Random
            },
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
        Command::Synth(a) => synth(a),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gloaming: {e}");
            ExitCode::from(2)
        }
    }
}
