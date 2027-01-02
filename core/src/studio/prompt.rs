//! Prompt: the text screens of an old home computer, on its curved glass.

use super::maths::{V3, exp, fbm2, hash, noise2, smooth, v3};
use super::pixels::{ACROSS, DOWN, Page, tube};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "prompt",
    title: "Prompt",
    about: "Text screens of an old computer that never was, on curved glass",
    style_hint: "What is on the screen",
    styles: &[
        Style {
            name: "prompt",
            about: "it has just started, and waits",
        },
        Style {
            name: "files",
            about: "two panels full of files",
        },
        Style {
            name: "editor",
            about: "a program being written",
        },
        Style {
            name: "setup",
            about: "the settings nobody dared to touch",
        },
    ],
    palettes: &[
        Palette {
            name: "bluescreen",
            colours: [
                "#0a0aa0", "#5aa0c8", "#e8e8e8", "#58f0f0", "#ffff5a", "#ff5a5a",
            ],
        },
        Palette {
            name: "greyscreen",
            colours: [
                "#0a0a0c", "#6a6a6e", "#d8d8d4", "#a8a8a4", "#ffffff", "#8a8a90",
            ],
        },
        Palette {
            name: "ambertube",
            colours: [
                "#140a02", "#9a5a10", "#ffc060", "#ff9a20", "#ffe0a0", "#d87a10",
            ],
        },
        Palette {
            name: "fourcolours",
            colours: [
                "#08040c", "#8a2a8a", "#f4f4f4", "#ff58ff", "#58ffff", "#c8c8d8",
            ],
        },
        Palette {
            name: "teallabel",
            colours: [
                "#003a3c", "#3a9a94", "#e2f4ec", "#8ae8d0", "#ffd860", "#ff8a5a",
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
            key: "curve",
            title: "Curve",
            hint: "How round the glass is",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "lines",
            title: "Lines",
            hint: "How clearly the lines of the tube are seen",
            min: 0.0,
            max: 1.6,
        },
        Slider {
            key: "age",
            title: "Age",
            hint: "How worn the tube is",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Screen {
    page: Page,
    /// The colours of its numbers, sixteen of them.
    inks: [V3; 16],
    cols: Colours,
    wide: f32,
    /// Dots to half the height of the picture.
    dots: f32,
    curve: f32,
    lines: f32,
    age: f32,
    side: f32,
    sheet: i32,
}

// The numbers of the colours, in the order they are made in.
const GROUND: u8 = 0;
const TEXT: u8 = 1;
const HEAD: u8 = 2;
const HOT: u8 = 3;
const WARN: u8 = 4;
const DIM: u8 = 5;
const PANEL: u8 = 6;
const BAR: u8 = 7;
const BLACK: u8 = 8;
const SHADE: u8 = 9;

const STEMS: [&str; 24] = [
    "MOTH", "LANTERN", "KETTLE", "ORBIT", "PICKLE", "TUNDRA", "GIZMO", "WALRUS", "COMET",
    "BISCUIT", "HARBOR", "ZEPHYR", "MARBLE", "OTTER", "QUARTZ", "RADISH", "SEXTANT", "THIMBLE",
    "UMBRA", "VIOLET", "WAFFLE", "YONDER", "INKWELL", "NOODLE",
];
const ENDS: [&str; 9] = [
    "EXE", "COM", "BAT", "TXT", "DAT", "BAS", "SYS", "PIC", "SAV",
];

/// How the memory check ends.
const MEMORY_CHECKS: [&str; 4] = [
    "640K MEMORY  OK",
    "640K MEMORY  OUGHT TO BE ENOUGH",
    "640K MEMORY  OK, MOSTLY",
    "640K MEMORY  OK  (COUNTED TWICE)",
];

/// What else it checks before it starts.
const OTHER_CHECKS: [&str; 6] = [
    "FIXED DISK 0  21 MB  OK",
    "FIXED DISK 0  21 MB  STILL SPINNING",
    "KEYBOARD  OK, ONE KEY STICKY",
    "MOUSE  NOT FOUND, CHECK BEHIND DESK",
    "CLOCK BATTERY  LOW SINCE 1987",
    "TURBO  ON, PROBABLY",
];

/// Files that tell of their owner, by name, end and size; those of a
/// group stand together in the list.
const CURIOS: [&[(&str, &str, i32)]; 8] = [
    &[("NOVEL", "TXT", 0)],
    &[
        ("FINAL", "DOC", 23040),
        ("FINAL2", "DOC", 23552),
        ("REALFINL", "DOC", 24064),
    ],
    // "start monday" is twelve letters.
    &[("DIET", "TXT", 12)],
    &[("TODO", "TXT", 88211), ("DONE", "TXT", 0)],
    &[("PASSWORD", "TXT", 8)],
    &[
        ("BACKUP", "BAK", 31744),
        ("BACKUP", "BK2", 31744),
        ("BACKUP", "OLD", 512),
    ],
    &[("EXCUSES", "DAT", 64211)],
    &[("DONTOPEN", "PIC", 31002)],
];

/// What was typed last at the prompt, and the answer. An answer that ends
/// in the cursor is still waiting for one.
const LAST_WORDS: [(&str, &[&str]); 12] = [
    ("", &[]),
    (
        "del *.*",
        &[
            "All files in directory will be deleted!",
            "Are you sure (Y/N)?█",
        ],
    ),
    (
        "a:",
        &["Not ready reading drive A", "Abort, Retry, Fail, Sulk?█"],
    ),
    ("exit", &["Exit to where?"]),
    ("help", &["The manual is in the box in the attic."]),
    ("cd ..", &["Already at the top. Well done."]),
    (
        "time",
        &["Current time is 23:58:07.31", "Enter new time, if only: █"],
    ),
    ("park", &["Heads parked. Good night."]),
    ("win", &["Bad command or file name"]),
    ("please", &["Bad command or file name"]),
    ("ver", &["CROW-DOS Version 3.30, the good one"]),
    ("copy con novel.txt", &["█"]),
];

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [letters, curve, lines, age] = b.sliders;
    let c = b.cols;
    let rows = (26.0 / letters).round().max(8.0);
    let cols = (rows * DOWN as f32 * b.wide / ACROSS as f32)
        .round()
        .max(16.0);
    // The dark glass of a monochrome tube, or a blue ground.
    let ground = c.deep;
    let black = c.deep * 0.10;
    let plain = b.style == 0;
    let mut inks = [V3::ZERO; 16];
    for (k, v) in [
        (GROUND, if plain { c.deep * 0.16 } else { ground }),
        (TEXT, c.light),
        (HEAD, c.main),
        (HOT, c.accent),
        (WARN, c.extra),
        (DIM, c.mist),
        (PANEL, ground),
        (BAR, c.main.mix(c.light, 0.35) * 0.8),
        (BLACK, black),
        (SHADE, c.deep * 0.35),
    ] {
        inks[k as usize] = v;
    }
    // A little inside the edges of the glass.
    let (cols, rows) = (cols as usize, rows as usize);
    let mut page = Page::new(cols, rows, GROUND);
    let sheet = b.sheet();
    write(&mut page, b.style, sheet);
    Box::new(Screen {
        dots: rows as f32 * DOWN as f32 * 0.5 * 1.06,
        page,
        inks,
        cols: c,
        wide: b.wide,
        curve: 0.045 * curve,
        lines,
        age,
        side: b.side(),
        sheet,
    })
}

/// Fills a page with one of the four screens. Its colours are numbers up
/// to 9: ground, text, headings, what stands out, warnings, dim text,
/// panels, bars, black, shadow.
pub(crate) fn write(page: &mut Page, kind: usize, sheet: i32) {
    match kind {
        0 => prompt(page, sheet),
        1 => files(page, sheet),
        2 => editor(page, sheet),
        _ => setup(page, sheet),
    }
}

fn pick<'a>(list: &[&'a str], sheet: i32, k: i32) -> &'a str {
    list[(hash(k, 3, sheet) * list.len() as f32) as usize % list.len()]
}

