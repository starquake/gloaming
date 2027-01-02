//! Terminal: a Unix that never was, on glowing glass and on paper.

use super::light::{Eye, Ray, Walk, march, normal};
use super::maths::{V3, cos, exp, fbm2, hash, noise2, sin, sin_cos, smooth, v3};
use super::pixels::{ACROSS, DOWN, Page, tube};
use super::solid::detail;
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "terminal",
    title: "Terminal",
    about: "Sessions on a Unix that never was, on glowing glass and on paper",
    style_hint: "What the text is on",
    styles: &[
        Style {
            name: "tube",
            about: "the glass of an old terminal, seen from close by",
        },
        Style {
            name: "panes",
            about: "windows hanging in the dark",
        },
        Style {
            name: "rain",
            about: "letters falling onto a wet floor",
        },
        Style {
            name: "paper",
            about: "what came out of the printer",
        },
    ],
    palettes: &[
        Palette {
            name: "greenscreen",
            colours: [
                "#010a04", "#0c4a24", "#d8ffe0", "#3aff7a", "#b8ff5a", "#2ad0a0",
            ],
        },
        Palette {
            name: "ambershell",
            colours: [
                "#0c0601", "#5a3008", "#ffeccc", "#ffa82a", "#ffd86a", "#ff7a2a",
            ],
        },
        Palette {
            name: "tideshell",
            colours: [
                "#02141a", "#1c4a56", "#f4ead0", "#2aa8a0", "#d8a020", "#e0582a",
            ],
        },
        Palette {
            name: "midnightshell",
            colours: [
                "#05060f", "#2a3260", "#eceeff", "#7a9aff", "#ff7ac0", "#5ae0d0",
            ],
        },
        Palette {
            name: "whiteprint",
            colours: [
                "#060709", "#3a4a5a", "#f6f8fa", "#c8d4e0", "#6ab0ff", "#ff6a5a",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "letters",
            title: "Letters",
            hint: "How large the letters are",
            min: 0.6,
            max: 1.7,
        },
        Slider {
            key: "glow",
            title: "Glow",
            hint: "How brightly they shine",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "depth",
            title: "Depth",
            hint: "How soon what is near and far goes out of focus",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "tilt",
            title: "Tilt",
            hint: "From how far aside it is seen",
            min: 0.0,
            max: 1.8,
        },
    ],
    switch: None,
    build,
};

const TUBE: usize = 0;
const PANES: usize = 1;
const RAIN: usize = 2;

// The numbers of the colours on the pages.
const GROUND: u8 = 0;
const TEXT: u8 = 1;
const HEAD: u8 = 2;
const HOT: u8 = 3;
const WARN: u8 = 4;
const DIM: u8 = 5;
const BAR: u8 = 6;

/// A window hanging in the air.
struct Pane {
    at: V3,
    /// Its directions across, down and towards the eye.
    across: V3,
    down: V3,
    face: V3,
    /// Half its width and height.
    half: (f32, f32),
    page: Page,
}

struct Desk {
    eye: Eye,
    style: usize,
    cols: Colours,
    inks: [V3; 7],
    page: Page,
    panes: Vec<Pane>,
    /// The size of a dot on the glass or the paper.
    dot: f32,
    half: f32,
    /// The radius of the ball the tube is part of.
    glass: f32,
    glow: f32,
    depth: f32,
    side: f32,
    sheet: i32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [letters, glow, depth, tilt] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let inks = [
        c.deep * 0.2,
        c.main.mix(c.light, 0.35),
        c.main,
        c.accent,
        c.extra,
        c.main.mix(c.mist, 0.72),
        c.main.mix(c.light, 0.15) * 0.8,
    ];
    let mut desk = Desk {
        eye: Eye::new(v3(0.0, 0.0, -3.0), V3::ZERO, 0.4),
        style: b.style,
        cols: c,
        inks,
        page: Page::new(1, 1, GROUND),
        panes: Vec::new(),
        dot: 0.004,
        half: 1.0,
        glass: 7.0,
        glow,
        depth,
        side,
        sheet,
    };
    match b.style {
        TUBE => {
            let rows = (30.0 / letters).round().max(9.0);
            desk.dot = 2.0 / (rows * DOWN as f32);
            // A wide tube is flatter, and goes on past the far side of the
            // picture: seen from beside it, that side is small.
            let more = (b.wide - 1.8).max(0.0);
            desk.half = (b.wide * 1.02).max(1.2) + 0.30 * more;
            desk.glass = 7.0 + 5.0 * more;
            let cols = (2.0 * desk.half / desk.dot / ACROSS as f32).max(24.0);
            desk.page = Page::new(cols as usize, rows as usize, GROUND);
            session(&mut desk.page, sheet);
            // From the side the lines begin on.
            let lean = -tilt;
            let from = v3(lean * 0.80 - 0.10 - 0.42 * more, 0.42 * tilt, -2.75);
            let to = v3(-0.12 - 0.08 * tilt - 0.42 * more, 0.02, 0.0);
            desk.eye = Eye::new(from, to, 0.375);
        }
        PANES => panes(b, &mut desk, side * tilt, letters),
        RAIN => {
            desk.dot = 0.0125 * letters;
            desk.eye = Eye::new(v3(0.0, 1.5, -3.0), v3(side * 0.5 * tilt, 1.05, 3.0), 0.50);
        }
        _ => {
            desk.dot = 0.0098 * letters;
            desk.half = 134.0 * ACROSS as f32 * desk.dot * 0.5;
            desk.page = Page::new(132, 330, GROUND);
            print(&mut desk.page, sheet);
            let lean = side * tilt;
            let from = v3(-lean * 1.2, 3.5, -3.1);
            desk.eye = Eye::new(from, v3(lean * 0.12, 0.0, 0.25), 0.40);
        }
    }
    Box::new(desk)
}

