//! Floating neon wireframe shapes over a shiny floor, ported from `neongen.py`.
//!
//! Basic 3D shapes hang in the air as glowing wireframes of dark glass and
//! mirror in a glossy floor that runs to the horizon.

use crate::palettes::Shared;
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, lerp_col, py_hypot, py_pow, py_sum};
use crate::pyrandom::Random;
use crate::synth::canvas::Must;
use crate::{Cancel, RenderError};
use cairo::{
    Context, Format, ImageSurface, LineCap, LineJoin, LinearGradient, Matrix, RadialGradient,
};
use std::collections::HashSet;
use std::f64::consts::PI;

/// Camera height above the floor.
const EYE: f64 = 1.0;
/// Horizon, as a fraction of the picture height.
const HORIZON: f64 = 0.46;
/// Focal length in picture heights (smaller = wider view).
const FOCAL: f64 = 1.7;

type Vec3 = [f64; 3];

/// The colour schemes, in the script's order (the seed's pick depends on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Pink, cyan, violet, yellow, green and orange under a violet sky.
    Neon,
    /// Lime, magenta, cyan, yellow, purple and orange under a teal night.
    Acid,
    /// Rose, orange, gold and violets under a plum sky.
    Sunset,
    /// Cyans, blues, lilac and white under a deep blue sky.
    Ice,
    /// Pastel pink, blue, mint, lemon, lilac and peach.
    Candy,
    /// The seven colours of the rainbow.
    Rainbow,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Neon,
        Palette::Acid,
        Palette::Sunset,
        Palette::Ice,
        Palette::Candy,
        Palette::Rainbow,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Neon => "neon",
            Palette::Acid => "acid",
            Palette::Sunset => "sunset",
            Palette::Ice => "ice",
            Palette::Candy => "candy",
            Palette::Rainbow => "rainbow",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    fn colours(self) -> &'static [&'static str] {
        match self {
            Palette::Neon => &[
                "#ff2bd6", "#00f0ff", "#9d4dff", "#ffe14a", "#39ff88", "#ff6a2b",
            ],
            Palette::Acid => &[
                "#b6ff00", "#ff00a8", "#00f0ff", "#ffe600", "#7a00ff", "#ff5a00",
            ],
            Palette::Sunset => &[
                "#ff3d7f", "#ff8a3d", "#ffd23a", "#c23dff", "#ff5ad1", "#7a3dff",
            ],
            Palette::Ice => &[
                "#00e5ff", "#5a8bff", "#b4f5ff", "#8a5aff", "#2bffd0", "#ffffff",
            ],
            Palette::Candy => &[
                "#ff7ac8", "#7ad7ff", "#9dffb8", "#fff37a", "#c79dff", "#ff9d7a",
            ],
            Palette::Rainbow => &[
                "#ff0040", "#ff8a00", "#ffe600", "#3dff00", "#00e5ff", "#2a4bff", "#b000ff",
            ],
        }
    }

    /// Sky: top, middle, horizon; then the colour of the glow along the horizon.
    fn sky(self) -> [&'static str; 4] {
        match self {
            Palette::Neon => ["#020108", "#0b0326", "#2a0a55", "#ff2bd6"],
            Palette::Acid => ["#010204", "#04101c", "#0c2c3a", "#00f0ff"],
            Palette::Sunset => ["#05010c", "#1c0530", "#5a1050", "#ff7a3d"],
            Palette::Ice => ["#00030a", "#031030", "#0a2a66", "#5ad1ff"],
            Palette::Candy => ["#04020c", "#150a30", "#3a1f66", "#ff7ac8"],
            Palette::Rainbow => ["#020108", "#0a0424", "#24104e", "#9d4dff"],
        }
    }
}

/// The shapes, in the script's order (the seed's picks depend on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Tetrahedron.
    Tetra,
    /// Cube.
    Cube,
    /// Octahedron.
    Octa,
    /// Icosahedron.
    Icosa,
    /// Dodecahedron.
    Dodeca,
    /// Pyramid on a base of 3 to 6 sides.
    Pyramid,
    /// Prism of 3 to 8 sides.
    Prism,
    /// Double pyramid, pointed at both ends, of 4 to 8 sides.
    Crystal,
    /// Cone (16 sides).
    Cone,
    /// Cylinder (16 sides).
    Cylinder,
    /// Faceted sphere.
    Ball,
    /// Torus.
    Ring,
}

impl Shape {
    /// Every shape, in the order the seed picks from.
    pub const ALL: &[Shape] = &[
        Shape::Tetra,
        Shape::Cube,
        Shape::Octa,
        Shape::Icosa,
        Shape::Dodeca,
        Shape::Pyramid,
        Shape::Prism,
        Shape::Crystal,
        Shape::Cone,
        Shape::Cylinder,
        Shape::Ball,
        Shape::Ring,
    ];