/// The name, end, size, date and time of the file with number `k`.
fn file(sheet: i32, k: i32) -> (String, String, String, String) {
    let own = |n| hash(k, n, sheet + 7);
    let stem = STEMS[((k * 7 + sheet % 24) as usize) % STEMS.len()];
    let end = pick(&ENDS, sheet, k);
    let size = (own(1) * own(2) * 90_000.0) as i32 + 12;
    let date = format!(
        "{:02}-{:02}-{:02}",
        1 + (own(3) * 12.0) as i32,
        1 + (own(4) * 28.0) as i32,
        84 + (own(5) * 11.0) as i32
    );
    (
        format!("{stem:<8}"),
        end.to_owned(),
        format!("{size}"),
        date,
    )
}

fn prompt(p: &mut Page, sheet: i32) {
    let own = |k| hash(k, 1, sheet);
    let mut y = 1;
    let mut line = |p: &mut Page, text: &str, ink: u8| {
        p.write(2, y, text, ink);
        y += 1;
    };
    line(
        p,
        &format!(
            "NIMBUS PERSONAL COMPUTER  ROM {}.{}",
            1 + (own(1) * 4.0) as i32,
            (own(2) * 90.0) as i32 + 10
        ),
        HEAD,
    );
    line(p, pick(&MEMORY_CHECKS, sheet, 21), DIM);
    line(p, pick(&OTHER_CHECKS, sheet, 22), DIM);
    line(p, "", TEXT);
    line(p, "Starting CROW-DOS...", TEXT);
    line(p, "", TEXT);
    line(p, "C:\\>dir", HOT);
    line(p, "", TEXT);
    line(p, " Volume in drive C is ATTIC", TEXT);
    line(p, " Directory of C:\\", TEXT);
    line(p, "", TEXT);
    let many = (p.rows.saturating_sub(19)).clamp(2, 40);
    // Somewhere in the list, a file or two that tell of their owner.
    let curio = CURIOS[(own(5) * CURIOS.len() as f32) as usize % CURIOS.len()];
    let spot = (own(6) * (many + 1).saturating_sub(curio.len()) as f32) as usize;
    // In a wide picture the list goes on beside the first.
    let across = (p.cols / 46).max(1);
    let from = y;
    let mut bytes = 0;
    for k in 0..many * across {
        let (mut stem, mut end, mut size, date) = file(sheet, k as i32);
        let known = k.checked_sub(spot).and_then(|n| curio.get(n));
        if let Some(&(name, kind, long)) = known {
            (stem, end, size) = (format!("{name:<8}"), kind.to_owned(), format!("{long}"));
        }
        bytes += size.parse::<i32>().unwrap_or(0);
        let folder = known.is_none() && hash(k as i32, 9, sheet) < 0.22;
        let (end, size) = if folder {
            ("   ".to_owned(), "<DIR>   ".to_owned())
        } else {
            (end, format!("{size:>8}"))
        };
        let x = 2 + (k / many) * 46;
        p.write(
            x,
            from + k % many,
            &format!("{stem} {end} {size:>9}  {date}"),
            if folder { HEAD } else { TEXT },
        );
    }
    let y = from + many;
    let count = many * across;
    p.write(2, y, &format!("{count:>9} file(s) {bytes:>10} bytes"), TEXT);
    p.write(
        2,
        y + 1,
        &format!("{:>29} bytes free", 1_048_576 + (own(3) * 9e6) as i32),
        TEXT,
    );
    // The last thing that was asked of it, and what it said.
    let (asked, said) = LAST_WORDS[(own(4) * LAST_WORDS.len() as f32) as usize % LAST_WORDS.len()];
    let mut y = y + 3;
    p.write(2, y, "C:\\>", HOT);
    if asked.is_empty() {
        p.write(6, y, "█", TEXT);
        return;
    }
    p.write(6, y, asked, HOT);
    for line in said {
        y += 1;
        p.write(2, y, line, TEXT);
    }
    // An answer that ends in a question waits there; after any other
    // the prompt is back.
    if said.last().is_some_and(|line| line.ends_with('█')) {
        return;
    }
    p.write(2, y + 2, "C:\\>", HOT);
    p.write(6, y + 2, "█", TEXT);
}

