//! Your git history of the past year as a retrowave skyline, ported from
//! `gitscape.py`.
//!
//! One building per week, oldest on the left, this week on the right with a
//! beacon. Its seven columns of windows are the days, Monday first, and every
//! lit window is one commit of that day, coloured by the repository it went
//! into. Only commit dates and repository names are read.

use crate::pil::{self, Flip, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, py_pow};
use crate::pyrandom::Random;
use crate::synth::canvas::Must;
use crate::{Cancel, RenderError};
use cairo::{
    Context, FontSlant, FontWeight, Format, ImageSurface, LineJoin, LinearGradient, RadialGradient,
};
use chrono::{Datelike, Days, NaiveDate};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO_COLOURS: [&str; 6] = [
    "#00f0ff", "#ff2bd6", "#ffe14a", "#39ff88", "#ff6a2b", "#9d4dff",
];
const OTHER: &str = "#b9a6ff";
const HORIZON: f64 = 0.66;

/// Commits per day: the repository name of every commit, days in the order
/// they were first seen (which ranks repositories with equal counts).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    days: Vec<(NaiveDate, Vec<String>)>,
    index: HashMap<NaiveDate, usize>,
}

impl History {
    /// No commits yet.
    pub fn new() -> History {
        History::default()
    }

    /// One commit into `repo` on `day`.
    pub fn add(&mut self, day: NaiveDate, repo: &str) {
        let i = *self.index.entry(day).or_insert_with(|| {
            self.days.push((day, Vec::new()));
            self.days.len() - 1
        });
        self.days[i].1.push(repo.to_string());
    }

    /// The repositories of the commits on `day`, one entry per commit.
    pub fn get(&self, day: NaiveDate) -> &[String] {
        self.index.get(&day).map_or(&[], |&i| &self.days[i].1)
    }

    /// Days with commits, in the order they were added.
    pub fn days(&self) -> impl Iterator<Item = (NaiveDate, &[String])> {
        self.days.iter().map(|(d, v)| (*d, v.as_slice()))
    }

    /// Number of days with commits.
    pub fn day_count(&self) -> usize {
        self.days.len()
    }

    /// Number of commits on all days together.
    pub fn commit_count(&self) -> usize {
        self.days.iter().map(|(_, v)| v.len()).sum()
    }

    /// Number of repositories with at least one commit.
    pub fn repo_count(&self) -> usize {
        self.days
            .iter()
            .flat_map(|(_, v)| v)
            .collect::<HashSet<_>>()
            .len()
    }

    /// `Counter(...).most_common()`: repositories by commit count, most first;
    /// equal counts in order of first appearance.
    pub fn repos_by_count(&self) -> Vec<(String, usize)> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        let mut at: HashMap<&str, usize> = HashMap::new();
        for r in self.days.iter().flat_map(|(_, v)| v) {
            if let Some(&i) = at.get(r.as_str()) {
                counts[i].1 += 1;
            } else {
                at.insert(r, counts.len());
                counts.push((r.clone(), 1));
            }
        }
        counts.sort_by_key(|c| std::cmp::Reverse(c.1)); // stable
        counts
    }
}

/// Find the git repositories under `root` (as `find root -maxdepth depth
/// -name .git -prune` does, in directory order) and read the dates of
/// `author`'s commits since `since`. The same commit in two clones counts once.
///
/// # Errors
///
/// If `git` cannot be run. A repository git cannot read adds no commits.
pub fn collect(root: &Path, author: &str, since: NaiveDate, depth: u32) -> io::Result<History> {
    let mut found = Vec::new();
    find_git_dirs(root, 0, depth, &mut found);
    let mut days = History::new();
    let mut seen = HashSet::new();
    for g in found {
        let Some(repo) = g.parent() else { continue };
        let name = repo
            .file_name()
            .map_or_else(|| repo.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned();
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args([
                "log",
                "--all",
                &format!("--author={author}"),
                &format!("--since={}", since.format("%Y-%m-%d")),
                "--format=%H %ad",
                "--date=short",
            ])
            .output()?;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let (sha, day) = line.split_once(' ').unwrap_or((line, ""));
            let Ok(day) = NaiveDate::parse_from_str(day, "%Y-%m-%d") else {
                continue;
            };
            if seen.insert(sha.to_string()) {
                days.add(day, &name);
            }
        }
    }
    Ok(days)
}

