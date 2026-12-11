//! The optional car (`--car`): ported from the Python script
//! `synthcar.py`.
//!
//! A low-poly 3D wireframe model of a DeLorean-like 80s coupe in the right
//! lane of the road, drawn from straight behind at about roof height.

use super::Scene;
use super::canvas::{Canvas, Src};
use super::fx::{CAR_DISTANCE, CAR_LANE, CAR_WIDTH};
use super::ground::Floor;
use crate::pymath::{Rgb, hexc, lerp_col, py_hypot, py_sum};
use cairo::{Context, Matrix, RadialGradient};
use std::f64::consts::PI;

type P3 = (f64, f64, f64);
/// A face: its corner points and what is drawn on it.
type Face = (Vec<P3>, Vec<Detail>);
/// A cross-section of the lower body: z, then (half width, height) at the top edge.
type Section = (f64, (f64, f64));

// The model, in car widths: x across (-0.5..0.5), y up, z forward from the rear.
const LENGTH: f64 = 2.25;
const BOTTOM: f64 = 0.14;
const BELT: f64 = 0.30; // the crease along the flank
const REAR: Section = (0.0, (0.46, 0.40));
const DECK: Section = (0.22, (0.46, 0.42));
const COWL: Section = (1.62, (0.46, 0.42));
const NOSE: Section = (LENGTH, (0.47, 0.27));
const ROOF_HALF: f64 = 0.33;
const ROOF_Y: f64 = 0.60;
const ROOF_Z: [f64; 2] = [0.95, 1.28];
const WHEELS_Z: [f64; 2] = [0.42, 1.83];
const WHEEL_R: f64 = 0.17;

const EYE_HEIGHT: f64 = 0.80; // camera height above the road, in car widths (roof is 0.60)
const EYE_DISTANCE: f64 = 3.0; // camera distance behind the rear bumper

/// Something drawn on a face: a filled lamp (with its colour) or a line.
enum Detail {
    Lamp(Vec<P3>, Rgb, f64),
    Line(Vec<P3>),
}