/// Fills the ground with a colour.
fn paint(p: &mut Page, back: u8) {
    for y in 0..p.rows {
        p.mark(0, y, p.cols, TEXT, back);
    }
}

fn files(p: &mut Page, sheet: i32) {
    paint(p, PANEL);
    let (w, h) = (p.cols, p.rows);
    // As many panels as fit, at least two.
    let count = (w / 40).max(2);
    let each = w / count;
    let chosen = (hash(1, 1, sheet) * count.min(2) as f32) as usize;
    for i in 0..count {
        let x = i * each;
        let wide = if i + 1 == count { w - x } else { each };
        // So far from its right side; a narrow one has less to show.
        let end = |n: usize| (x + wide).saturating_sub(n);
        p.frame((x, 1), (wide, h - 3), true, HEAD, PANEL);
        let place = [
            "C:\\ATTIC",
            "A:\\",
            "C:\\GAMES\\MOTH",
            "D:\\OLD",
            "C:\\LETTERS",
            "C:\\TEMP\\KEEP",
            "C:\\NEW\\NEWER",
        ][(i + sheet as usize) % 7];
        let title = format!(" {place} ");
        let at = x + (wide.saturating_sub(title.len())) / 2;
        p.write(at, 1, &title, HOT);
        if i == chosen {
            p.mark(at, 1, title.len(), BLACK, BAR);
        }
        p.write(x + 3, 2, "Name", HOT);
        p.write(end(20), 2, "Size", HOT);
        p.write(end(10), 2, "Date", HOT);
        for y in 2..h.saturating_sub(5) {
            p.write(end(24), y, "│", HEAD);
            p.write(end(12), y, "│", HEAD);
        }
        p.write(
            x,
            h - 5,
            &format!("├{}┤", "─".repeat(wide.saturating_sub(2))),
            HEAD,
        );
        let rows = h.saturating_sub(8);
        let cursor = 2 + (hash(2, i as i32, sheet) * rows as f32 * 0.7) as usize;
        for k in 0..rows {
            let n = (i * 60 + k) as i32;
            let (stem, kind, size, date) = file(sheet + i as i32, n);
            let folder = k < 3 + i % 2;
            let (name, size, ink) = if k == 0 {
                ("..".to_owned(), "UP--DIR".to_owned(), TEXT)
            } else if folder {
                (stem.trim().to_owned(), "SUB-DIR".to_owned(), TEXT)
            } else {
                let marked = hash(n, 4, sheet) < 0.10;
                (
                    format!("{} {kind}", stem.to_lowercase()),
                    size,
                    if marked { HOT } else { HEAD },
                )
            };
            let y = 3 + k;
            p.write(x + 2, y, &name, ink);
            p.write(end(22), y, &format!("{size:>8}"), ink);
            p.write(end(10), y, &date, ink);
            if i == chosen && k == cursor {
                p.mark(x + 1, y, wide.saturating_sub(2), BLACK, BAR);
            }
        }
        let (stem, kind, size, _) = file(sheet + i as i32, (i * 60 + cursor) as i32);
        p.write(
            x + 2,
            h - 4,
            &format!("{}.{kind}  {size} bytes", stem.trim()),
            TEXT,
        );
    }
    p.mark(0, h - 2, w, TEXT, BLACK);
    p.write(0, h - 2, "C:\\ATTIC>█", TEXT);
    keys(
        p,
        &[
            "Help", "Menu", "View", "Edit", "Copy", "Move", "Make", "Wipe", "Pull", "Quit",
        ],
    );
}