fn panes(b: &mut Brief, desk: &mut Desk, lean: f32, letters: f32) {
    let sheet = desk.sheet;
    let tan = 0.42;
    desk.eye = Eye::new(v3(lean * 0.5, 0.15, -4.0), v3(0.0, 0.0, 2.0), tan);
    // From the back to the front; the clearest in the middle distance.
    let count = (7.0 + 4.0 * b.wide) as i32;
    for i in 0..count {
        let near = i as f32 / (count - 1) as f32;
        let z = 5.5 - 5.3 * near;
        // One after the other over the whole width, no two alike.
        let turn = (i as f32 * 0.618 + 0.13).fract() * 2.0 - 1.0;
        let reach = (z + 4.0) * tan;
        let (x, y) = (turn * reach * b.wide * 0.86, reach * b.uniform(-0.62, 0.62));
        let kind = i % 7;
        let (cols, rows) = [
            (46, 18),
            (34, 22),
            (52, 14),
            (40, 20),
            (30, 12),
            (58, 12),
            (38, 24),
        ][kind as usize];
        let mut page = Page::new(cols, rows, GROUND);
        window(&mut page, kind, sheet + i);
        let dot = 0.0062 * letters;
        let half = (
            cols as f32 * ACROSS as f32 * dot * 0.5,
            rows as f32 * DOWN as f32 * dot * 0.5,
        );
        let (s, k) = sin_cos(-0.22 * turn * (0.4 + lean.abs()) + 0.10 * lean);
        let (u, v) = sin_cos(b.uniform(-0.05, 0.05));
        let across = v3(k, 0.0, s);
        let down = v3(-s * u, -v, k * u);
        desk.panes.push(Pane {
            at: v3(x, y, z),
            across,
            down,
            face: across.cross(down).unit(),
            half,
            page,
        });
    }
    desk.dot = 0.0062 * letters;
    // The nearest first: they are looked through in that order.
    desk.panes.reverse();
}

const NAMES: [&str; 26] = [
    "attic",
    "beacon",
    "cinder",
    "dew",
    "ember",
    "ferry",
    "gravel",
    "heron",
    "ivy",
    "juniper",
    "kelp",
    "loom",
    "moss",
    "nettle",
    "orchard",
    "pebble",
    "quill",
    "reed",
    "sprout",
    "thistle",
    "umber",
    "vane",
    "willow",
    "yarn",
    "zinc",
    "lighthouse",
];
const TOOLS: [&str; 14] = [
    "mothd",
    "tidectl",
    "lampd",
    "sh",
    "awk",
    "sort",
    "nightly",
    "cc1",
    "init",
    "cron",
    "gullwatch",
    "ed",
    "fogger",
    "make",
];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// How many kinds of command there are.
const KINDS: i32 = 10;

/// What the compiler has to say at the end.
const WARNINGS: [&str; 5] = [
    "lamp.o: warning: it is getting dark",
    "fog.o: warning: unused variable 'horizon'",
    "tide.o: warning: comparison is always late",
    "gull.o: warning: implicit declaration of 'mine'",
    "keeper.o: warning: control reaches end of shift",
];

/// The last line of the message of the day, short enough for its box.
const NOTICES: [&str; 5] = [
    "Please feed the daemon.",
    "Please do not feed the gulls.",
    "Fog ordered. Fog delivered.",
    "The kettle is not a peripheral.",
    "Backups are on Tuesday. Probably.",
];

const FORTUNES: [&str; 13] = [
    "A watched pipe never boils.",
    "There is no place like /home.",
    "The night is long, but so is the log.",
    "He who greps last, greps best.",
    "Any sufficiently old bug is a tradition.",
    "A daemon fed is a daemon quiet.",
    "Nothing is as permanent as /tmp.",
    "Low tide shows who made no backup.",
    "It worked yesterday. So did the lamp.",
    "Core dumped. Better out than in.",
    "You will meet a tall, dark segmentation fault.",
    "Root is a state of mind.",
    "Today is a good day to read the manual.",
];