fn find_git_dirs(dir: &Path, level: u32, depth: u32, found: &mut Vec<PathBuf>) {
    if level >= depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() == ".git" {
            found.push(path); // and do not descend into it
        } else if entry.file_type().is_ok_and(|t| t.is_dir()) {
            find_git_dirs(&path, level + 1, depth, found);
        }
    }
}

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the scene scale with it.
    pub height: u32,
    /// The last day shown (this week's building gets the beacon).
    pub today: NaiveDate,
    /// How many days back, including today.
    pub span: u32,
    /// Repository names and colours along the bottom.
    pub legend: bool,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

fn set_rgb(ctx: &Context, c: Rgb) {
    ctx.set_source_rgb(c[0], c[1], c[2]);
}

fn set_rgba(ctx: &Context, c: Rgb, a: f64) {
    ctx.set_source_rgba(c[0], c[1], c[2], a);
}

fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

fn read_bgrx(surface: &ImageSurface) -> Image {
    read_surface(surface, pil::from_cairo_bgrx)
}

fn read_surface(surface: &ImageSurface, read: fn(&[u8], u32, u32, usize) -> Image) -> Image {
    surface.flush();
    let (w, h, stride) = (
        surface.width() as u32,
        surface.height() as u32,
        surface.stride() as usize,
    );
    let mut out = None;
    surface
        .with_data(|data| out = Some(read(data, w, h, stride)))
        .expect("the surface's contexts are gone or flushed, so its data is free to read");
    out.expect("with_data called the closure")
}

