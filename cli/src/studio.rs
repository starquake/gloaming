//! The commands of the studio's generators (`gloaming_core::studio`): one
//! for each, all built from their description.

use super::{Common, in_range, palette_parser, parse_size, save, seeded_name};
use clap::{Arg, ArgAction, ArgMatches, Args, Command, FromArgMatches, Subcommand, value_parser};
use gloaming_core::Cancel;
use gloaming_core::studio::{self, Params, SETS, Set, USUAL};
use gloaming_scenes::generators::studio::{Settings, palette_names, style_names};
use std::path::PathBuf;

/// One of the studio's commands with its options.
pub(crate) struct Studio {
    common: Common,
    count: u32,
    output: Option<String>,
    settings: Settings,
}

fn help(set: &Set) -> String {
    let wide = set.styles.iter().map(|s| s.name.len()).max().unwrap_or(0);
    let styles: Vec<String> = set
        .styles
        .iter()
        .map(|s| format!("  {:wide$}  {}", s.name, s.about))
        .collect();
    let own: Vec<&str> = set.palettes.iter().map(|p| p.name).collect();
    let (id, slider) = (set.id, &set.sliders[0]);
    format!(
        "Styles:\n{}\n\n\
         Palettes: {}, or a shared palette (see\ngloaming palettes); default: the seed picks.\n\n\
         Examples:\n  \
         gloaming {id} --count 12\n  \
         gloaming {id} --style {} --palette {} --seed 7\n  \
         gloaming {id} --{} {} --size 3840x2160",
        styles.join("\n"),
        own.join(", "),
        set.styles[1].name,
        own[1],
        slider.key,
        slider.max
    )
}

fn command(set: &'static Set) -> Command {
    let mut c = Command::new(set.id).about(set.about).after_help(help(set));
    c = Common::augment_args(c);
    c = c
        .arg(
            Arg::new("count")
                .long("count")
                .default_value("1")
                .value_parser(value_parser!(u32))
                .help("How many pictures (seeds count up)"),
        )
        .arg(
            Arg::new("palette")
                .long("palette")
                .hide_possible_values(true)
                .value_parser(palette_parser(palette_names(set)))
                .help("Colours (default: the seed picks; see below)"),
        )
        .arg(
            Arg::new("style")
                .long("style")
                .default_value(set.styles[0].name)
                .value_parser(palette_parser(style_names(set)))
                .help(format!("{} (see below)", set.style_hint)),
        )
        .arg(Arg::new("output").short('o').long("output").help(format!(
            "Output file (default {0}-<seed>.png, or {0}-<style>-<seed>.png for another \
                     style than the first; with --count, {{seed}} in the name is replaced)",
            set.id
        )));
    for s in &set.sliders {
        c = c.arg(
            Arg::new(s.key)
                .long(s.key)
                .default_value("1.0")
                .value_parser(in_range((s.min, s.max)))
                .help(format!("{}, {}-{} (1 is the usual)", s.hint, s.min, s.max)),
        );
    }
    if let Some(s) = &set.switch {
        c = c.arg(
            Arg::new(s.key)
                .long(s.off)
                .action(ArgAction::SetTrue)
                .help(format!("Without the {}", s.key)),
        );
    }
    c
}

impl FromArgMatches for Studio {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let missing = || clap::Error::new(clap::error::ErrorKind::MissingSubcommand);
        let (name, m) = matches.subcommand().ok_or_else(missing)?;
        let set = studio::set(name).ok_or_else(missing)?;
        let text = |key: &str| m.get_one::<String>(key).cloned();
        let mut settings = Settings::usual(set);
        settings.palette = text("palette").unwrap_or_default();
        settings.style = text("style").unwrap_or_default();
        for (s, value) in set.sliders.iter().zip(&mut settings.sliders) {
            *value = m.get_one::<f64>(s.key).copied().unwrap_or(USUAL);
        }
        settings.switch = !set.switch.is_some_and(|s| m.get_flag(s.key));
        Ok(Studio {
            common: Common::from_arg_matches(m)?,
            count: m.get_one::<u32>("count").copied().unwrap_or(1),
            output: text("output"),
            settings,
        })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Studio::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Subcommand for Studio {
    fn augment_subcommands(cmd: Command) -> Command {
        cmd.subcommands(SETS.map(command))
    }

    fn augment_subcommands_for_update(cmd: Command) -> Command {
        Studio::augment_subcommands(cmd)
    }

    fn has_subcommand(name: &str) -> bool {
        studio::set(name).is_some()
    }
}

impl Studio {
    /// The settings the applications would store for these options.
    #[cfg(test)]
    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn run(&self) -> Result<(), String> {
        let (width, height) = parse_size(&self.common.size)?;
        let set = self.settings.set;
        let default_name = match self.settings.style() {
            0 => format!("{}-{{seed}}.png", set.id),
            n => format!("{}-{}-{{seed}}.png", set.id, set.styles[n].name),
        };
        let first = self.common.first_seed();
        for seed in (first..).take(self.count.max(1) as usize) {
            let p = Params {
                grain: self.common.grain(),
                ..self.settings.params(width, height, seed)
            };
            let (img, what) = studio::render(&p, &Cancel::NEVER).map_err(|e| e.to_string())?;
            let out = seeded_name(self.output.as_deref(), &default_name, self.count, seed);
            save::save(&img, &PathBuf::from(&out)).map_err(|e| format!("{out}: {e}"))?;
            println!("{out} ({width}x{height}, seed {seed}: {what})");
        }
        Ok(())
    }
}