/// Short things somebody typed, and what the machine made of them.
const ASIDES: [(&str, &[&str]); 12] = [
    (
        "who",
        &[
            "keeper   tty0    Oct  3 04:12",
            "gull     roof    (uninvited)",
        ],
    ),
    ("whoami", &["keeper, last time anyone checked"]),
    ("mail", &["No mail. The gulls got to it first."]),
    ("man fog", &["No manual entry for fog. Look outside."]),
    ("rm -r /shore/fog", &["rm: /shore/fog: it comes back"]),
    ("sleep 28800", &["sleep: and who would mind the lamp?"]),
    (
        "write gull",
        &["write: gull is not logged on, merely present"],
    ),
    ("date", &["Thu Oct 12 03:14:07 FOG 1978"]),
    ("lampctl status", &["lamp: on", "keeper: mostly"]),
    ("ping ship", &["ship is alive, and waves back"]),
    ("kill -9 gull", &["kill: gull: no such process, sadly"]),
    ("cat tea", &["cat: tea: gone cold"]),
];

struct Dice {
    sheet: i32,
    n: i32,
}

impl Dice {
    fn roll(&mut self) -> f32 {
        self.n += 1;
        hash(self.n, 5, self.sheet)
    }

    fn up_to(&mut self, most: i32) -> i32 {
        ((self.roll() * most as f32) as i32).min(most - 1)
    }

    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.up_to(list.len() as i32) as usize]
    }
}

/// One thing somebody typed, and the answer: lines with their inks.
fn command(kind: i32, d: &mut Dice) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut say = |text: String, ink: u8| out.push((text, ink));
    match kind {
        0 => {
            say("$ ls -l".into(), HOT);
            say(format!("total {}", 40 + d.up_to(400)), DIM);
            for _ in 0..7 {
                let name = d.of(&NAMES);
                let folder = d.roll() < 0.3;
                let bits = if folder {
                    "drwxr-xr-x"
                } else {
                    ["-rw-r--r--", "-rwxr-xr-x", "-rw-------"][d.up_to(3) as usize]
                };
                let end = if folder {
                    "/"
                } else {
                    ["", ".c", ".h", ".txt", ".sh", ".tar"][d.up_to(6) as usize]
                };
                let (links, size) = (1 + d.up_to(9), d.up_to(90_000));
                let (day, hour, minute) = (1 + d.up_to(28), d.up_to(24), d.up_to(60));
                say(
                    format!(
                        "{bits} {links:>2} keeper  tide {size:>7} Oct {day:>2} {hour:02}:{minute:02} {name}{end}"
                    ),
                    if folder { HEAD } else { TEXT },
                );
            }
        }
        1 => {
            say("$ uptime".into(), HOT);
            let (h, m, days) = (d.up_to(24), d.up_to(60), 100 + d.up_to(3000));
            say(
                format!(
                    " {h:02}:{m:02}  up {days} days,  1 keeper,  load average: 0.{:02}, 0.{:02}, 0.0{}",
                    d.up_to(99),
                    d.up_to(99),
                    d.up_to(9)
                ),
                TEXT,
            );
        }
        2 => {
            say("$ make lighthouse".into(), HOT);
            for _ in 0..5 {
                let name = d.of(&NAMES);
                say(format!("cc -O -c {name}.c"), TEXT);
            }
            say("ld -o lighthouse *.o -llamp -lfog".into(), TEXT);
            say(d.of(&WARNINGS).into(), WARN);
        }
        3 => {
            say("$ df".into(), HOT);
            say(
                "Filesystem   blocks     used    avail  use%  mounted on".into(),
                DIM,
            );
            for (disk, on) in [
                ("/dev/rk0", "/"),
                ("/dev/rk1", "/usr"),
                ("/dev/fog0", "/shore"),
                ("/dev/tide", "/sea"),
            ] {
                let used = d.up_to(9000);
                say(
                    format!(
                        "{disk:<10} {:>8} {used:>8} {:>8}  {:>3}%  {on}",
                        9600,
                        9600 - used,
                        used / 96
                    ),
                    if used > 8300 { WARN } else { TEXT },
                );
            }
        }
        4 => {
            say("$ cat motd".into(), HOT);
            let edge = "  +-------------------------------------+";
            say(edge.into(), HEAD);
            for line in [
                "Welcome to HARBOR, a quiet system.",
                "The tide table is in /usr/tide.",
                d.of(&NOTICES),
            ] {
                say(format!("  |  {line:<35}|"), HEAD);
            }
            say(edge.into(), HEAD);
        }
        5 => {
            say("$ ps ax | sort -rn | head -6".into(), HOT);
            for _ in 0..6 {
                let (id, m, s) = (d.up_to(30_000), d.up_to(90), d.up_to(60));
                let name = d.of(&TOOLS);
                say(
                    format!("{id:>6} tty{}  S  {m:>3}:{s:02} {name}", d.up_to(8)),
                    TEXT,
                );
            }
        }
        6 => {
            say("$ grep -n lamp *.c | wc -l".into(), HOT);
            say(format!("     {}", d.up_to(900)), TEXT);
        }
        7 => {
            say("$ cal".into(), HOT);
            say("    October".into(), HEAD);
            say(" S  M Tu  W Th  F  S".into(), DIM);
            let first = d.up_to(7);
            for week in 0..6 {
                let line: String = (0..7)
                    .map(|k| {
                        let day = week * 7 + k - first + 1;
                        if (1..=31).contains(&day) {
                            format!("{day:>2} ")
                        } else {
                            "   ".into()
                        }
                    })
                    .collect();
                say(line, TEXT);
            }
        }
        8 => {
            say("$ fortune".into(), HOT);
            say(d.of(&FORTUNES).into(), HEAD);
        }
        _ => {
            let (asked, said) = ASIDES[d.up_to(ASIDES.len() as i32) as usize];
            say(format!("$ {asked}"), HOT);
            for line in said {
                say((*line).into(), TEXT);
            }
        }
    }
    say(String::new(), TEXT);
    out
}