/// The names of the ten keys along the bottom.
fn keys(p: &mut Page, names: &[&str]) {
    let (w, y) = (p.cols, p.rows - 1);
    p.mark(0, y, w, TEXT, BLACK);
    let each = (w / names.len()).max(6);
    for (i, name) in names.iter().enumerate() {
        let number = format!("{}", i + 1);
        p.write(i * each, y, &number, TEXT);
        let x = i * each + number.len();
        p.mark(x, y, (each - number.len() - 1).max(name.len()), BLACK, BAR);
        p.write(x, y, name, BLACK);
    }
}

/// A program for a machine that never was.
const PROGRAM: [&str; 35] = [
    "' MOTH.BAS -- a moth looks for the lamp",
    "",
    "DEFINT A-Z",
    "CONST WINGS = 2, LAMPS = 9",
    "DIM lamp(LAMPS), glow(LAMPS)",
    "",
    "SCREEN 7: CLS",
    "RANDOMIZE TIMER",
    "GOSUB HangLamps",
    "",
    "x = 160: y = 190: tired = 0",
    "DO WHILE tired < 1000",
    "    best = 0",
    "    FOR i = 1 TO LAMPS",
    "        d = ABS(lamp(i) - x) + y",
    "        ' 90 works. do not ask.",
    "        IF glow(i) * 90 \\ (d + 1) > best THEN",
    "            best = glow(i) * 90 \\ (d + 1)",
    "            target = i",
    "        END IF",
    "    NEXT i",
    "    x = x + SGN(lamp(target) - x) * WINGS",
    "    y = y - 1 + INT(RND * 3)",
    "    CIRCLE (x, y), 2, 14",
    "    tired = tired + 1",
    "LOOP",
    "",
    "PRINT \"The moth is home.\"",
    "SOUND 440, 3: SOUND 660, 6",
    "END",
    "",
    "HangLamps:",
    "    FOR i = 1 TO LAMPS",
    "        lamp(i) = i * 32: glow(i) = 1 + RND * 9",
    "    NEXT i: RETURN",
];