    /// The name `--shapes` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Tetra => "tetra",
            Shape::Cube => "cube",
            Shape::Octa => "octa",
            Shape::Icosa => "icosa",
            Shape::Dodeca => "dodeca",
            Shape::Pyramid => "pyramid",
            Shape::Prism => "prism",
            Shape::Crystal => "crystal",
            Shape::Cone => "cone",
            Shape::Cylinder => "cylinder",
            Shape::Ball => "ball",
            Shape::Ring => "ring",
        }
    }

    /// The shape called `name` (see [`Shape::name`]).
    pub fn from_name(name: &str) -> Option<Shape> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    /// A comma-separated list as `--shapes` takes it; empty entries are skipped.
    ///
    /// # Errors
    ///
    /// [`UnknownShapes`] with the names that are not shapes.
    pub fn parse_list(text: &str) -> Result<Vec<Shape>, UnknownShapes> {
        let names: Vec<&str> = text
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        let unknown: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| Shape::from_name(n).is_none())
            .collect();
        if !unknown.is_empty() {
            return Err(UnknownShapes(
                unknown.into_iter().map(String::from).collect(),
            ));
        }
        Ok(names.into_iter().filter_map(Shape::from_name).collect())
    }
}

/// Names given to [`Shape::parse_list`] that are not shapes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownShapes(pub Vec<String>);

impl std::fmt::Display for UnknownShapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let all: Vec<&str> = Shape::ALL.iter().map(|s| s.name()).collect();
        write!(
            f,
            "--shapes: unknown {}; choose from {}",
            self.0.join(", "),
            all.join(", ")
        )
    }
}

impl std::error::Error for UnknownShapes {}

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the scene scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same picture.
    pub seed: i64,
    /// `None`: the seed picks.
    pub palette: Option<Palette>,
    /// A shared palette, used instead of `palette` when set. The seed
    /// still makes its own pick first.
    pub shared: Option<&'static Shared>,
    /// How many shapes to try to fit.
    pub objects: u32,
    /// Only these shapes (`None` or empty: all of them).
    pub shapes: Option<Vec<Shape>>,
    /// Share of the shapes that get echoes, 0-1.
    pub echo: f64,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            palette: None,
            shared: None,
            objects: 22,
            shapes: None,
            echo: 0.3,
            grain: Grain::Random,
        }
    }
}

/// What a render ended up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The palette the seed picked or the one set; not used when
    /// `shared` is there.
    pub palette: Palette,
    /// The shared palette used, if one was set.
    pub shared: Option<&'static Shared>,
    /// How many shapes fitted.
    pub shapes: usize,
}

impl std::fmt::Display for Summary {
    /// What neongen.py prints: `neon, 17 shapes`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.shared.map_or(self.palette.name(), |s| s.name);
        write!(f, "{name}, {} shapes", self.shapes)
    }
}

// ---------------------------------------------------------------------------
// Vectors
// ---------------------------------------------------------------------------

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: Vec3) -> Vec3 {
    let n = dot(a, a).sqrt();
    let n = if n == 0.0 { 1.0 } else { n };
    [a[0] / n, a[1] / n, a[2] / n]
}

/// Python's `max(a, b)`: `a` unless `b` is larger.
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Python's `min(a, b)`: `a` unless `b` is smaller.
fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// The order CPython iterates `frozenset(keys)` in, for distinct small
/// non-negative ints added in the given order (hash(i) == i): open
/// addressing with linear probes and perturbation, resizing to 4x the used
/// count once the table is 60% full (`Objects/setobject.c`).
fn set_order(keys: &[usize]) -> Vec<usize> {
    const LINEAR_PROBES: usize = 9;
    fn insert(table: &mut [Option<usize>], h: usize) {
        let mask = table.len() - 1;
        let (mut perturb, mut i) = (h, h & mask);
        loop {
            if table[i].is_none() {
                table[i] = Some(h);
                return;
            }
            if i + LINEAR_PROBES <= mask {
                for j in 1..=LINEAR_PROBES {
                    if table[i + j].is_none() {
                        table[i + j] = Some(h);
                        return;
                    }
                }
            }
            perturb >>= 5;
            i = (i * 5 + 1 + perturb) & mask;
        }
    }
    let mut table = vec![None; 8];
    let mut fill = 0;
    for &h in keys {
        insert(&mut table, h);
        fill += 1;
        if fill * 5 >= (table.len() - 1) * 3 {
            let minused = if fill > 50000 { fill * 2 } else { fill * 4 };
            let mut size = 8;
            while size <= minused {
                size <<= 1;
            }
            let old = std::mem::replace(&mut table, vec![None; size]);
            for k in old.into_iter().flatten() {
                insert(&mut table, k);
            }
        }
    }
    table.into_iter().flatten().collect()
}

// ---------------------------------------------------------------------------
// Shapes: corner points, faces as lists of corner numbers, outward normals.
// All fit in a ball of radius 1 around the origin.
// ---------------------------------------------------------------------------

struct Mesh {
    verts: Vec<Vec3>,
    faces: Vec<Vec<usize>>,
    normals: Vec<Vec3>,
}

fn normalise(verts: &[Vec3]) -> Vec<Vec3> {
    let r = verts
        .iter()
        .map(|&v| dot(v, v).sqrt())
        .fold(f64::NEG_INFINITY, py_max);
    verts
        .iter()
        .map(|v| [v[0] / r, v[1] / r, v[2] / r])
        .collect()
}