/// Render the skyline for `days`.
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::Cairo`] if
/// cairo cannot make surfaces of this size.
pub fn render(p: &Params, days: &History, cancel: &Cancel<'_>) -> Result<Image, RenderError> {
    let (width, height) = (p.width, p.height);
    let (wf, hf) = (f64::from(width), f64::from(height));
    let (today, span) = (p.today, p.span.max(1));
    let s = hf / 2160.0;
    let hz = HORIZON * hf;
    let mut rng = Random::new(i128::from(today.num_days_from_ce()));
    let base = ImageSurface::create(Format::Rgb24, width as i32, height as i32)?;
    let glow = ImageSurface::create(Format::Rgb24, width as i32, height as i32)?;
    let b = Context::new(&base)?;
    let g = Context::new(&glow)?;

    // Sky: night above, a retrowave sunset at the horizon
    let grad = LinearGradient::new(0.0, 0.0, 0.0, hz);
    for (stop, col) in [
        (0.0, "#03010c"),
        (0.40, "#0f0430"),
        (0.70, "#3a0c66"),
        (0.88, "#a01a7a"),
        (1.0, "#ff5a4a"),
    ] {
        let c = hexc(col);
        grad.add_color_stop_rgb(stop, c[0], c[1], c[2]);
    }
    b.set_source(&grad).must();
    b.paint().must();
    for _ in 0..(1600.0 * wf / 7680.0) as i64 {
        let x = rng.uniform(0.0, wf);
        let y = 0.8 * hz * py_pow(rng.random(), 1.5);
        b.set_source_rgba(
            1.0,
            1.0,
            1.0,
            rng.uniform(0.15, 0.8) * py_pow(1.0 - y / hz, 0.6),
        );
        b.arc(x, y, rng.uniform(0.6, 1.8) * s, 0.0, 2.0 * PI);
        b.fill().must();
    }

    // The sun: half sunk behind the city, cut into stripes that widen downwards
    let (sx, sr) = (0.72 * wf, 0.30 * hf);
    let sy = hz - 0.55 * sr;
    let halo = RadialGradient::new(sx, sy, sr * 0.9, sx, sy, sr * 2.2);
    halo.add_color_stop_rgba(0.0, 1.0, 0.35, 0.55, 0.30);
    halo.add_color_stop_rgba(1.0, 1.0, 0.35, 0.55, 0.0);
    b.set_source(&halo).must();
    b.rectangle(0.0, 0.0, wf, hz);
    b.fill().must();
    for ctx in [&b, &g] {
        let is_base = std::ptr::eq(ctx, &raw const b);
        ctx.save().must();
        ctx.rectangle(0.0, 0.0, wf, hz);
        ctx.clip();
        ctx.arc(sx, sy, sr, 0.0, 2.0 * PI);
        ctx.clip();
        let mut y = sy - sr;
        let top = sy - 0.25 * sr;
        while y < hz {
            // bands of sun, with gaps from the middle down
            let t = py_max(0.0, (y - top) / (hz - top));
            let mut band = sr * (0.13 - 0.07 * t);
            let gap = if y > top {
                sr * (0.02 + 0.075 * t)
            } else {
                0.0
            };
            if y <= top {
                band = top - y + 1.0;
            }
            ctx.rectangle(sx - sr, y, 2.0 * sr, band);
            y += band + gap;
        }
        let fill = LinearGradient::new(0.0, sy - sr, 0.0, hz);
        for (stop, col) in [
            (0.0, "#fff27a"),
            (0.45, "#ffb03a"),
            (0.75, "#ff4d8a"),
            (1.0, "#d81e9a"),
        ] {
            let c = hexc(col);
            fill.add_color_stop_rgba(stop, c[0], c[1], c[2], if is_base { 1.0 } else { 0.75 });
        }
        ctx.set_source(&fill).must();
        ctx.fill().must();
        ctx.restore().must();
    }

    // Wireframe mountains behind the city, lower where the sun is
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let (mut x, mut i) = (-0.05 * hf, 0);
    while x < wf + 0.3 * hf {
        let clear = py_pow(py_min(1.0, (x - sx).abs() / (0.22 * wf)), 1.5);
        let lift = if i % 2 == 1 { 1.0 } else { 0.45 };
        pts.push((
            x,
            hz - rng.uniform(0.45, 1.0) * 0.24 * hf * (0.25 + 0.75 * clear) * lift,
        ));
        x += rng.uniform(0.10, 0.20) * hf;
        i += 1;
    }
    for ctx in [&b, &g] {
        let is_base = std::ptr::eq(ctx, &raw const b);
        ctx.move_to(pts[0].0, hz);
        for q in &pts {
            ctx.line_to(q.0, q.1);
        }
        ctx.line_to(pts[pts.len() - 1].0, hz);
        ctx.close_path();
        if is_base {
            let fill = LinearGradient::new(0.0, hz - 0.24 * hf, 0.0, hz);
            let (c0, c1) = (hexc("#1a0a3c"), hexc("#0a0420"));
            fill.add_color_stop_rgb(0.0, c0[0], c0[1], c0[2]);
            fill.add_color_stop_rgb(1.0, c1[0], c1[1], c1[2]);
            ctx.set_source(&fill).must();
        } else {
            ctx.set_source_rgb(0.0, 0.0, 0.0);
        }
        ctx.fill().must();
        ctx.set_line_join(LineJoin::Round);
        for k in 1..pts.len() - 1 {
            // facets running down from every peak
            let (px, py) = pts[k];
            for bx in [(pts[k - 1].0 + px) / 2.0, px, (px + pts[k + 1].0) / 2.0] {
                ctx.move_to(px, py);
                ctx.line_to(bx, hz);
            }
        }
        set_rgba(ctx, hexc("#b04dff"), if is_base { 0.40 } else { 0.22 });
        ctx.set_line_width((if is_base { 1.5 } else { 3.5 }) * s);
        ctx.stroke().must();
        ctx.move_to(pts[0].0, pts[0].1);
        for q in &pts[1..] {
            ctx.line_to(q.0, q.1);
        }
        set_rgba(ctx, hexc("#ff4dd2"), if is_base { 0.85 } else { 0.5 });
        ctx.set_line_width((if is_base { 2.4 } else { 6.0 }) * s);
        ctx.stroke().must();
    }
    cancel.check()?;

    // Repositories, busiest first, each with its own colour
    let ranked = days.repos_by_count();
    let counts: HashMap<&str, usize> = ranked.iter().map(|(r, n)| (r.as_str(), *n)).collect();
    let colour: HashMap<&str, Rgb> = ranked
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            (
                name.as_str(),
                hexc(REPO_COLOURS.get(i).copied().unwrap_or(OTHER)),
            )
        })
        .collect();

    // The city: one building per week. Its seven columns of windows are the
    // days (Monday on the left); a lit window is a commit of that day.
    let first = today - Days::new(u64::from(span - 1));
    let margin = 0.012 * wf;
    let pitch = (wf - 2.0 * margin) / f64::from(span);
    let busiest = days.days().map(|(_, v)| v.len()).max().unwrap_or(1);
    let row_h = py_min(46.0 * s, 0.50 * hf / (busiest + 2) as f64);
    let (dark, edge_dim) = (hexc("#0a0418"), hexc("#3a2a6a"));
    let unlit = hexc("#1a1034");

    // A row of plain dark blocks behind, so the gaps between weeks are not empty
    let mut x = 0.0;
    while x < wf {
        let bw = rng.uniform(2.5, 6.0) * pitch;
        let bh = rng.uniform(0.6, 2.6) * row_h;
        for ctx in [&b, &g] {
            set_rgb(
                ctx,
                if std::ptr::eq(ctx, &raw const b) {
                    hexc("#120828")
                } else {
                    [0.0; 3]
                },
            );
            ctx.rectangle(x, hz - bh, bw, bh);
            ctx.fill().must();
        }
        x += bw + rng.uniform(0.0, 1.5) * pitch;
    }

    // Monday -> its days within the period
    let mut weeks: BTreeMap<NaiveDate, Vec<NaiveDate>> = BTreeMap::new();
    for i in 0..span {
        let day = first + Days::new(u64::from(i));
        let monday = day - Days::new(u64::from(day.weekday().num_days_from_monday()));
        weeks.entry(monday).or_default().push(day);
    }
    let mut beacon = (margin + (f64::from(span) - 0.5) * pitch, hz);
    for (&monday, members) in &weeks {
        cancel.check()?;
        let i0 = (monday - first).num_days(); // may be before the period starts
        let (x0, bw) = (margin + i0 as f64 * pitch + 0.45 * pitch, 6.1 * pitch);
        let per_day: Vec<(u32, &[String])> = members
            .iter()
            .map(|&d| (d.weekday().num_days_from_monday(), days.get(d)))
            .collect();
        let most = per_day.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
        let rows = if most > 0 {
            2.max(most + 1)
        } else {
            *rng.choice(&[1, 2, 2, 3])
        };
        let bh = (rows as f64 + 0.7) * row_h;
        let y0 = hz - bh;
        let main = main_repo(&per_day).map(|r| colour[r]);
        let cell = bw / 7.0;
        let (ww, wh) = (cell * 0.56, row_h * 0.56);
        let (tall, mast) = (rows >= 4, rows >= 9);
        for ctx in [&b, &g] {
            let is_glow = std::ptr::eq(ctx, &raw const g);
            ctx.rectangle(x0, y0, bw, bh);
            if tall {
                // a block on the roof
                ctx.rectangle(x0 + bw * 0.30, y0 - 0.5 * row_h, bw * 0.40, 0.5 * row_h);
            }
            set_rgb(ctx, if is_glow { [0.0; 3] } else { dark });
            ctx.fill().must();
            if is_glow && main.is_none() {
                continue; // empty weeks do not glow
            }
            let alpha = match main {
                Some(_) if is_glow => 0.55,
                Some(_) => 0.9,
                None => 0.7,
            };
            set_rgba(ctx, main.unwrap_or(edge_dim), alpha);
            ctx.set_line_width((if is_glow { 4.5 } else { 1.8 }) * s);
            ctx.rectangle(x0, y0, bw, bh);
            if tall {
                ctx.rectangle(x0 + bw * 0.30, y0 - 0.5 * row_h, bw * 0.40, 0.5 * row_h);
            }
            if mast {
                // and an antenna on the tallest
                ctx.move_to(x0 + bw * 0.5, y0 - 0.5 * row_h);
                ctx.line_to(x0 + bw * 0.5, y0 - (0.5 + 0.12 * rows as f64) * row_h);
            }
            ctx.move_to(x0, y0 + 0.28 * row_h); // roof ledge
            ctx.line_to(x0 + bw, y0 + 0.28 * row_h);
            ctx.stroke().must();
        }
        for &(wd, repos) in &per_day {
            let mut repos: Vec<&str> = repos.iter().map(String::as_str).collect();
            repos.sort_by_key(|r| std::cmp::Reverse(counts[r]));
            // which floors are lit: scattered, like a real building
            let mut slots: Vec<usize> = (0..rows).collect();
            Random::new(i128::from(monday.num_days_from_ce()) * 7 + i128::from(wd))
                .shuffle(&mut slots);
            let lit: HashMap<usize, &str> = slots.into_iter().zip(repos).collect();
            let wx = x0 + cell * f64::from(wd) + (cell - ww) / 2.0;
            for row in 0..rows {
                let wy = y0 + row_h * (0.55 + row as f64);
                if let Some(repo) = lit.get(&row) {
                    for ctx in [&b, &g] {
                        let a = if std::ptr::eq(ctx, &raw const b) {
                            0.95
                        } else {
                            0.85
                        };
                        set_rgba(ctx, colour[repo], a);
                        ctx.rectangle(wx, wy, ww, wh);
                        ctx.fill().must();
                    }
                } else {
                    set_rgb(&b, unlit);
                    b.rectangle(wx, wy, ww, wh);
                    b.fill().must();
                }
            }
        }
        if members.contains(&today) {
            let wd = f64::from(today.weekday().num_days_from_monday());
            beacon = (x0 + cell * (wd + 0.5), y0);
        }
    }

    // Today: a beacon above today's column of this week's building
    let (tx, ty) = beacon;
    for ctx in [&b, &g] {
        let is_base = std::ptr::eq(ctx, &raw const b);
        let beam = LinearGradient::new(0.0, ty, 0.0, ty - 0.42 * hf);
        beam.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, if is_base { 0.75 } else { 0.6 });
        beam.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
        ctx.set_source(&beam).must();
        ctx.set_line_width(3.0 * s);
        ctx.move_to(tx, ty);
        ctx.line_to(tx, ty - 0.42 * hf);
        ctx.stroke().must();
        ctx.set_source_rgb(1.0, 0.3, 0.4);
        ctx.arc(tx, ty - 6.0 * s, 6.0 * s, 0.0, 2.0 * PI);
        ctx.fill().must();
    }
    cancel.check()?;

    // Put sky and city together, then mirror them in the water
    drop((b, g));
    let img = read_bgrx(&base);
    let glow_img = read_bgrx(&glow);
    drop((base, glow));
    let small = pil::resize(&glow_img, width / 4, height / 4, Resample::Bilinear);
    drop(glow_img);
    let wide = pil::resize(
        &pil::gaussian_blur(&small, 14.0 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let tight = pil::resize(
        &pil::gaussian_blur(&small, 3.0 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let mut img = pil::screen(&img, &pil::screen(&wide, &tight));
    drop((wide, tight));
    cancel.check()?;

    let hy = hz.round_ties_even() as u32;
    let depth = height - hy;
    let water = pil::transpose(
        &pil::crop(&img, 0, hy as i32 - depth as i32, width as i32, hy as i32),
        Flip::TopBottom,
    );
    let water = pil::gaussian_blur(&water, 2.5 * s);
    // Ripples: shift every few rows a little sideways, more towards the front
    let mut rippled = pil::new("RGB", width, depth, (0, 0, 0, 0));
    let (df, mut y) = (f64::from(depth), 0u32);
    while y < depth {
        let yf = f64::from(y);
        let band = 2u32.max(((2.0 + 10.0 * yf / df) * s).round_ties_even() as u32);
        let wave = (yf * 0.11 / s + rng.uniform(0.0, 1.0)).sin();
        let shift = (wave * (2.0 + 14.0 * yf / df) * s).round_ties_even() as i32;
        let strip = pil::crop(&water, 0, y as i32, width as i32, (y + band) as i32);
        pil::paste(
            &mut rippled,
            &pil::offset(&strip, shift, 0),
            0,
            y as i32,
            None,
        );
        y += band;
    }
    drop(water);
    let fade: Vec<u8> = (0..depth)
        .map(|y| (255.0 * (0.55 - 0.40 * f64::from(y) / df)).round_ties_even() as u8)
        .collect();
    let fade = pil::resize(
        &pil::from_l(1, depth, &fade),
        width,
        depth,
        Resample::Nearest,
    );
    let t = hexc("#04020e").map(|c| (255.0 * c).round_ties_even() as u8);
    let tint = pil::new("RGB", width, depth, (t[0], t[1], t[2], 0));
    pil::paste(
        &mut img,
        &pil::composite(&rippled, &tint, &fade),
        0,
        hy as i32,
        None,
    );
    drop((rippled, tint, fade));
    cancel.check()?;

    // A neon grid on the water, running to the horizon under the sun
    let cover = ImageSurface::create(Format::ARgb32, width as i32, height as i32)?;
    let c = Context::new(&cover)?;
    let grid = hexc("#ff3dc8");
    for (wide, alpha) in [(7.0, 0.10), (1.8, 0.55)] {
        // a soft glow, then the line itself
        let mut z = 1.0;
        while z < 60.0 {
            let y = hz + (hf - hz) / z;
            set_rgba(&c, grid, alpha * py_min(1.0, 5.0 / z));
            c.set_line_width(wide * s * py_min(1.0, 3.0 / z + 0.35));
            c.move_to(0.0, y);
            c.line_to(wf, y);
            c.stroke().must();
            z *= 1.22;
        }
        let fan = LinearGradient::new(0.0, hz, 0.0, hf);
        fan.add_color_stop_rgba(0.0, grid[0], grid[1], grid[2], 0.0);
        fan.add_color_stop_rgba(0.2, grid[0], grid[1], grid[2], alpha * 0.35);
        fan.add_color_stop_rgba(1.0, grid[0], grid[1], grid[2], alpha);
        c.set_source(&fan).must();
        c.set_line_width(wide * s);
        for k in -60..=60 {
            let k = f64::from(k);
            c.move_to(sx + k * 0.012 * wf, hz);
            c.line_to(sx + k * 0.16 * wf, hf);
        }
        c.stroke().must();
    }

    // Month names along the waterline, and which colour is which repository
    c.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Normal);
    c.set_source_rgba(1.0, 0.4, 0.85, 0.8);
    c.set_line_width(2.0 * s);
    c.move_to(0.0, hz);
    c.line_to(wf, hz);
    c.stroke().must();
    c.set_font_size(26.0 * s);
    for i in 0..span {
        let day = first + Days::new(u64::from(i));
        if day.day() == 1 {
            let x = margin + f64::from(i) * pitch;
            c.set_source_rgba(1.0, 1.0, 1.0, 0.35);
            c.move_to(x, hz);
            c.line_to(x, hz + 14.0 * s);
            c.stroke().must();
            c.set_source_rgba(1.0, 1.0, 1.0, 0.6);
            c.move_to(x + 8.0 * s, hz + 34.0 * s);
            let fmt = if day.month() == 1 || i < 31 {
                "%b %Y"
            } else {
                "%b"
            };
            c.show_text(&day.format(fmt).to_string().to_uppercase())
                .must();
        }
    }
    if p.legend {
        c.set_font_size(24.0 * s);
        let (mut x, y) = (margin, hf - 30.0 * s);
        for (name, n) in ranked.iter().take(REPO_COLOURS.len()) {
            set_rgba(&c, colour[name.as_str()], 0.9);
            c.rectangle(x, y - 16.0 * s, 16.0 * s, 16.0 * s);
            c.fill().must();
            let label = format!("{name}  {n}");
            c.set_source_rgba(1.0, 1.0, 1.0, 0.55);
            c.move_to(x + 26.0 * s, y);
            c.show_text(&label).must();
            let advance = c.text_extents(&label).map_or(0.0, |e| e.x_advance());
            x += 26.0 * s + advance + 40.0 * s;
        }
    }
    drop(c);
    let over = read_surface(&cover, pil::from_cairo_premultiplied);
    drop(cover);
    let img = pil::convert(
        &pil::alpha_composite(&pil::convert(&img, "RGBA"), &over),
        "RGB",
    );
    drop(over);
    cancel.check()?;

    let noise = pil::convert(&pil::noise(width, height, 10.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);

    // Old-screen finish: a slight colour fringe, scanlines, darker corners
    let shift = 1i32.max((2.0 * s).round_ties_even() as i32);
    let bands = pil::split(&img);
    let img = pil::merge(
        "RGB",
        &[
            pil::offset(&bands[0], shift, 0),
            bands[1].clone(),
            pil::offset(&bands[2], -shift, 0),
        ],
    );
    drop(bands);
    let vig = pil::resize(&pil::radial_gradient(), width, height, Resample::Bilinear);
    let vig = pil::point(&vig, |v| {
        (255.0 * (1.0 - 0.28 * py_pow(f64::from(v) / 255.0, 2.0))).trunc()
    });
    let pitch_px = 2u32.max((4.0 * s).round_ties_even() as u32);
    let lines: Vec<u8> = (0..height)
        .map(|y| {
            if y % pitch_px == pitch_px - 1 {
                222
            } else {
                255
            }
        })
        .collect();
    let lines = pil::resize(
        &pil::from_l(1, height, &lines),
        width,
        height,
        Resample::Nearest,
    );
    let mult = pil::multiply(&vig, &lines);
    Ok(pil::multiply(
        &img,
        &pil::merge("RGB", &[mult.clone(), mult.clone(), mult]),
    ))
}

/// The repository with the most commits in a week (the first seen of equal
/// ones), or `None` for an empty week.
fn main_repo<'a>(per_day: &[(u32, &'a [String])]) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for r in per_day.iter().flat_map(|(_, v)| v.iter()) {
        match counts.iter_mut().find(|(n, _)| *n == r) {
            Some(c) => c.1 += 1,
            None => counts.push((r, 1)),
        }
    }
    // max() keeps the first of equal counts
    let mut best: Option<(&str, usize)> = None;
    for (r, n) in counts {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((r, n));
        }
    }
    best.map(|(r, _)| r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn ordinal_is_pythons() {
        // datetime.date(2026, 11, 30).toordinal()
        assert_eq!(day("2026-11-30").num_days_from_ce(), 739_950);
    }

    #[test]
    fn ranking_keeps_first_appearance() {
        let mut h = History::new();
        h.add(day("2026-01-02"), "b");
        h.add(day("2026-01-01"), "a");
        h.add(day("2026-01-02"), "c");
        h.add(day("2026-01-01"), "a");
        h.add(day("2026-01-02"), "b");
        let ranked = h.repos_by_count();
        assert_eq!(ranked, [("b".into(), 2), ("a".into(), 2), ("c".into(), 1)]);
        assert_eq!(h.get(day("2026-01-02")), ["b", "c", "b"]);
        assert_eq!((h.day_count(), h.commit_count(), h.repo_count()), (2, 5, 3));
    }

    #[test]
    fn main_repo_prefers_first_of_equal() {
        let a = ["x".to_string(), "y".to_string()];
        let b = ["y".to_string(), "x".to_string()];
        assert_eq!(main_repo(&[(0, &a), (1, &b)]), Some("x"));
        assert_eq!(main_repo(&[(0, &[])]), None);
    }
}
