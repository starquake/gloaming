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

/// `math.hypot(*coords)` as CPython computes it (`vector_norm` in
/// `Modules/mathmodule.c`): scaled, with error-free squaring through `fma`
/// and a final correction step, so it can differ from a naive
/// `sqrt(sum of squares)` in the last bit.
pub fn py_hypot(coords: &[f64]) -> f64 {
    let vec: Vec<f64> = coords.iter().map(|x| x.abs()).collect();
    let mut max = 0.0f64;
    let mut found_nan = false;
    for &x in &vec {
        found_nan |= x.is_nan();
        if x > max {
            max = x;
        }
    }
    vector_norm(vec, max, found_nan)
}

fn vector_norm(mut vec: Vec<f64>, max: f64, found_nan: bool) -> f64 {
    if max.is_infinite() {
        return max;
    }
    if found_nan {
        return f64::NAN;
    }
    if max == 0.0 || vec.len() <= 1 {
        return max;
    }
    let max_e = frexp_exp(max);
    if max_e < -1023 {
        // When max_e < -1023, ldexp(1.0, -max_e) would overflow.
        for x in &mut vec {
            *x /= f64::MIN_POSITIVE; // convert subnormals to normals
        }
        return f64::MIN_POSITIVE * vector_norm(vec, max / f64::MIN_POSITIVE, found_nan);
    }
    let scale = 2f64.powi(-max_e); // ldexp(1.0, -max_e), exact
    let (mut csum, mut frac1, mut frac2) = (1.0f64, 0.0f64, 0.0f64);
    let dl_mul = |x: f64, y: f64| {
        let z = x * y;
        (z, x.mul_add(y, -z))
    };
    let dl_fast_sum = |a: f64, b: f64| {
        let x = a + b;
        (x, (a - x) + b)
    };
    for &x in &vec {
        let x = x * scale; // lossless scaling
        let pr = dl_mul(x, x); // lossless squaring
        let sm = dl_fast_sum(csum, pr.0); // lossless addition
        csum = sm.0;
        frac1 += pr.1;
        frac2 += sm.1;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let pr = dl_mul(-h, h);
    let sm = dl_fast_sum(csum, pr.0);
    csum = sm.0;
    frac1 += pr.1;
    frac2 += sm.1;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h); // differential correction
    h / scale
}

/// The exponent C's `frexp` returns: `x = m * 2**e` with `0.5 <= m < 1`.
fn frexp_exp(x: f64) -> i32 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // subnormal
        return frexp_exp(x * 2f64.powi(54)) - 54;
    }
    exp - 1022
}

/// Python's `%` for floats: the result takes the sign of the divisor.
pub fn py_mod(a: f64, b: f64) -> f64 {
    // CPython float_rem: fmod, then shift into the divisor's sign.
    let mut m = a % b;
    if m == 0.0 {
        m = 0.0f64.copysign(b);
    } else if (b < 0.0) != (m < 0.0) {
        m += b;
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
    if div == 0.0 {
        0.0f64.copysign(vx / wx)
    } else {
        let mut fd = div.floor();
        if div - fd > 0.5 {
            fd += 1.0;
        }
        fd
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

/// [`lerp`] on each channel.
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
///
/// # Panics
///
/// If `h` is not six hex digits after the `#`; the generators only pass
/// their own colour constants.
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
    fn hypot_matches_cpython() {
        // Values from CPython 3.15: math.hypot(...).hex()
        assert_eq!(py_hypot(&[3.0, 4.0]), 5.0);
        assert_eq!(py_hypot(&[0.1, 0.2, 0.3]).to_bits(), 0x3fd7_f254_dab9_cc3a);
        assert_eq!(py_hypot(&[-1.5, 2.25, 1e-3]), 2.704_163_641_498_051);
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
