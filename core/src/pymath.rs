//! Small pieces of Python semantics and the helpers every script shares.
//!
//! Exactness rules followed throughout the generators: `f64` everywhere the
//! scripts use floats, the same expression order (Python evaluates `a * b / c`
//! as `(a * b) / c`), `powf` for `**` (C `pow`, like CPython), and the
//! functions below where Python's behaviour differs from Rust's.

/// An RGB colour with channels in 0..=1.
pub type Rgb = [f64; 3];

/// `sum(iterable)` over floats as CPython 3.12+ computes it: the first value
/// as is (`0 + x`), then Neumaier-compensated addition (`cs_add` in
/// `Python/bltinmodule.c`).
pub fn py_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut it = values.into_iter();
    let Some(first) = it.next() else {
        return 0.0;
    };
    // int 0 + float x is computed as 0.0 + x.
    let mut hi = 0.0 + first;
    let mut lo = 0.0f64;
    for x in it {
        let t = hi + x;
        if hi.abs() >= x.abs() {
            lo += (hi - t) + x;
        } else {
            lo += (x - t) + hi;
        }
        hi = t;
    }
    if lo != 0.0 && lo.is_finite() {
        hi + lo
    } else {
        hi
    }
}

/// Python's `%` for floats: the result takes the sign of the divisor.
pub fn py_mod(a: f64, b: f64) -> f64 {
    // CPython float_rem: fmod, then shift into the divisor's sign.
    let mut m = a % b;
    if m != 0.0 {
        if (b < 0.0) != (m < 0.0) {
            m += b;
        }
    } else {
        m = 0.0f64.copysign(b);
    }
    m
}

/// Python's `a // b` for floats (`_float_div_mod` in `Objects/floatobject.c`),
/// which is not always `floor(a / b)`.
pub fn py_floordiv(vx: f64, wx: f64) -> f64 {
    let m = vx % wx;
    let mut div = (vx - m) / wx;
    if m != 0.0 && (wx < 0.0) != (m < 0.0) {
        div -= 1.0; // the remainder takes the divisor's sign
    }
    if div != 0.0 {
        let mut fd = div.floor();
        if div - fd > 0.5 {
            fd += 1.0;
        }
        fd
    } else {
        0.0f64.copysign(vx / wx)
    }
}

/// `x ** y` for floats: C `pow`, like CPython. The exponent goes through
/// `black_box` so the compiler cannot turn `pow(x, 2.0)` into `x * x` or
/// `pow(x, 0.5)` into `sqrt(x)`, which can round differently.
pub fn py_pow(x: f64, y: f64) -> f64 {
    x.powf(std::hint::black_box(y))
}

/// `lerp(a, b, t)` = `a + (b - a) * t`.
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn lerp_col(c1: Rgb, c2: Rgb, t: f64) -> Rgb {
    [
        lerp(c1[0], c2[0], t),
        lerp(c1[1], c2[1], t),
        lerp(c1[2], c2[2], t),
    ]
}

/// `smoothstep(e0, e1, x)` as the scripts define it.
pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = 1.0f64.min(0.0f64.max((x - e0) / (e1 - e0)));
    t * t * (3.0 - 2.0 * t)
}

/// `hexc("#rrggbb")`: channels divided by 255.
pub fn hexc(h: &str) -> Rgb {
    let h = h.trim_start_matches('#');
    let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).expect("hex colour") as f64 / 255.0;
    [ch(0), ch(2), ch(4)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compensated_sum_differs_from_naive() {
        // sum([1e16, 1.0, -1e16]) is 1.0 in Python 3.12+, 0.0 naively.
        assert_eq!(py_sum([1e16, 1.0, -1e16]), 1.0);
        assert_eq!(py_sum([0.1, 0.2, 0.3]), 0.6);
        assert_eq!(py_sum(std::iter::empty()), 0.0);
    }

    #[test]
    fn modulo_follows_divisor() {
        assert_eq!(py_mod(-1.0, 24.0), 23.0);
        assert_eq!(py_mod(25.5, 24.0), 1.5);
        assert_eq!(py_mod(1.0, -3.0), -2.0);
    }

    #[test]
    fn smoothstep_clamps() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert_eq!(smoothstep(0.0, 1.0, 0.5), 0.5);
    }
}