const WORDS: [&str; 24] = [
    "CONST",
    "DIM",
    "SCREEN",
    "CLS",
    "RANDOMIZE",
    "TIMER",
    "GOSUB",
    "DO",
    "WHILE",
    "FOR",
    "TO",
    "IF",
    "THEN",
    "END",
    "NEXT",
    "CIRCLE",
    "LOOP",
    "PRINT",
    "SOUND",
    "RETURN",
    "ABS",
    "SGN",
    "INT",
    "RND",
];

/// Writes a line of a program, its words in their colours.
fn code(p: &mut Page, x: usize, y: usize, text: &str, room: usize) {
    let quote = text.trim_start().starts_with('\'');
    let mut inside = false;
    let mut at = 0;
    for part in text.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let word = part.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let ink = if quote {
            DIM
        } else if inside {
            HOT
        } else if WORDS.contains(&word) || word == "DEFINT" {
            HEAD
        } else if word.parse::<i32>().is_ok() {
            WARN
        } else {
            TEXT
        };
        if at + part.len() < room {
            p.write(x + at, y, part, ink);
        }
        if part.contains('"') {
            inside = !inside;
        }
        at += part.len();
    }
}

fn menu(p: &mut Page, names: &[&str], chosen: Option<usize>) -> usize {
    p.mark(0, 0, p.cols, BLACK, BAR);
    let mut x = 3;
    let mut found = 0;
    for (i, name) in names.iter().enumerate() {
        p.write(x, 0, name, BLACK);
        if chosen == Some(i) {
            p.mark(x - 1, 0, name.len() + 2, TEXT, BLACK);
            found = x - 1;
        }
        x += name.len() + 3;
    }
    found
}

/// The menus that can hang open: which one in the bar, the item the bar is
/// on, and its items, all as wide as each other.
const MENUS: [(usize, usize, [&str; 5]); 4] = [
    (
        4,
        3,
        [
            " Start          Shift+F5 ",
            " Restart                 ",
            " Continue             F5 ",
            " Make a Wish...          ",
            " Until Midnight       F9 ",
        ],
    ),
    (
        0,
        3,
        [
            " New                     ",
            " Open...              F3 ",
            " Save                 F2 ",
            " Save Anyway             ",
            " Leave Quietly    Alt+F4 ",
        ],
    ),
    (
        5,
        2,
        [
            " Step                 F8 ",
            " Add Watch...            ",
            " Stare at Screen         ",
            " Toggle Breakpoint    F9 ",
            " Sleep on It         F12 ",
        ],
    ),
    (
        6,
        3,
        [
            " Display...              ",
            " Set Paths...            ",
            " Syntax Checking      On ",
            " Common Sense        Off ",
            " Save Options            ",
        ],
    ),
];

/// A box over others, with its shadow.
fn over(p: &mut Page, at: (usize, usize), size: (usize, usize), back: u8) {
    for y in at.1 + 1..=at.1 + size.1 {
        p.mark(at.0 + 2, y, size.0, DIM, SHADE);
    }
    p.frame(at, size, false, BLACK, back);
}