/// A page full of what was typed and answered.
pub(crate) fn session(page: &mut Page, sheet: i32) {
    let mut d = Dice { sheet, n: 0 };
    // In a wide picture there is more than one column of it.
    let across = (page.cols / 72).max(1);
    let each = page.cols / across;
    for i in 0..across {
        let mut lines = Vec::new();
        let mut kind = d.up_to(KINDS);
        while lines.len() < page.rows {
            lines.extend(command(kind, &mut d));
            kind = (kind + 1 + d.up_to(3)) % KINDS;
        }
        let skip = lines.len() + 1 - page.rows;
        for (y, (text, ink)) in lines[skip..].iter().enumerate() {
            let text: String = text.chars().take(each.saturating_sub(3)).collect();
            page.write(i * each + 1, y, &text, *ink);
        }
        page.write(i * each + 1, page.rows - 1, "$ █", TEXT);
        if i > 0 {
            for y in 0..page.rows {
                page.write(i * each - 1, y, "│", DIM);
            }
        }
    }
}

/// What the printer made: a session, and drawings out of letters.
fn print(page: &mut Page, sheet: i32) {
    let mut d = Dice { sheet, n: 0 };
    let mut y = 1;
    while y < page.rows {
        if d.roll() < 0.42 {
            // A curve, plotted sideways.
            let (a, b, k) = (
                0.10 + 0.2 * d.roll(),
                0.03 + 0.05 * d.roll(),
                d.roll() * 6.0,
            );
            page.write(4, y, "TIDE AT THE PIER, BY THE HOUR", HEAD);
            for i in 0..34 {
                let t = i as f32;
                let high = 40.0 + 26.0 * sin(t * a + k) + 12.0 * sin(t * b * 7.0);
                page.write(
                    4,
                    y + 2 + i,
                    &format!("{:02}:00 I{}*", i % 24, "-".repeat(high.max(0.0) as usize)),
                    TEXT,
                );
            }
            y += 39;
        } else {
            let kind = d.up_to(KINDS);
            for (text, ink) in command(kind, &mut d) {
                page.write(4, y, &text, ink);
                let n = d.up_to(9);
                if text.len() < 60 && n < 4 {
                    page.write(84, y, &format!("; {} {}", d.of(&NAMES), d.of(&TOOLS)), DIM);
                }
                y += 1;
            }
        }
        page.write(
            120,
            y.min(page.rows - 1),
            &format!("PAGE {}", y / 33 + 1),
            DIM,
        );
    }
}