fn top(sec: Section, sx: f64) -> P3 {
    (sx * sec.1.0, sec.1.1, sec.0)
}
fn belt(sec: Section, sx: f64) -> P3 {
    (sx * 0.5, BELT.min(sec.1.1 - 0.03), sec.0)
}
fn low(sec: Section, sx: f64) -> P3 {
    (sx * 0.5, BOTTOM, sec.0)
}
fn roof(i: usize, sx: f64) -> P3 {
    (sx * ROOF_HALF, ROOF_Y, ROOF_Z[i])
}
fn mix(a: P3, b: P3, t: f64) -> P3 {
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

/// Draw the car on the road of `fl` (`draw_car(cv, fl, s, sg)` with the defaults).
pub(super) fn draw_car(cv: &Canvas<'_>, fl: &Floor, sc: &Scene) {
    let (distance, lane, width) = (CAR_DISTANCE, CAR_LANE, CAR_WIDTH);
    let s = sc.s;
    let x_road = fl.xr(distance) + lane;
    let (cx, by) = fl.proj_at(x_road, distance, 0.0); // where the rear bumper meets the road
    let u = width * fl.f / distance; // car width in pixels

    // Turn a little with the road, and show a bit of the flank that faces us
    let mut yaw = 0.5 * (fl.xr(distance + 0.6) - fl.xr(distance - 0.2)).atan2(0.8);
    yaw += 0.3 * x_road.atan2(distance);
    let yaw = (-0.2f64).max(0.2f64.min(yaw));
    let (cos, sin) = (yaw.cos(), yaw.sin());

    let view = |p: P3| -> P3 {
        let (x, y, z) = p;
        (x * cos + z * sin, y, EYE_DISTANCE - x * sin + z * cos)
    };
    let screen = |p: P3| -> (f64, f64) {
        let (x, y, d) = view(p);
        let k = EYE_DISTANCE / d;
        (
            cx + u * x * k,
            by - u * EYE_HEIGHT - u * (y - EYE_HEIGHT) * k,
        )
    };
    let depth = |pts: &[P3]| -> f64 {
        let vs: Vec<P3> = pts.iter().map(|&p| view(p)).collect();
        let n = vs.len() as f64;
        py_hypot(&[
            py_sum(vs.iter().map(|v| v.0)) / n,
            py_sum(vs.iter().map(|v| v.1)) / n - EYE_HEIGHT,
            py_sum(vs.iter().map(|v| v.2)) / n,
        ])
    };
    let path = |pts: &[P3], close: bool| {
        let sp: Vec<(f64, f64)> = pts.iter().map(|&p| screen(p)).collect();
        move |c: &Context| {
            c.move_to(sp[0].0, sp[0].1);
            for q in &sp[1..] {
                c.line_to(q.0, q.1);
            }
            if close {
                c.close_path();
            }
        }
    };
    // Edge colour by height: pink low on the body, cyan at the roof.
    let neon = |pts: &[P3]| -> Rgb {
        let h = py_sum(pts.iter().map(|p| p.1)) / pts.len() as f64;
        lerp_col(
            sc.cols.pink,
            sc.cols.cyan,
            1.0f64.min(0.0f64.max((h - 0.12) / 0.45)),
        )
    };
    let line = |pts: &[P3]| Detail::Line(pts.to_vec());

    let mut faces: Vec<Face> = Vec::new();

    // Rear panel: lamp grid, number plate, bumper lines
    let mut rear = Vec::new();
    let lamps = [
        ([1.0, 0.62, 0.15], 0.8),
        ([1.0, 0.12, 0.25], 1.0),
        ([1.0, 0.12, 0.25], 1.0),
        ([0.75, 0.7, 0.8], 0.35),
    ];
    let (cw, ch, gap) = (0.07, 0.05, 0.01);
    for sx in [-1.0, 1.0] {
        for (col, &(colr, a)) in lamps.iter().enumerate() {
            let xo = 0.445 - col as f64 * (cw + gap);
            let (p, q) = (sx * xo, sx * (xo - cw));
            let (xa, xb) = if q < p { (q, p) } else { (p, q) }; // sorted()
            for row in 0..2 {
                let ya = 0.265 + f64::from(row) * (ch + gap);
                rear.push(Detail::Lamp(
                    vec![
                        (xa, ya, 0.0),
                        (xb, ya, 0.0),
                        (xb, ya + ch, 0.0),
                        (xa, ya + ch, 0.0),
                    ],
                    colr,
                    a,
                ));
            }
        }
    }
    rear.push(line(&[
        (-0.1, 0.275, 0.0),
        (0.1, 0.275, 0.0),
        (0.1, 0.365, 0.0),
        (-0.1, 0.365, 0.0),
        (-0.1, 0.275, 0.0),
    ]));
    rear.push(line(&[(-0.5, 0.235, 0.0), (0.5, 0.235, 0.0)]));
    rear.push(line(&[(-0.5, 0.185, 0.0), (0.5, 0.185, 0.0)]));
    faces.push((
        vec![
            low(REAR, -1.0),
            belt(REAR, -1.0),
            top(REAR, -1.0),
            top(REAR, 1.0),
            belt(REAR, 1.0),
            low(REAR, 1.0),
        ],
        rear,
    ));

    // across(a, b, details): a panel spanning the width between two edges
    let across = |faces: &mut Vec<Face>,
                  a: &dyn Fn(f64) -> P3,
                  b: &dyn Fn(f64) -> P3,
                  details: Vec<Detail>| {
        faces.push((vec![a(-1.0), a(1.0), b(1.0), b(-1.0)], details));
    };
    // lines running the length of a panel
    let ribs = |a: &dyn Fn(f64) -> P3, b: &dyn Fn(f64) -> P3, n: i32| -> Vec<Detail> {
        (1..=n)
            .map(|k| {
                let t = f64::from(k) / f64::from(n + 1);
                Detail::Line(vec![mix(a(-1.0), a(1.0), t), mix(b(-1.0), b(1.0), t)])
            })
            .collect()
    };
    let t = |sec: Section| move |sx: f64| top(sec, sx);
    let r = |i: usize| move |sx: f64| roof(i, sx);
    across(&mut faces, &t(REAR), &t(DECK), vec![]);
    let louvres = (1..7)
        .map(|k| {
            let f = f64::from(k) / 7.0;
            Detail::Line(vec![
                mix(top(DECK, -1.0), roof(0, -1.0), f),
                mix(top(DECK, 1.0), roof(0, 1.0), f),
            ])
        })
        .collect();
    across(&mut faces, &t(DECK), &r(0), louvres);
    across(&mut faces, &r(0), &r(1), ribs(&r(0), &r(1), 1));
    across(&mut faces, &r(1), &t(COWL), vec![]);
    across(&mut faces, &t(COWL), &t(NOSE), ribs(&t(COWL), &t(NOSE), 3));
    faces.push((
        vec![
            low(NOSE, -1.0),
            belt(NOSE, -1.0),
            top(NOSE, -1.0),
            top(NOSE, 1.0),
            belt(NOSE, 1.0),
            low(NOSE, 1.0),
        ],
        vec![],
    ));

    for sx in [-1.0, 1.0] {
        // Side window, the shoulder below it, and the flat flank with door lines
        faces.push((
            vec![top(DECK, sx), roof(0, sx), roof(1, sx), top(COWL, sx)],
            vec![line(&[
                mix(roof(0, sx), roof(1, sx), 0.6),
                mix(top(DECK, sx), top(COWL, sx), 0.6),
            ])],
        ));
        faces.push((
            vec![
                belt(REAR, sx),
                top(REAR, sx),
                top(DECK, sx),
                top(COWL, sx),
                top(NOSE, sx),
                belt(NOSE, sx),
            ],
            vec![],
        ));
        faces.push((
            vec![low(REAR, sx), belt(REAR, sx), belt(NOSE, sx), low(NOSE, sx)],
            vec![
                line(&[(sx * 0.5, BELT, 1.06), (sx * 0.5, BOTTOM, 1.06)]),
                line(&[(sx * 0.5, BELT, 1.6), (sx * 0.5, BOTTOM, 1.6)]),
            ],
        ));
        // Wheels: the tyre seen from behind, and the rim on the flank
        for (i, &wz) in WHEELS_Z.iter().enumerate() {
            let tz = if i == 0 { wz - 0.12 } else { wz };
            faces.push((
                vec![
                    (sx * 0.30, 0.0, tz),
                    (sx * 0.52, 0.0, tz),
                    (sx * 0.52, 2.0 * WHEEL_R, tz),
                    (sx * 0.30, 2.0 * WHEEL_R, tz),
                ],
                vec![
                    line(&[(sx * 0.37, 0.0, tz), (sx * 0.37, BOTTOM, tz)]),
                    line(&[(sx * 0.45, 0.0, tz), (sx * 0.45, BOTTOM, tz)]),
                ],
            ));
            let circle = |k: i32, n: i32, f: f64| -> P3 {
                let ang = 2.0 * PI * f64::from(k) / f64::from(n);
                (
                    sx * 0.52,
                    WHEEL_R + f * WHEEL_R * ang.sin(),
                    wz + f * WHEEL_R * ang.cos(),
                )
            };
            let rim: Vec<P3> = (0..11).map(|k| circle(k, 10, 0.55)).collect();
            faces.push((
                (0..16).map(|k| circle(k, 16, 1.0)).collect(),
                vec![Detail::Line(rim)],
            ));
        }
    }

    // Shadow under the car, and the taillights' glow on the road behind it
    cv.fill(
        path(
            &[
                (-0.56, 0.0, -0.04),
                (0.56, 0.0, -0.04),
                (0.56, 0.0, LENGTH),
                (-0.56, 0.0, LENGTH),
            ],
            true,
        ),
        Some(&Src::Rgba([0.0, 0.0, 0.0], 0.7)),
        None,
    );
    let (rx, ry) = (0.7 * u, 0.22 * u);
    let refl = RadialGradient::new(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
    refl.set_matrix(Matrix::new(
        1.0 / rx,
        0.0,
        0.0,
        1.0 / ry,
        -cx / rx,
        -by / ry,
    ));
    refl.add_color_stop_rgba(0.0, 1.0, 0.2, 0.3, 0.34);
    refl.add_color_stop_rgba(0.6, 1.0, 0.2, 0.3, 0.1);
    refl.add_color_stop_rgba(1.0, 1.0, 0.2, 0.3, 0.0);
    let refl = Src::pattern(refl);
    cv.fill(
        |c| c.rectangle(cx - rx, by - 0.08 * u, 2.0 * rx, ry + 0.08 * u),
        Some(&refl),
        Some(&refl),
    );

    // Painter's algorithm: far faces first; each dark face hides what is behind it
    let line_w = 2.6 * s;
    let mut keyed: Vec<(f64, Face)> = faces.into_iter().map(|f| (-depth(&f.0), f)).collect();
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("face depth")); // stable, like sorted()
    let body = Src::Rgb(hexc("#0a0616"));
    for (_, (pts, details)) in &keyed {
        cv.fill_dark(path(pts, true), &body);
        cv.stroke(
            path(pts, true),
            &Src::Rgba(neon(pts), 0.95),
            line_w,
            3.0,
            0.7,
        );
        for d in details {
            match d {
                Detail::Lamp(dpts, colr, a) => {
                    cv.fill(
                        path(dpts, true),
                        Some(&Src::Rgba(*colr, *a)),
                        Some(&Src::Rgba(*colr, a * 0.9)),
                    );
                }
                Detail::Line(dpts) => {
                    cv.stroke(
                        path(dpts, false),
                        &Src::Rgba(neon(dpts), 0.55),
                        line_w * 0.65,
                        3.0,
                        0.3,
                    );
                }
            }
        }
    }
}