fn editor(p: &mut Page, sheet: i32) {
    paint(p, PANEL);
    let names = ["File", "Edit", "View", "Search", "Run", "Debug", "Options"];
    let open = hash(3, 3, sheet) < 0.7;
    let (w, h) = (p.cols, p.rows);
    // More than one window in a wide picture.
    let count = (w / 72).max(1);
    let each = w / count;
    let low = if h > 20 { 6 } else { 0 };
    for i in 0..count {
        let (x, wide) = (i * each, each);
        p.frame((x, 1), (wide, h - 2 - low), false, DIM, PANEL);
        let title = [" MOTH.BAS ", " LAMP.BAS ", " NIGHT.BAS "][i % 3];
        p.write(x + (wide - title.len()) / 2, 1, title, BLACK);
        p.mark(x + (wide - title.len()) / 2, 1, title.len(), BLACK, BAR);
        let from = (i * 11 + (hash(i as i32, 5, sheet) * 6.0) as usize) % PROGRAM.len();
        for k in 0..h.saturating_sub(4 + low) {
            code(
                p,
                x + 2,
                2 + k,
                PROGRAM[(from + k) % PROGRAM.len()],
                wide - 4,
            );
        }
        // The bar at its side.
        for y in 2..h.saturating_sub(2 + low) {
            p.write(x + wide - 1, y, "░", BAR);
        }
        p.write(x + wide - 1, 3 + from.min(h / 2), "█", BAR);
    }
    if low > 0 {
        p.frame((0, h - 1 - low), (w, low), false, DIM, PANEL);
        p.write((w - 11) / 2, h - 1 - low, " Immediate ", TEXT);
        p.write(2, h - low, "PRINT target, best, tired", TEXT);
        p.write(2, h - low + 1, " 7            42            318", HOT);
        p.write(2, h - low + 2, "█", TEXT);
    }
    // One of the menus hangs open, the bar on the item nobody else has.
    let (which, on, items) = MENUS[(hash(7, 7, sheet) * MENUS.len() as f32) as usize % MENUS.len()];
    let x = menu(p, &names, open.then_some(which));
    if open {
        // A menu near the right side hangs further left, to stay whole.
        let x = x.min(w.saturating_sub(items[0].len() + 4));
        over(p, (x, 1), (items[0].len() + 2, items.len() + 2), BAR);
        for (k, item) in items.iter().enumerate() {
            p.write(x + 1, 2 + k, item, BLACK);
            if k == on {
                p.mark(x + 1, 2 + k, item.len(), TEXT, BLACK);
            }
        }
    }
    p.mark(0, h - 1, w, BLACK, BAR);
    p.write(2, h - 1, "<Shift+F1=Help>  <F5=Continue>  <F8=Step>", BLACK);
    let line = 1 + (hash(6, 6, sheet) * 300.0) as i32;
    p.write(
        w.saturating_sub(14),
        h - 1,
        &format!("│ {line:05}:009"),
        BLACK,
    );
}

/// The settings that differ from one machine to the next: for each place
/// in the list, the names and values it can have. The names are short
/// enough to stand clear of the values.
const ODD_SETTINGS: [&[(&str, &str)]; 9] = [
    &[
        ("Diskette B", "Toast"),
        ("Diskette B", "Coaster"),
        ("Diskette B", "5.25 in, Folded"),
        ("Diskette B", "Ask the Cat"),
    ],
    &[
        ("Fixed Disk 0", "21 MB, noisy"),
        ("Fixed Disk 0", "21 MB, full"),
        ("Fixed Disk 0", "21 MB, humming"),
        ("Fixed Disk 0", "Do Not Bump"),
    ],
    &[
        ("Fond Memory", "Enabled"),
        ("Fond Memory", "Mostly 1987"),
        ("Memory Lane", "Open"),
        ("Lost Memory", "Under Sofa"),
    ],
    &[
        ("Fan Speed", "Vacuum Cleaner"),
        ("Fan Speed", "Hair Dryer"),
        ("Fan Speed", "Leaf Blower"),
        ("Fan Speed", "Jet, Taxiing"),
    ],
    &[
        ("Keyboard Click", "Loud"),
        ("Keyboard", "Crumbs Detected"),
        ("Space Bar", "Squeaks"),
    ],
    &[
        ("Night Mode", "Forever"),
        ("Bedtime", "Ignored"),
        ("Clock Battery", "Optimistic"),
    ],
    &[
        ("Boot Sequence", "A:, C:, Hope"),
        ("Boot Sequence", "A:, C:, Kick"),
        ("Boot Sequence", "Eventually"),
        ("Password", "Under Keyboard"),
    ],
    &[
        ("Halt On", "All Errors"),
        ("Halt On", "All Errors"),
        ("Halt On", "Any Excuse"),
        ("Virus Check", "Too Late"),
    ],
    &[
        ("Coffee Port", "0x2F8, IRQ 3"),
        ("Coffee Port", "Spilled"),
        ("Printer Port", "Jammed"),
        ("Modem", "Screaming"),
        ("Joystick", "Drifts Left"),
        ("Math Chip", "Uses Fingers"),
    ],
];