/// One of the windows.
fn window(p: &mut Page, kind: i32, sheet: i32) {
    let mut d = Dice { sheet, n: 40 };
    let (w, h) = (p.cols, p.rows);
    let title = ["log", "top", "make", "tree", "clock", "tide", "dump"][kind as usize];
    p.mark(0, 0, w, GROUND, BAR);
    p.write(1, 0, &format!("{title} -- harbor"), GROUND);
    p.write(w - 4, 0, "- x", GROUND);
    match kind {
        0 => {
            for y in 1..h {
                let (hour, m, s) = (3 + y / 9, (y * 7) % 60, d.up_to(60));
                let bad = d.roll() < 0.12;
                let word = d.of(if bad {
                    &[
                        "lamp flickered",
                        "fog too thick",
                        "gull on antenna",
                        "gull is back",
                        "tea went cold",
                        "keeper asleep",
                    ]
                } else {
                    &[
                        "lamp on",
                        "ship passed",
                        "tide turned",
                        "rotated log",
                        "all quiet",
                        "bell rung",
                        "kettle on",
                        "gull left",
                        "nothing to report",
                    ]
                });
                p.write(1, y, &format!("{hour:02}:{m:02}:{s:02}"), DIM);
                p.write(10, y, d.of(&TOOLS), HEAD);
                p.write(20, y, word, if bad { WARN } else { TEXT });
            }
        }
        1 => {
            for k in 0..4 {
                let part = d.roll();
                let long = w - 12;
                let full = (part * long as f32) as usize;
                p.write(1, 2 + k, &format!("cpu{k}"), DIM);
                p.write(
                    6,
                    2 + k,
                    &"█".repeat(full),
                    if part > 0.8 { WARN } else { HEAD },
                );
                p.write(6 + full, 2 + k, &"░".repeat(long - full), DIM);
            }
            p.write(1, 7, "   PID  CPU%  NAME", HOT);
            for y in 8..h {
                let share = 60.0 * exp(-(y as f32 - 8.0) * 0.5);
                p.write(
                    1,
                    y,
                    &format!("{:>6} {share:>5.1}  {}", d.up_to(30_000), d.of(&TOOLS)),
                    TEXT,
                );
            }
        }
        2 => {
            for y in 1..h - 1 {
                let name = d.of(&NAMES);
                let done = y * 100 / (h - 1);
                p.write(1, y, &format!("[{done:>3}%] "), HOT);
                p.write(8, y, &format!("cc -O2 -Wall -c {name}.c -o {name}.o"), TEXT);
            }
            let full = (w - 4) * 2 / 3;
            p.write(
                1,
                h - 1,
                &format!("{}{}", "█".repeat(full), "░".repeat(w - 4 - full)),
                HEAD,
            );
        }
        3 => {
            p.write(1, 1, "/shore", HOT);
            for y in 2..h {
                let deep = (d.up_to(3) as usize).min(y - 2);
                let folder = deep < 2 && d.roll() < 0.4;
                let bars = "│   ".repeat(deep);
                p.write(1, y, &format!("{bars}├── "), DIM);
                p.write(
                    5 + 4 * deep,
                    y,
                    d.of(&NAMES),
                    if folder { HEAD } else { TEXT },
                );
            }
        }
        4 => {
            // Large figures made of blocks.
            let text = format!("{:02}:{:02}", d.up_to(24), d.up_to(60));
            for (i, c) in text.chars().enumerate() {
                let rows = match c {
                    '0' => [7, 5, 5, 5, 7],
                    '1' => [2, 6, 2, 2, 7],
                    '2' => [7, 1, 7, 4, 7],
                    '3' => [7, 1, 3, 1, 7],
                    '4' => [5, 5, 7, 1, 1],
                    '5' => [7, 4, 7, 1, 7],
                    '6' => [7, 4, 7, 5, 7],
                    '7' => [7, 1, 1, 2, 2],
                    '8' => [7, 5, 7, 5, 7],
                    '9' => [7, 5, 7, 1, 7],
                    _ => [0, 2, 0, 2, 0],
                };
                for (y, row) in rows.into_iter().enumerate() {
                    for x in 0..3 {
                        if (row >> (2 - x)) & 1 == 1 {
                            p.put(1 + i * 6 + 2 * x, 3 + y, '█', HEAD, GROUND);
                            p.put(2 + i * 6 + 2 * x, 3 + y, '█', HEAD, GROUND);
                        }
                    }
                }
            }
            p.write(
                9,
                h - 2,
                &format!("{} {} Oct", d.of(&DAYS), 1 + d.up_to(31)),
                TEXT,
            );
        }
        5 => {
            let k = d.roll() * 6.0;
            for x in 1..w - 1 {
                let v = 0.5 + 0.3 * sin(x as f32 * 0.16 + k) + 0.15 * sin(x as f32 * 0.41);
                let top = h - 1 - (v * (h - 3) as f32) as usize;
                for y in top..h {
                    let c = if y == top {
                        '█'
                    } else if y < top + 3 {
                        '▒'
                    } else {
                        '░'
                    };
                    p.put(x, y, c, if y == top { HOT } else { HEAD }, GROUND);
                }
            }
        }
        _ => {
            for y in 1..h {
                p.write(1, y, &format!("{:05x}", y * 8 + 0x3f0), DIM);
                for k in 0..8 {
                    let byte = d.up_to(256);
                    p.write(
                        7 + k * 3,
                        y,
                        &format!("{byte:02x}"),
                        if byte == 0 { DIM } else { TEXT },
                    );
                }
            }
        }
    }
}

impl Desk {
    fn ink(&self, n: u8) -> V3 {
        self.inks[usize::from(n) % 7]
    }