/// Faces of a convex shape from its corners alone.
fn hull(verts: &[Vec3]) -> Mesh {
    let verts = normalise(verts);
    let n = verts.len();
    let centre: Vec3 = std::array::from_fn(|i| py_sum(verts.iter().map(|v| v[i])) / n as f64);
    let (mut faces, mut normals, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    for a in 0..n {
        for b in a + 1..n {
            for c in b + 1..n {
                let nrm = cross(sub(verts[b], verts[a]), sub(verts[c], verts[a]));
                if dot(nrm, nrm) < 1e-12 {
                    continue;
                }
                let mut nrm = unit(nrm);
                let side: Vec<f64> = verts.iter().map(|&v| dot(nrm, sub(v, verts[a]))).collect();
                let max = side.iter().copied().fold(f64::NEG_INFINITY, py_max);
                let min = side.iter().copied().fold(f64::INFINITY, py_min);
                if max > 1e-6 && min < -1e-6 {
                    continue; // corners on both sides: not an outer face
                }
                if dot(nrm, sub(verts[a], centre)) < 0.0 {
                    nrm = [-nrm[0], -nrm[1], -nrm[2]];
                }
                let on: Vec<usize> = (0..n).filter(|&i| side[i].abs() < 1e-6).collect();
                if !seen.insert(on.clone()) {
                    continue;
                }
                let on = set_order(&on);
                // Put the corners of the face in order, going round its middle
                let mid: Vec3 = std::array::from_fn(|k| {
                    py_sum(on.iter().map(|&i| verts[i][k])) / on.len() as f64
                });
                let ax = unit(sub(verts[a], mid));
                let ay = cross(nrm, ax);
                let angle = |i: usize| {
                    let d = sub(verts[i], mid);
                    dot(d, ay).atan2(dot(d, ax))
                };
                let mut face = on;
                face.sort_by(|&i, &j| {
                    angle(i)
                        .partial_cmp(&angle(j))
                        .expect("the angles of a shape's corners are numbers")
                });
                faces.push(face);
                normals.push(nrm);
            }
        }
    }
    Mesh {
        verts,
        faces,
        normals,
    }
}

fn ngon(n: usize, y: f64, r: f64, turn: f64) -> Vec<Vec3> {
    (0..n)
        .map(|k| {
            let a = 2.0 * PI * (k as f64 + turn) / n as f64;
            [r * a.cos(), y, r * a.sin()]
        })
        .collect()
}

/// (x, y, z) plus the same with the axes rotated: (y, z, x) and (z, x, y).
fn cyclic(points: &[Vec3]) -> Vec<Vec3> {
    points
        .iter()
        .flat_map(|p| [*p, [p[1], p[2], p[0]], [p[2], p[0], p[1]]])
        .collect()
}

/// (x, y, z) with every combination of signs, in `itertools.product` order.
fn signs(v: Vec3) -> Vec<Vec3> {
    let mut out = Vec::new();
    for sx in [1.0, -1.0] {
        for sy in [1.0, -1.0] {
            for sz in [1.0, -1.0] {
                out.push([sx * v[0], sy * v[1], sz * v[2]]);
            }
        }
    }
    out
}

fn ball() -> Mesh {
    let (lon, lat) = (16usize, 9usize);
    let mut verts = vec![[0.0, 1.0, 0.0]];
    for j in 1..lat {
        let a = PI * j as f64 / lat as f64;
        verts.extend(ngon(lon, a.cos(), a.sin(), 0.0));
    }
    verts.push([0.0, -1.0, 0.0]);
    let ring = |j: usize, k: usize| 1 + (j - 1) * lon + k % lon;
    let mut faces: Vec<Vec<usize>> = (0..lon)
        .map(|k| vec![0, ring(1, k + 1), ring(1, k)])
        .collect();
    for j in 1..lat - 1 {
        faces.extend((0..lon).map(|k| {
            vec![
                ring(j, k),
                ring(j, k + 1),
                ring(j + 1, k + 1),
                ring(j + 1, k),
            ]
        }));
    }
    let last = verts.len() - 1;
    faces.extend((0..lon).map(|k| vec![last, ring(lat - 1, k), ring(lat - 1, k + 1)]));
    let normals = faces
        .iter()
        .map(|f| {
            unit(std::array::from_fn(|k| {
                py_sum(f.iter().map(|&i| verts[i][k]))
            }))
        })
        .collect();
    Mesh {
        verts,
        faces,
        normals,
    }
}

fn ring(rng: &mut Random) -> Mesh {
    let (big, small) = (18usize, 9usize);
    let (rr, r) = (0.72, rng.uniform(0.16, 0.28));
    let mut verts = Vec::new();
    for i in 0..big {
        let a = 2.0 * PI * i as f64 / big as f64;
        for j in 0..small {
            let b = 2.0 * PI * j as f64 / small as f64;
            verts.push([
                (rr + r * b.cos()) * a.cos(),
                r * b.sin(),
                (rr + r * b.cos()) * a.sin(),
            ]);
        }
    }
    let at = |i: usize, j: usize| (i % big) * small + j % small;
    let (mut faces, mut normals) = (Vec::new(), Vec::new());
    for i in 0..big {
        let a = 2.0 * PI * (i as f64 + 0.5) / big as f64;
        for j in 0..small {
            let b = 2.0 * PI * (j as f64 + 0.5) / small as f64;
            faces.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            normals.push([b.cos() * a.cos(), b.sin(), b.cos() * a.sin()]);
        }
    }
    Mesh {
        verts,
        faces,
        normals,
    }
}

fn make_shape(shape: Shape, rng: &mut Random) -> Mesh {
    let phi = (1.0 + py_pow(5.0, 0.5)) / 2.0;
    let golden = |a_over: bool| -> Vec<Vec3> {
        let mut pts = Vec::new();
        for a in [1.0, -1.0] {
            for b in [phi, -phi] {
                pts.push([0.0, if a_over { a / phi } else { a }, b]);
            }
        }
        pts
    };
    let apex = [0.0, 1.0, 0.0];
    match shape {
        Shape::Tetra => hull(&[
            [1.0, 1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
        ]),
        Shape::Cube => hull(&signs([1.0, 1.0, 1.0])),
        Shape::Octa => hull(&cyclic(&[[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]])),
        Shape::Icosa => hull(&cyclic(&golden(false))),
        Shape::Dodeca => {
            let mut v = signs([1.0, 1.0, 1.0]);
            v.extend(cyclic(&golden(true)));
            hull(&v)
        }
        Shape::Pyramid => {
            let n = *rng.choice(&[3, 4, 4, 5, 6]);
            let mut v = ngon(n, -0.6, 1.0, 0.0);
            v.push(apex);
            hull(&v)
        }
        Shape::Prism => {
            let n = *rng.choice(&[3, 5, 6, 8]);
            let mut v = ngon(n, -0.8, 1.0, 0.0);
            v.extend(ngon(n, 0.8, 1.0, 0.0));
            hull(&v)
        }
        Shape::Crystal => {
            let n = *rng.choice(&[4, 5, 6, 8]);
            let mut v = ngon(n, 0.15, 0.55, 0.0);
            v.extend([apex, [0.0, -1.0, 0.0]]);
            hull(&v)
        }
        Shape::Cone => {
            let mut v = ngon(16, -0.7, 1.0, 0.0);
            v.push(apex);
            hull(&v)
        }
        Shape::Cylinder => {
            let mut v = ngon(16, -0.9, 0.7, 0.0);
            v.extend(ngon(16, 0.9, 0.7, 0.0));
            hull(&v)
        }
        Shape::Ball => ball(),
        Shape::Ring => ring(rng),
    }
}

/// A random rotation, as a function on points.
fn rotation(rng: &mut Random) -> impl Fn(Vec3) -> Vec3 + use<> {
    let a = rng.uniform(0.0, 2.0 * PI);
    let b = rng.uniform(0.0, 2.0 * PI);
    let c = rng.uniform(0.0, 2.0 * PI);
    let (ca, sa, cb, sb, cc, sc) = (a.cos(), a.sin(), b.cos(), b.sin(), c.cos(), c.sin());
    move |[x, y, z]: Vec3| {
        let (y, z) = (y * ca - z * sa, y * sa + z * ca);
        let (x, z) = (x * cb + z * sb, -x * sb + z * cb);
        let (x, y) = (x * cc - y * sc, x * sc + y * cc);
        [x, y, z]
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// A see-through cairo picture, later stacked with the others.
struct Layer {
    surface: ImageSurface,
    ctx: Context,
}

impl Layer {
    /// A layer of `w` x `h` pixels, drawn on through `scale` (1 for the
    /// picture itself; a draft is the same drawing, seen smaller).
    fn new(w: u32, h: u32, scale: Option<(f64, f64)>) -> Result<Layer, cairo::Error> {
        let surface = ImageSurface::create(Format::ARgb32, w as i32, h as i32)?;
        let ctx = Context::new(&surface)?;
        if let Some((kx, ky)) = scale {
            ctx.scale(kx, ky);
        }
        ctx.set_line_join(LineJoin::Round);
        ctx.set_line_cap(LineCap::Round);
        Ok(Layer { surface, ctx })
    }

    /// `frombuffer("RGBA", …, "raw", "BGRa")`.
    fn image(&self) -> Image {
        self.surface.flush();
        read_surface(&self.surface, pil::from_cairo_premultiplied)
    }
}

fn read_surface(surface: &ImageSurface, read: fn(&[u8], u32, u32, usize) -> Image) -> Image {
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

struct Camera {
    width: f64,
    hz: f64,
    f: f64,
}

impl Camera {
    fn project(&self, p: Vec3) -> (f64, f64) {
        (
            self.width / 2.0 + p[0] * self.f / p[2],
            self.hz - (p[1] - EYE) * self.f / p[2],
        )
    }
}

fn mirrored(p: Vec3) -> Vec3 {
    [p[0], -p[1], p[2]]
}

const EYE_POS: Vec3 = [0.0, EYE, 0.0];

/// A shape placed in the world: `draw_shape`'s `mesh` argument.
#[derive(Clone, Copy)]
struct Posed<'a> {
    verts: &'a [Vec3],
    faces: &'a [Vec<usize>],
    normals: &'a [Vec3],
    /// 0 at the bottom of the shape to 1 at the top, per corner.
    heights: &'a [f64],
}

/// One shape as dark glass with neon edges: far faces first, and the faces
/// turned away from the camera only as dim lines seen through the glass.
#[allow(clippy::too_many_arguments)]
fn draw_shape(
    layer: &Layer,
    glow: &Layer,
    cam: &Camera,
    shape: Posed<'_>,
    (a, b): (Rgb, Rgb),
    line: f64,
    strength: f64,
    fill: bool,
) {
    let Posed {
        verts,
        faces,
        normals,
        heights,
    } = shape;
    let key = |f: usize| {
        let face = &faces[f];
        -py_sum(face.iter().map(|&i| {
            let d = sub(verts[i], EYE_POS);
            dot(d, d)
        })) / face.len() as f64
    };
    let mut order: Vec<usize> = (0..faces.len()).collect();
    let keys: Vec<f64> = order.iter().map(|&f| key(f)).collect();
    order.sort_by(|&x, &y| {
        keys[x]
            .partial_cmp(&keys[y])
            .expect("the depths of a shape's faces are numbers")
    });
    let light = unit([-0.4, 0.8, -0.45]);
    for f in order {
        let face = &faces[f];
        let len = face.len() as f64;
        let pts: Vec<(f64, f64)> = face.iter().map(|&i| cam.project(verts[i])).collect();
        let mid: Vec3 = std::array::from_fn(|k| py_sum(face.iter().map(|&i| verts[i][k])) / len);
        let front = dot(normals[f], sub(mid, EYE_POS)) < 0.0;
        let tone = py_sum(face.iter().map(|&i| heights[i])) / len;
        let col = lerp_col(a, b, tone);
        for (ctx, is_glow) in [(&layer.ctx, false), (&glow.ctx, true)] {
            ctx.new_path();
            ctx.move_to(pts[0].0, pts[0].1);
            for p in &pts[1..] {
                ctx.line_to(p.0, p.1);
            }
            ctx.close_path();
            if front && fill {
                if is_glow {
                    ctx.set_source_rgba(0.0, 0.0, 0.0, 0.55); // glass dims the glow behind it
                } else {
                    let shade = 0.05 + 0.16 * py_max(0.0, dot(normals[f], light));
                    ctx.set_source_rgba(col[0] * shade, col[1] * shade, col[2] * shade, 0.72);
                }
                ctx.fill_preserve().must();
            }
            let alpha = (if front { 1.0 } else { 0.30 }) * strength;
            ctx.set_source_rgba(
                col[0],
                col[1],
                col[2],
                alpha * if is_glow { 0.85 } else { 1.0 },
            );
            ctx.set_line_width(
                line * (if is_glow { 2.6 } else { 1.0 }) * if front { 1.0 } else { 0.7 },
            );
            ctx.stroke().must();
        }
    }
}

struct Placed {
    x: f64,
    y: f64,
    z: f64,
    r: f64,
    cx: f64,
    cy: f64,
    big_r: f64,
    shape: Shape,
    seed: f64,
}

/// The palette a seed picks when none is set: the first choice the scene
/// makes, before anything that depends on the size.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

/// Render a scene. Returns the image and what it contains.
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::Cairo`] if
/// cairo cannot make surfaces of this size.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Summary), RenderError> {
    render_at(p, p.width, p.height, *cancel)
}

/// Render a quick, smaller copy of the picture `p` describes, `width` pixels
/// wide (never larger than the picture itself).
///
/// The number of stars depends on the width, so rendering `p` at a smaller
/// size would give a different sky. The scene is laid out for the full size,
/// with the same random numbers, and drawn through a cairo scale; blur, bloom
/// and grain then run on the small picture, so those are close to the full
/// render rather than equal to it. For previews.
///
/// # Errors
///
/// As [`render`].
pub fn render_draft(
    p: &Params,
    width: u32,
    cancel: &Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    let width = width.clamp(4, p.width);
    let height = ((u64::from(p.height) * u64::from(width)) / u64::from(p.width)).max(4) as u32;
    render_at(p, width, height.min(p.height), *cancel)
}

/// The picture `p`, drawn on `out_w` x `out_h` pixels.
fn render_at(
    p: &Params,
    out_w: u32,
    out_h: u32,
    cancel: Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    let (width, height) = (p.width, p.height);
    let (wf, hf) = (f64::from(width), f64::from(height));
    // `None` for the picture itself, so that path is exactly the script's.
    let scale =
        ((out_w, out_h) != (width, height)).then(|| (f64::from(out_w) / wf, f64::from(out_h) / hf));
    let mut rng = Random::new(i128::from(p.seed));
    let r_palette = *rng.choice(Palette::ALL);
    let palette = p.palette.unwrap_or(r_palette);
    let (cols, [sky_top, sky_mid, sky_low, glow_col]): (Vec<Rgb>, [Rgb; 4]) = match p.shared {
        // Every colour bright enough to glow, under a night of the
        // palette's own hue with its most colourful colour on the horizon.
        Some(shared) => (
            shared.bright(0.85),
            [
                shared.night(0.03),
                shared.shade(0.15, 0.75),
                shared.shade(0.33, 0.8),
                shared.lights(1)[0],
            ],
        ),
        None => (
            palette.colours().iter().map(|c| hexc(c)).collect(),
            palette.sky().map(hexc),
        ),
    };
    let s = hf / 2160.0;
    let (hz, f) = (HORIZON * hf, FOCAL * hf);
    let cam = Camera { width: wf, hz, f };

    // --- Sky and floor ------------------------------------------------------
    let base = ImageSurface::create(Format::Rgb24, out_w as i32, out_h as i32)?;
    let b = Context::new(&base)?;
    if let Some((kx, ky)) = scale {
        b.scale(kx, ky);
    }
    let grad = LinearGradient::new(0.0, 0.0, 0.0, hz);
    for (stop, col) in [(0.0, sky_top), (0.6, sky_mid), (1.0, sky_low)] {
        grad.add_color_stop_rgb(stop, col[0], col[1], col[2]);
    }
    b.set_source(&grad).must();
    b.rectangle(0.0, 0.0, wf, hz);
    b.fill().must();
    let mut srng = Random::from_float(rng.random());
    // stars, thinning out towards the horizon
    for _ in 0..(1400.0 * wf / 7680.0) as i64 {
        let x = srng.uniform(0.0, wf);
        let y = hz * py_pow(srng.random(), 1.6);
        b.set_source_rgba(
            1.0,
            1.0,
            1.0,
            srng.uniform(0.15, 0.8) * py_pow(1.0 - y / hz, 0.5),
        );
        b.arc(x, y, srng.uniform(0.6, 1.7) * s, 0.0, 2.0 * PI);
        b.fill().must();
    }
    for _ in 0..4 {
        // soft clouds of colour
        let x = srng.uniform(0.0, wf);
        let y = srng.uniform(0.05, 0.8) * hz;
        let r = srng.uniform(0.5, 1.1) * hf;
        let col = *srng.choice(&cols);
        let neb = RadialGradient::new(x, y, 0.0, x, y, r);
        neb.add_color_stop_rgba(0.0, col[0], col[1], col[2], 0.16);
        neb.add_color_stop_rgba(1.0, col[0], col[1], col[2], 0.0);
        b.set_source(&neb).must();
        b.rectangle(0.0, 0.0, wf, hz);
        b.fill().must();
    }
    // The floor: dark, picking up the sky's colour near the horizon
    let grad = LinearGradient::new(0.0, hz, 0.0, hf);
    for (stop, col) in [
        (0.0, lerp_col(sky_low, glow_col, 0.25)),
        (0.12, lerp_col(sky_mid, sky_low, 0.5)),
        (1.0, lerp_col(sky_top, [0.0; 3], 0.3)),
    ] {
        grad.add_color_stop_rgb(stop, col[0], col[1], col[2]);
    }
    b.set_source(&grad).must();
    b.rectangle(0.0, hz, wf, hf - hz);
    b.fill().must();
    // Glow along the horizon, above and (mirrored) below
    // (its colour runs through the palette from left to right)
    let across = LinearGradient::new(0.0, 0.0, wf, 0.0);
    let mut band = vec![glow_col];
    band.extend(srng.sample(&cols, 3));
    band.push(glow_col);
    for (i, col) in band.iter().enumerate() {
        across.add_color_stop_rgb(i as f64 / (band.len() - 1) as f64, col[0], col[1], col[2]);
    }
    for (y0, y1) in [(hz - 0.16 * hf, hz), (hz + 0.12 * hf, hz)] {
        let grad = LinearGradient::new(0.0, y0, 0.0, y1);
        grad.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
        grad.add_color_stop_rgba(0.6, 0.0, 0.0, 0.0, 0.12);
        grad.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, if y0 < hz { 0.55 } else { 0.42 });
        b.save().must();
        b.rectangle(0.0, py_min(y0, y1), wf, (y1 - y0).abs());
        b.clip();
        b.set_source(&across).must();
        b.mask(&grad).must();
        b.restore().must();
    }

    let objects = Layer::new(out_w, out_h, scale)?;
    let glow = Layer::new(out_w, out_h, scale)?;
    let refl = Layer::new(out_w, out_h, scale)?;
    let refl_glow = Layer::new(out_w, out_h, scale)?;
    glow.ctx.set_source_rgb(0.0, 0.0, 0.0);
    glow.ctx.paint().must();
    cancel.check()?;

    // Tiles: thin lines on the floor, so you can see it is a floor
    let grid_col = lerp_col(glow_col, cols[1 % cols.len()], 0.5);
    let (z_near, z_far, half) = (EYE * f / (hf - hz) * 0.9, 90.0, 110.0);
    for (ctx, k) in [(&b, 1.0), (&glow.ctx, 0.5)] {
        let is_base = std::ptr::eq(ctx, &raw const b);
        ctx.set_line_width(1.4 * s * if is_base { 1.0 } else { 2.5 });
        let mut z = (z_near / 2.0).ceil() as i64 * 2;
        while (z as f64) < z_far {
            let zf = z as f64;
            let y = hz + EYE * f / zf;
            ctx.set_source_rgba(
                grid_col[0],
                grid_col[1],
                grid_col[2],
                0.55 * k * py_min(1.0, 12.0 / zf),
            );
            ctx.move_to(0.0, y);
            ctx.line_to(wf, y);
            ctx.stroke().must();
            z += 2;
        }
        let mut x = -half;
        while x <= half {
            let grad = LinearGradient::new(0.0, hz, 0.0, hf);
            grad.add_color_stop_rgba(0.0, grid_col[0], grid_col[1], grid_col[2], 0.0);
            grad.add_color_stop_rgba(0.25, grid_col[0], grid_col[1], grid_col[2], 0.22 * k);
            grad.add_color_stop_rgba(1.0, grid_col[0], grid_col[1], grid_col[2], 0.55 * k);
            ctx.set_source(&grad).must();
            let (x0, y0) = cam.project([x, 0.0, z_far]);
            let (x1, y1) = cam.project([x, 0.0, z_near]);
            ctx.move_to(x0, y0);
            ctx.line_to(x1, y1);
            ctx.stroke().must();
            x += 2.0;
        }
    }

    // --- Where the shapes hang ---------------------------------------------
    let names: &[Shape] = match &p.shapes {
        Some(list) if !list.is_empty() => list,
        _ => Shape::ALL,
    };
    let mut placed: Vec<Placed> = Vec::new();
    let mut prng = Random::from_float(rng.random());
    for n in 0..p.objects {
        for _ in 0..300 {
            let hero = n < 2; // one large shape in front on each screen
            let z = if hero {
                prng.uniform(6.0, 8.0)
            } else {
                7.0 + 36.0 * py_pow(prng.random(), 1.5)
            };
            let r = if hero {
                prng.uniform(1.1, 1.5)
            } else {
                prng.uniform(0.6, 1.5) * (1.0 + z / 45.0)
            };
            let reach = (wf / 2.0) * z / f;
            let x = if hero {
                prng.uniform(0.25, 0.8) * reach * if n == 0 { 1.0 } else { -1.0 }
            } else {
                prng.uniform(-0.97, 0.97) * reach
            };
            let top = EYE + hz * z / f - r * 1.05;
            let low = r + 0.35;
            if top <= low {
                continue;
            }
            // Most hang low, so their mirror image is in view; some drift high up
            let extra = if prng.random() < 0.3 { 6.0 } else { 2.2 };
            let y = prng.uniform(low, py_min(top, low + extra));
            let (cx, cy) = cam.project([x, y, z]);
            let big_r = r * f / z;
            if (cx - wf / 2.0).abs() < big_r * 1.05 {
                continue; // keep clear of the seam between the screens
            }
            if placed
                .iter()
                .any(|o| py_hypot(&[cx - o.cx, cy - o.cy]) < 0.9 * (big_r + o.big_r))
            {
                continue;
            }
            let shape = *prng.choice(names);
            let seed = prng.random();
            placed.push(Placed {
                x,
                y,
                z,
                r,
                cx,
                cy,
                big_r,
                shape,
                seed,
            });
            break;
        }
    }

    // --- Draw them, far ones first ------------------------------------------
    let mut order: Vec<&Placed> = placed.iter().collect();
    order.sort_by(|a, b| {
        (-a.z)
            .partial_cmp(&-b.z)
            .expect("the depths of placed shapes are numbers")
    });
    for pl in order {
        cancel.check()?;
        let mut org = Random::from_float(pl.seed);
        let mesh = make_shape(pl.shape, &mut org);
        let turn = rotation(&mut org);
        let pair = org.sample(&cols, 2);
        let (ca, cb) = (pair[0], pair[1]);
        let ys: Vec<f64> = mesh.verts.iter().map(|v| v[1]).collect();
        let ymin = ys.iter().copied().fold(f64::INFINITY, py_min);
        let ymax = ys.iter().copied().fold(f64::NEG_INFINITY, py_max);
        let range = if ymax - ymin == 0.0 { 1.0 } else { ymax - ymin };
        let heights: Vec<f64> = ys.iter().map(|y| (y - ymin) / range).collect(); // colour runs up the shape
        let centre = [pl.x, pl.y, pl.z];
        let turned: Vec<Vec3> = mesh.verts.iter().map(|&v| turn(v)).collect();
        let world = |scale: f64, flip: bool| -> Vec<Vec3> {
            turned
                .iter()
                .map(|q| {
                    let pt = std::array::from_fn(|k| centre[k] + pl.r * scale * q[k]);
                    if flip { mirrored(pt) } else { pt }
                })
                .collect()
        };
        let nrm: Vec<Vec3> = mesh.normals.iter().map(|&n| turn(n)).collect();
        let line = py_min(6.0, py_max(1.8, 4.2 * py_pow(8.0 / pl.z, 0.5))) * s;
        let echoes = org.random() < p.echo;
        for (flip, layer, glayer) in [(true, &refl, &refl_glow), (false, &objects, &glow)] {
            let nn: Vec<Vec3> = if flip {
                nrm.iter().map(|&n| mirrored(n)).collect()
            } else {
                nrm.clone()
            };
            if echoes {
                // larger, fainter copies: as if it vibrates
                for (scale, strength) in [(1.62, 0.13), (1.38, 0.24), (1.17, 0.42)] {
                    let pts = world(scale, flip);
                    draw_shape(
                        layer,
                        glayer,
                        &cam,
                        Posed {
                            verts: &pts,
                            faces: &mesh.faces,
                            normals: &nn,
                            heights: &heights,
                        },
                        (ca, cb),
                        line * 0.75,
                        strength,
                        false,
                    );
                }
            }
            let pts = world(1.0, flip);
            draw_shape(
                layer,
                glayer,
                &cam,
                Posed {
                    verts: &pts,
                    faces: &mesh.faces,
                    normals: &nn,
                    heights: &heights,
                },
                (ca, cb),
                line,
                1.0,
                true,
            );
        }
        // Its light on the floor underneath
        let (fx, fy) = cam.project([pl.x, 0.0, pl.z]);
        let rx = 1.5 * pl.big_r;
        let ry = py_max(2.0 * s, rx * EYE / pl.z * 1.4);
        let pool = RadialGradient::new(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        pool.set_matrix(Matrix::new(
            1.0 / rx,
            0.0,
            0.0,
            1.0 / ry,
            -fx / rx,
            -fy / ry,
        ));
        let col = lerp_col(ca, cb, 0.5);
        pool.add_color_stop_rgba(
            0.0,
            col[0],
            col[1],
            col[2],
            0.20 * py_min(1.0, 2.5 / (pl.y - pl.r + 1.0)),
        );
        pool.add_color_stop_rgba(1.0, col[0], col[1], col[2], 0.0);
        b.set_source(&pool).must();
        b.rectangle(fx - rx, fy - ry, 2.0 * rx, 2.0 * ry);
        b.fill().must();
    }
    cancel.check()?;

    // --- Put the layers together --------------------------------------------
    drop(b);
    base.flush();
    let img = pil::convert(&read_surface(&base, pil::from_cairo_bgrx), "RGBA");
    drop(base);
    // From here on the picture is worked on as pixels: at the size drawn.
    let (width, height) = (out_w, out_h);
    let row = scale.map_or(1.0, |(_, ky)| ky);
    let s = s * row;
    // Mirror images in the floor: a little soft, strongest near the horizon
    let fade: Vec<u8> = (0..height)
        .map(|y| {
            let y = f64::from(y) / row;
            if y < hz {
                0
            } else {
                (255.0 * (0.85 - 0.40 * (y - hz) / (hf - hz))).round_ties_even() as u8
            }
        })
        .collect();
    let fade = pil::resize(
        &pil::from_l(1, height, &fade),
        width,
        height,
        Resample::Nearest,
    );
    let mut mirror = pil::gaussian_blur(&refl.image(), 1.6 * s);
    let alpha = pil::multiply(&pil::getchannel(&mirror, 3), &fade);
    pil::putalpha(&mut mirror, &alpha);
    let img = pil::alpha_composite(&img, &mirror);
    drop(mirror);
    let img = pil::convert(&pil::alpha_composite(&img, &objects.image()), "RGB");
    cancel.check()?;

    // Bloom: the glow layer (and a dimmer one for the mirror images), blurred
    let mut mglow = pil::new("RGB", width, height, (0, 0, 0, 0));
    let rg = refl_glow.image();
    pil::paste(
        &mut mglow,
        &rg,
        0,
        0,
        Some(&pil::multiply(&pil::getchannel(&rg, 3), &fade)),
    );
    drop(rg);
    let glow_img = pil::screen(
        &pil::convert(&glow.image(), "RGB"),
        &pil::point(&mglow, |v| (f64::from(v) * 0.7).trunc()),
    );
    drop(mglow);
    let small = pil::resize(&glow_img, width / 4, height / 4, Resample::Bilinear);
    let wide = pil::resize(
        &pil::gaussian_blur(&small, 16.0 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let tight = pil::resize(
        &pil::gaussian_blur(&small, 3.5 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let img = pil::screen(&img, &pil::screen(&wide, &tight));
    cancel.check()?;

    let noise = pil::convert(&pil::noise(width, height, 10.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((
        img,
        Summary {
            palette,
            shared: p.shared,
            shapes: placed.len(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_order_matches_cpython() {
        // list(frozenset([...])) in CPython 3.15
        assert_eq!(set_order(&[3, 5, 11]), [11, 3, 5]);
        assert_eq!(set_order(&[0, 1, 16]), [0, 1, 16]);
        assert_eq!(set_order(&[0, 7, 8, 15]), [0, 8, 15, 7]);
        assert_eq!(set_order(&[0, 4, 8, 12, 16]), [0, 4, 8, 12, 16]);
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered_at_any_size() {
        for seed in [5, 8, 30] {
            for (width, height) in [(64, 36), (96, 64)] {
                let p = Params {
                    width,
                    height,
                    seed,
                    ..Params::default()
                };
                let (_, summary) = render(&p, &Cancel::NEVER).unwrap();
                assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
            }
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours() {
        let p = Params {
            width: 96,
            height: 54,
            seed: 5,
            grain: Grain::Flat,
            ..Params::default()
        };
        let shared = Params {
            shared: crate::palettes::shared("citrus"),
            ..p.clone()
        };
        let (a, sa) = render(&p, &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(sa.palette, sb.palette);
        assert!(sb.to_string().starts_with("citrus, "));
    }

    #[test]
    fn hull_faces() {
        let mut rng = Random::new(1);
        let mut count = |s| make_shape(s, &mut rng).faces.len();
        assert_eq!(count(Shape::Tetra), 4);
        assert_eq!(count(Shape::Cube), 6);
        assert_eq!(count(Shape::Octa), 8);
        assert_eq!(count(Shape::Icosa), 20);
        assert_eq!(count(Shape::Dodeca), 12);
        assert_eq!(count(Shape::Cylinder), 18);
        assert_eq!(count(Shape::Ball), 16 * 9);
    }

    #[test]
    fn shape_list() {
        assert_eq!(
            Shape::parse_list("cube, ball,,ring").unwrap(),
            [Shape::Cube, Shape::Ball, Shape::Ring]
        );
        assert!(
            Shape::parse_list("cube,blob")
                .unwrap_err()
                .to_string()
                .contains("unknown blob")
        );
    }
}