/// What the help says about a setting, a paragraph at a time.
const HELP: [&[&str]; 5] = [
    &[
        "If you change this setting, write down what it was.",
        "Nobody ever does.",
    ],
    &["This setting does nothing. It keeps the others company."],
    &[
        "Enabled is faster. Disabled is safer.",
        "Nobody knows which is which.",
    ],
    &["The default was chosen in 1986 by someone who has since left."],
    &["Do not set this above 3.", "We tried 4 once."],
];

/// `text` in lines of at most `room` letters, broken between words.
fn fold(text: &str, room: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn setup(p: &mut Page, sheet: i32) {
    paint(p, PANEL);
    let (w, h) = (p.cols, p.rows);
    p.mark(0, 0, w, BLACK, BAR);
    let title = "NIMBUS SETUP UTILITY  v2.7";
    p.write((w.saturating_sub(title.len())) / 2, 0, title, BLACK);
    let tabs = ["Main", "Advanced", "Moonlight", "Boot", "Exit"];
    p.mark(0, 1, w, TEXT, BLACK);
    let mut x = 4;
    let on = (hash(1, 2, sheet) * 3.0) as usize;
    for (i, tab) in tabs.iter().enumerate() {
        p.write(x, 1, tab, TEXT);
        if i == on {
            p.mark(x - 1, 1, tab.len() + 2, HOT, PANEL);
        }
        x += tab.len() + 5;
    }
    // On a very narrow page only the first of the two.
    let half = if w < 40 { w } else { w * 2 / 3 };
    p.frame((0, 2), (half, h - 3), true, HEAD, PANEL);
    if half < w {
        p.frame((half, 2), (w - half, h - 3), true, HEAD, PANEL);
    }
    // The plain settings are always the same; each of the others is one
    // of a few, so no two machines were set up quite alike.
    let odd = |slot: usize| {
        let pool = ODD_SETTINGS[slot];
        pool[(hash(slot as i32, 11, sheet) * pool.len() as f32) as usize % pool.len()]
    };
    let rows: [(&str, &str); 20] = [
        ("System Time", "23:58:07"),
        ("System Date", "12/31/1989"),
        ("", ""),
        ("Diskette A", "1.44 MB, 3.5 in"),
        odd(0),
        odd(1),
        ("Fixed Disk 1", "Not Installed"),
        ("", ""),
        ("Base Memory", "640 KB"),
        ("Extended Memory", "3328 KB"),
        odd(2),
        ("", ""),
        ("Turbo Button", "Enabled"),
        odd(3),
        odd(4),
        odd(5),
        ("", ""),
        odd(6),
        odd(7),
        odd(8),
    ];
    let shown = h.saturating_sub(6);
    // A second column where there is room for one.
    let across = (half / 48).max(1);
    let each = (half - 4) / across;
    let pickd = (hash(4, 4, sheet) * shown.min(18) as f32) as usize;
    for k in 0..shown * across {
        let (i, j) = (k / shown, k % shown);
        let (name, value) = rows[(k + i * 3) % rows.len()];
        if name.is_empty() {
            continue;
        }
        let (x, y) = (3 + i * each, 4 + j);
        p.write(x, y, name, TEXT);
        let at = x + (each * 5 / 11).min(26);
        p.write(at, y, &format!("[{value}]"), HOT);
        if k == pickd {
            p.mark(at, y, value.len() + 2, BLACK, BAR);
        }
    }
    // The help beside them: a word of advice, folded to the width of its
    // panel, and the keys under it.
    let room = (w - half).saturating_sub(4);
    let advice = HELP[(hash(5, 5, sheet) * HELP.len() as f32) as usize % HELP.len()];
    let mut help = vec![("Item Help".to_owned(), HOT), (String::new(), TEXT)];
    for part in advice {
        help.extend(fold(part, room).into_iter().map(|line| (line, TEXT)));
        help.push((String::new(), TEXT));
    }
    while help.len() < 9 {
        help.push((String::new(), TEXT));
    }
    for line in [
        "Up/Down  Select",
        "+/-      Change",
        "Enter    Open",
        "Esc      Pretend",
        "         nothing",
        "         happened",
    ] {
        help.push((line.to_owned(), HEAD));
    }
    for (k, (line, ink)) in help.iter().enumerate() {
        if half < w && 4 + k < h - 2 {
            p.write(half + 2, 4 + k, line, *ink);
        }
    }
    p.mark(0, h - 1, w, BLACK, BAR);
    p.write(
        2,
        h - 1,
        "F1 Help   F5 Old Values   F6 Older Values   F10 Save and Exit",
        BLACK,
    );
}

impl Stage for Screen {
    fn look(&self) -> Look {
        Look {
            exposure: 1.0,
            contrast: 1.05,
            bloom: 0.16,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        // How the glass bulges: further out, further from the middle.
        let half = self.wide;
        let u = x / half.max(1.0);
        let bulge = 1.0 + self.curve * (u * u + y * y) - self.curve * 0.55;
        let (gx, gy) = (x * bulge, -y * bulge);
        let (w, h) = self.page.dots();
        let k = self.dots;
        let to = |shift: f32| {
            // The three beams miss each other a little towards the edges.
            (
                gx * k + w * 0.5 + shift * self.age * (0.10 + 0.40 * u.abs()),
                gy * k + h * 0.5,
            )
        };
        let wide = px * k * bulge;
        let page = |shift: f32| {
            self.page
                .light(to(shift), wide, |n, _| self.inks[n as usize & 15])
        };
        let mut light = if self.age > 0.0 {
            let (r, g, b) = (page(-1.0), page(0.0), page(1.0));
            v3(r.x, g.y, b.z)
        } else {
            page(0.0)
        };
        let at = to(0.0);
        // The rounded edge of the picture on the glass.
        let (ex, ey) = (
            half * k * 1.01 - (at.0 - w * 0.5).abs(),
            self.dots * 1.0 - (at.1 - h * 0.5).abs(),
        );
        let edge = smooth(-1.5, 3.0, ex.min(ey) + 2.0);
        // The lines of the tube, over all that glows.
        let tube = tube(at, wide, 0.24 * self.lines);
        let see = self.lines.min(1.0);
        light = light * (V3::all(1.0).mix(tube, see) * edge);
        // An older tube: uneven, noisy, with a band rolling over it.
        let worn =
            1.0 - 0.16 * self.age * (0.5 + fbm2(x * 0.8, y * 0.8, self.sheet, 3)).clamp(0.0, 1.0);
        let row = noise2(0.3, at.1 * 0.9, self.sheet) * 0.05
            + noise2(at.0 * 0.4, at.1, self.sheet + 1) * 0.05;
        let band = exp(-(y - 0.35) * (y - 0.35) * 26.0) * 0.10;
        light *= worn * (1.0 + self.age * (row + band));
        // Darker to the sides, and a window's light on the glass.
        let far = 0.72 * u * u + 0.55 * y * y;
        light *= 1.0 - 0.36 * smooth(0.1, 1.5, far);
        let (a, b) = (
            x * self.side / half.max(1.0) + 0.62 + 0.18 * y,
            y - 0.50 + 0.10 * u,
        );
        let pane = smooth(0.17, 0.12, a.abs()) * smooth(0.30, 0.24, b.abs());
        let cross = smooth(0.006, 0.014, a.abs()) * smooth(0.010, 0.022, (b - 0.05).abs());
        let glass = self.cols.light * (0.014 * pane * cross * (0.6 + 0.8 * b))
            + self.cols.mist * (0.006 + 0.010 * smooth(-0.4, 1.0, y));
        (light + glass).into()
    }
}