    fn tube(&self, ray: Ray, px: f32) -> Shot {
        let c = &self.cols;
        // The glass: part of a large ball, its middle nearest.
        let middle = v3(0.0, 0.0, self.glass);
        let (a, b) = (ray.d, ray.o - middle);
        let k = a.dot(b);
        let in_root = k * k - b.dot(b) + self.glass * self.glass;
        if in_root < 0.0 {
            return (c.deep * 0.1).into();
        }
        let t = -k - in_root.sqrt();
        let p = ray.at(t);
        let n = (p - middle) * (1.0 / self.glass);
        let slant = (-ray.d.dot(n)).max(0.15);
        let (w, h) = self.page.dots();
        let at = (p.x / self.dot + w * 0.5, h * 0.5 - p.y / self.dot);
        let wide = t * px * self.eye.tan / self.dot / slant.sqrt();
        let mut light = self.page.light(at, wide, |n, ink| {
            if ink || n == BAR {
                self.ink(n)
            } else {
                V3::ZERO
            }
        });
        light = light * tube(at, wide, 0.0) * 1.25;
        // The light spreads in the glass, and the ground is never black.
        let noise = 0.8
            + 0.4 * noise2(p.x * 160.0, p.y * 160.0, self.sheet) * detail(wide * self.dot, 0.006);
        light += c.main * (0.022 * noise);
        let edge = (self.half - p.x.abs()).min(1.04 - p.y.abs());
        let inside = smooth(-0.004, 0.02, edge);
        let mut out = light * (inside * self.glow);
        // The frame around it, lit by the glass.
        if edge < 0.05 {
            let off = (0.05 - edge).max(0.0);
            let rim = c.main * (0.035 * self.glow * exp(-off * 9.0)) + c.mist * 0.02;
            let bend = smooth(0.0, 0.05, off);
            out = out.mix(rim * (0.35 + 0.65 * bend), smooth(0.05, 0.02, edge));
        }
        // What the glass mirrors: a lamp somewhere behind.
        let m = ray.d.mirror(n);
        let lamp = m.dot(v3(-self.side * 0.45, 0.42, -0.80).unit()).max(0.0);
        let lamp = lamp * lamp;
        let lamp = lamp * lamp;
        out += c.light * (0.020 * lamp * lamp * lamp * lamp)
            + c.mist * (0.010 * smooth(-0.3, 0.6, m.y));
        let focus = (self.eye.o - v3(-0.45, 0.0, 0.1)).len();
        Shot {
            light: out,
            blur: self.depth
                * 0.0105
                * smooth(0.18, 1.5, (t - focus).abs() / (self.half / 1.8).max(1.0)),
        }
    }

    fn hanging(&self, ray: Ray, px: f32) -> Shot {
        let c = &self.cols;
        let (mut light, mut left) = (V3::ZERO, 1.0f32);
        let mut blur = None;
        for pane in &self.panes {
            let k = ray.d.dot(pane.face);
            if k.abs() < 1e-4 {
                continue;
            }
            let t = (pane.at - ray.o).dot(pane.face) / k;
            if t < 0.4 {
                continue;
            }
            let q = ray.at(t) - pane.at;
            let (x, y) = (q.dot(pane.across), q.dot(pane.down));
            let edge = (pane.half.0 - x.abs()).min(pane.half.1 - y.abs());
            if edge < -0.30 {
                continue;
            }
            let far = smooth(9.5, 3.0, t);
            if edge < 0.0 {
                // The light around a window.
                light += c.main * (0.030 * left * far * self.glow * exp(edge * 22.0));
                continue;
            }
            let at = ((x + pane.half.0) / self.dot, (y + pane.half.1) / self.dot);
            let wide = t * px * self.eye.tan / self.dot;
            let text = pane.page.light(at, wide, |n, ink| {
                if ink {
                    self.ink(n) * if n == GROUND { 0.0 } else { 1.0 }
                } else if n == BAR {
                    self.ink(BAR) * 0.55
                } else {
                    V3::ZERO
                }
            });
            let line = smooth(0.014, 0.008, edge);
            let ground = c
                .deep
                .mix(c.mist, 0.10 + 0.10 * smooth(-1.0, 1.0, -y / pane.half.1));
            let glass = ground * 0.30 + c.main * (0.35 * line);
            light += (text * (0.95 * self.glow * far) + glass * (0.4 + 0.6 * far)) * left;
            let seen = 0.13 + 0.10 * (1.0 - far);
            left *= seen;
            if blur.is_none() {
                blur = Some(t);
            }
            if left < 0.02 {
                break;
            }
        }
        // Behind them a grid of points going on for ever.
        let up = ray.d.y / ray.d.z.max(0.1);
        let back = c.deep * (0.35 + 0.25 * up) + c.mist * (0.10 * exp(-up * up * 14.0));
        let t = 14.0 / ray.d.z.max(0.1);
        let p = ray.at(t);
        let (u, v) = (
            p.x * 1.6 - (p.x * 1.6).round(),
            p.y * 1.6 - (p.y * 1.6).round(),
        );
        let point = smooth(0.05, 0.02, (u * u + v * v).sqrt());
        light += (back + c.main * (0.10 * point)) * left;
        let t = blur.unwrap_or(14.0);
        Shot {
            light,
            blur: self.depth
                * (0.0025 * (t - 6.2).abs()).min(0.012)
                * smooth(0.6, 1.6, (t - 6.2).abs()),
        }
    }

    /// The falling letters along a ray, as far as `most`.
    fn drops(&self, ray: Ray, px: f32, most: f32) -> (V3, f32) {
        const LAYERS: i32 = 26;
        let c = &self.cols;
        let (mut light, mut left) = (V3::ZERO, 1.0f32);
        for i in 0..LAYERS {
            let z = -1.4 + 0.50 * i as f32 + 0.012 * (i * i) as f32;
            let t = (z - ray.o.z) / ray.d.z.max(0.05);
            if t < 0.7 || t > most {
                continue;
            }
            let p = ray.at(t);
            let (cw, ch) = (
                ACROSS as f32 * self.dot * 1.5,
                DOWN as f32 * self.dot * 1.12,
            );
            let x = p.x / cw + 0.37 * i as f32;
            let col = x.floor();
            let own = |k: i32| hash(col as i32 * 31 + k, i, self.sheet);
            if own(0) > 0.36 {
                continue;
            }
            // Its head is at some height, the tail above it.
            let long = 9.0 + 22.0 * own(1);
            let gap = long + 6.0 + 18.0 * own(2);
            let y = p.y / ch + own(3) * gap;
            let row = y.floor();
            let place = row.rem_euclid(gap.floor());
            if place > long {
                continue;
            }
            let bright = exp(-place * 3.4 / long);
            let letter = 33 + (hash(row as i32, col as i32 * 7 + i, self.sheet + 3) * 93.0) as u8;
            let at = (
                (x - col) * 1.5 * ACROSS as f32 - 1.75,
                (1.0 - (y - row)) * 1.12 * DOWN as f32,
            );
            let wide = t * px * self.eye.tan / self.dot;
            let ink = super::pixels::letter(char::from(letter), at, wide);
            if ink <= 0.0 {
                continue;
            }
            let fade = exp(-t * 0.13);
            let tint = if place < 1.0 {
                c.light * 2.3
            } else {
                c.main
                    .mix(c.extra, smooth(4.0, 12.0, t))
                    .mix(c.accent, 0.8 * smooth(0.8, 1.0, own(5)))
                    * bright
            };
            light += tint * (ink * left * fade * self.glow);
            left *= 1.0 - 0.5 * ink * bright;
        }
        (light, left)
    }

    fn rain(&self, ray: Ray, px: f32) -> Shot {
        let c = &self.cols;
        let floor = if ray.d.y < -1e-3 {
            -ray.o.y / ray.d.y
        } else {
            9e9
        };
        let (mut light, left) = self.drops(ray, px, floor.min(24.0));
        let mist = |d: V3| {
            let up = d.y * 3.0 - 0.1;
            c.mist * (0.16 * exp(-up * up)) + c.main * (0.05 * self.glow * exp(-up * up * 3.0))
        };
        if floor < 40.0 {
            // A wet floor, its water moved by what falls into it.
            let p = ray.at(floor);
            let mut slope = (0.0, 0.0);
            let (i, j) = (p.x.floor(), p.z.floor());
            for dz in -1i8..=1 {
                for dx in -1i8..=1 {
                    let (u, v) = (i + f32::from(dx), j + f32::from(dz));
                    let own = |k| hash(u as i32, v as i32, self.sheet + 60 + k);
                    let (x, z) = (p.x - u - own(1), p.z - v - own(2));
                    let r = (x * x + z * z).sqrt();
                    let wave = r - 0.10 - 0.5 * own(3);
                    let k = sin(wave * 60.0) * exp(-wave * wave * 160.0) * (1.0 - own(3));
                    slope.0 += k * x / r.max(0.02);
                    slope.1 += k * z / r.max(0.02);
                }
            }
            let see = detail(floor * px * self.eye.tan, 0.05) * 0.09;
            let rough = 0.012 * noise2(p.x * 3.0, p.z * 3.0, self.sheet);
            let n = v3(slope.0 * see + rough, 1.0, slope.1 * see).unit();
            let m = Ray {
                o: p,
                d: ray.d.mirror(n),
            };
            let (seen, rest) = self.drops(m, px * 1.4, 24.0);
            let slant = 1.0 - ray.d.dot(n).abs();
            let share = 0.12 + 0.88 * slant * slant * slant;
            let wet = (seen + mist(m.d) * rest) * share + c.deep * 0.10;
            let far = exp(-floor * 0.07);
            light += (wet * far + mist(ray.d) * (1.0 - far)) * left;
        } else {
            light += (mist(ray.d) + c.deep * 0.12) * left;
        }
        light.into()
    }

    /// The height of the paper: folds every page, and a wave or two.
    fn sheet_at(&self, x: f32, z: f32) -> f32 {
        let i = (x / (2.0 * self.half + 0.35)).round();
        let own = |k| hash(i as i32, k, self.sheet + 80);
        let z = z + own(1) * 3.0;
        let fold = z / self.page_long();
        let near = fold - fold.round();
        let crease = 0.055
            * exp(-near.abs() * 26.0)
            * if (fold.round() as i32) % 2 == 0 {
                1.0
            } else {
                -0.6
            };
        let wave =
            0.17 * sin(z * 1.15 + own(2) * 6.0) + 0.09 * sin(z * 2.3 + x * 0.35 + own(3) * 6.0);
        0.34 + wave + crease + 0.012 * fbm2(x * 0.9, z * 0.9, self.sheet, 2)
    }

    fn page_long(&self) -> f32 {
        33.0 * DOWN as f32 * self.dot * 1.25
    }

    fn paper(&self, ray: Ray, px: f32) -> Shot {
        let c = &self.cols;
        let pitch = 2.0 * self.half + 0.35;
        let across = |x: f32| x - (x / pitch).round() * pitch;
        let field = |p: V3| {
            let out = across(p.x).abs() - self.half;
            let sheet = (p.y - self.sheet_at(p.x, p.z)).abs() - 0.004;
            let d = if out > 0.0 {
                (sheet * sheet + out * out).sqrt()
            } else {
                sheet
            };
            (d * 0.62).min(p.y)
        };
        let walk = Walk {
            from: 1.8,
            to: 14.0,
            steps: 120,
            pace: 0.95,
            near: px * self.eye.tan * 0.5,
        };
        let Some(t) = march(ray, walk, field) else {
            return (c.deep * 0.2).into();
        };
        let p = ray.at(t);
        let fine = (t * walk.near).max(4e-4);
        let n = normal(p, fine, field);
        // Low light from one side, long soft shadows.
        let l = v3(-self.side * 0.80, 0.50, 0.42).unit();
        let shade = Walk {
            from: 0.02,
            to: 2.5,
            steps: 40,
            pace: 0.9,
            near: 0.004,
        };
        let sun = n.dot(l).max(0.0) * super::light::shadow(p + n * 0.006, l, shade, 9.0, field);
        let fill = c.mist.mix(V3::all(0.6), 0.55) * (0.10 + 0.14 * n.y);
        let lit = c.light.mix(V3::all(0.95), 0.4) * (2.1 * sun * (0.55 + 0.45 * self.glow)) + fill;
        let x = across(p.x);
        let paper = p.y > self.sheet_at(p.x, p.z) - 0.05 && x.abs() < self.half + 0.01;
        let tint = if paper {
            let i = (p.x / pitch).round();
            let z = p.z + hash(i as i32, 1, self.sheet + 80) * 3.0;
            let wide = t * px * self.eye.tan / self.dot;
            let (w, h) = self.page.dots();
            // Lines further apart than on a screen.
            let row = -z / (self.dot * 1.25) + 700.0 * (i + 2.0);
            let at = (x / self.dot + w * 0.5, row.rem_euclid(h));
            let ink = self
                .page
                .light(at, wide, |_, ink| V3::all(f32::from(u8::from(ink))))
                .x;
            // Worn ribbon: lighter here and there.
            let worn = 0.66 + 0.34 * smooth(-0.5, 0.2, noise2(x * 30.0, z * 9.0, self.sheet));
            let bars = (row / DOWN as f32 / 3.0).rem_euclid(2.0);
            let bar = smooth(0.0, 0.03, bars) * smooth(1.0, 0.97, bars);
            let margin = smooth(self.half - 0.24, self.half - 0.25, x.abs());
            let ground = V3::all(0.80).mix(c.light, 0.15);
            let ground = ground.mix(c.main.mix(V3::all(0.9), 0.40) * 0.85, 0.50 * bar * margin);
            // Holes along both sides, and the line to tear them off by.
            let step = z / 0.17;
            let hole = ((x.abs() - self.half + 0.12) * (x.abs() - self.half + 0.12)
                + (step - step.round()) * 0.17 * (step - step.round()) * 0.17)
                .sqrt();
            let tear = smooth(0.006, 0.002, (x.abs() - self.half + 0.235).abs())
                * smooth(-0.2, 0.2, cos(z * 190.0))
                * detail(wide * self.dot, 0.02);
            let fold = z / self.page_long();
            let crease = smooth(0.010, 0.002, (fold - fold.round()).abs());
            let ground = ground * (1.0 - 0.25 * tear - 0.12 * crease);
            if hole < 0.036 {
                c.deep * 0.4
            } else {
                ground.mix(c.deep * 0.35 + V3::all(0.02), (ink * worn * 1.5).min(0.96))
            }
        } else {
            // The dark table under it.
            let grain = 0.7 + 0.5 * fbm2(p.x * 0.8, p.z * 9.0, self.sheet + 9, 4);
            c.mist * (0.10 * grain) + c.deep * 0.3
        };
        let focus = self.eye.o.len() - 0.3;
        Shot {
            light: tint * lit,
            blur: self.depth * 0.012 * smooth(0.35, 3.6, (t - focus).abs()),
        }
    }
}

impl Stage for Desk {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                TUBE | PANES => 1.15,
                RAIN => 1.35,
                _ => 0.80,
            },
            contrast: if self.style > RAIN { 1.32 } else { 1.15 },
            bloom: if self.style > RAIN { 0.03 } else { 0.20 },
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        match self.style {
            TUBE => self.tube(ray, px),
            PANES => self.hanging(ray, px),
            RAIN => self.rain(ray, px),
            _ => self.paper(ray, px),
        }
    }
}
