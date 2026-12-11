//! A port of CPython's `random.Random` (Python 3.15), bit for bit.
//!
//! Sources ported:
//! - `Modules/_randommodule.c`: the Mersenne Twister core, `random()`,
//!   `getrandbits()` and `seed()` (`init_genrand`, `init_by_array`,
//!   `random_seed`).
//! - `Lib/random.py`: `_randbelow_with_getrandbits`, `randrange`, `randint`,
//!   `choice`, `choices`, `shuffle`, `sample`, `uniform`.
//! - `Python/pyhash.c`: `_Py_HashDouble`, used when a float is the seed.
//!
//! Every method consumes exactly the twister words its Python counterpart
//! consumes, in the same order. That is the whole point of this module: the
//! generators draw thousands of numbers and any extra or missing call shifts
//! everything after it.

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

/// CPython's `random.Random`.
#[derive(Clone)]
pub struct Random {
    state: [u32; N],
    index: usize,
}

impl std::fmt::Debug for Random {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Random")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

impl Random {
    /// `random.Random(n)` for an integer seed. Python uses `abs(n)`.
    pub fn new(seed: i128) -> Self {
        Self::from_unsigned(seed.unsigned_abs())
    }

    /// `random.Random(x)` for a float seed.
    ///
    /// CPython seeds with `(size_t)hash(x)`, the hash reinterpreted as
    /// unsigned. For the non-negative floats the generators use (outputs of
    /// `random()`) that is the same as `abs(hash(x))`.
    pub fn from_float(seed: f64) -> Self {
        Self::from_unsigned(u128::from(hash_float(seed) as u64))
    }

    /// Seed from a non-negative integer: split into 32-bit words, least
    /// significant first, at least one word (`random_seed` in C).
    pub fn from_unsigned(n: u128) -> Self {
        let mut key = Vec::with_capacity(4);
        let mut rest = n;
        loop {
            key.push(rest as u32);
            rest >>= 32;
            if rest == 0 {
                break;
            }
        }
        Self::from_key(&key)
    }

    /// `init_by_array` with an explicit key.
    ///
    /// # Panics
    ///
    /// If `key` is empty.
    pub fn from_key(key: &[u32]) -> Self {
        assert!(!key.is_empty(), "init_by_array needs a key");
        let mut r = Random {
            state: [0; N],
            index: N,
        };
        r.init_by_array(key);
        r
    }

    fn init_genrand(&mut self, s: u32) {
        let mt = &mut self.state;
        mt[0] = s;
        for i in 1..N {
            mt[i] = 1_812_433_253u32
                .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        self.index = N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19_650_218);
        let mt = &mut self.state;
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..N.max(key.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
    }

    /// `genrand_uint32`: one tempered twister word.
    pub fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            let mt = &mut self.state;
            let mag = |y: u32| if y & 1 == 0 { 0 } else { MATRIX_A };
            for kk in 0..N - M {
                let y = (mt[kk] & UPPER_MASK) | (mt[kk + 1] & LOWER_MASK);
                mt[kk] = mt[kk + M] ^ (y >> 1) ^ mag(y);
            }
            for kk in N - M..N - 1 {
                let y = (mt[kk] & UPPER_MASK) | (mt[kk + 1] & LOWER_MASK);
                mt[kk] = mt[kk + M - N] ^ (y >> 1) ^ mag(y);
            }
            let y = (mt[N - 1] & UPPER_MASK) | (mt[0] & LOWER_MASK);
            mt[N - 1] = mt[M - 1] ^ (y >> 1) ^ mag(y);
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `random()`: a float in [0, 1) with 53 bits, from two words.
    pub fn random(&mut self) -> f64 {
        let a = self.next_u32() >> 5;
        let b = self.next_u32() >> 6;
        (f64::from(a) * 67_108_864.0 + f64::from(b)) * (1.0 / 9_007_199_254_740_992.0)
    }

    /// `getrandbits(k)` for `k <= 64` (the generators never need more).
    ///
    /// # Panics
    ///
    /// If `k` is more than 64.
    pub fn getrandbits(&mut self, k: u32) -> u64 {
        assert!(k <= 64, "getrandbits({k}) is not supported");
        match k {
            0 => 0,
            1..=32 => u64::from(self.next_u32() >> (32 - k)),
            _ => {
                // Words fill from least to most significant; the last one
                // drops its low bits.
                let lo = u64::from(self.next_u32());
                let hi = u64::from(self.next_u32() >> (64 - k));
                lo | (hi << 32)
            }
        }
    }

    /// `_randbelow_with_getrandbits(n)`: uniform in `0..n`, `n > 0`.
    ///
    /// # Panics
    ///
    /// If `n` is 0.
    pub fn randbelow(&mut self, n: u64) -> u64 {
        assert!(n > 0, "randbelow(0)");
        let k = 64 - n.leading_zeros(); // n.bit_length()
        let mut r = self.getrandbits(k);
        while r >= n {
            r = self.getrandbits(k);
        }
        r
    }

    /// `randrange(stop)`.
    ///
    /// # Panics
    ///
    /// If `stop` is not positive, as Python raises `ValueError`.
    pub fn randrange(&mut self, stop: i64) -> i64 {
        assert!(stop > 0, "empty range for randrange()");
        self.randbelow(stop as u64) as i64
    }

    /// `randrange(start, stop)`.
    ///
    /// # Panics
    ///
    /// If the range is empty, as Python raises `ValueError`.
    pub fn randrange2(&mut self, start: i64, stop: i64) -> i64 {
        let width = stop - start;
        assert!(width > 0, "empty range in randrange({start}, {stop})");
        start + self.randbelow(width as u64) as i64
    }

    /// `randrange(start, stop, step)`.
    ///
    /// # Panics
    ///
    /// If `step` is 0 or the range is empty, as Python raises `ValueError`.
    pub fn randrange3(&mut self, start: i64, stop: i64, step: i64) -> i64 {
        assert!(step != 0, "zero step for randrange()");
        let width = stop - start;
        let n = match step {
            1 => return self.randrange2(start, stop),
            s if s > 0 => (width + s - 1).div_euclid(s),
            s => (width + s + 1).div_euclid(s),
        };
        assert!(n > 0, "empty range in randrange({start}, {stop}, {step})");
        start + step * self.randbelow(n as u64) as i64
    }

    /// `randint(a, b)`: inclusive at both ends.
    ///
    /// # Panics
    ///
    /// If `b` is less than `a`, as Python raises `ValueError`.
    pub fn randint(&mut self, a: i64, b: i64) -> i64 {
        assert!(b >= a, "empty range in randint({a}, {b})");
        a + self.randbelow((b - a + 1) as u64) as i64
    }

    /// `uniform(a, b)`: `a + (b - a) * random()`, same expression order.
    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }

    /// Index chosen by `choice(seq)` for a sequence of length `len`.
    ///
    /// # Panics
    ///
    /// If `len` is 0, as Python raises `IndexError`.
    pub fn choice_index(&mut self, len: usize) -> usize {
        assert!(len > 0, "Cannot choose from an empty sequence");
        self.randbelow(len as u64) as usize
    }

    /// `choice(seq)`.
    ///
    /// # Panics
    ///
    /// If `seq` is empty, as Python raises `IndexError`.
    pub fn choice<'a, T>(&mut self, seq: &'a [T]) -> &'a T {
        &seq[self.choice_index(seq.len())]
    }

    /// Index chosen by `choices(range(len(weights)), weights=weights)[0]`.
    ///
    /// Cumulative weights are summed left to right (`itertools.accumulate`),
    /// and the pick is `bisect_right(cum, random() * total, 0, n - 1)`.
    ///
    /// # Panics
    ///
    /// As [`Self::choices_index_cum`].
    pub fn choices_index(&mut self, weights: &[f64]) -> usize {
        let cum = cumulative(weights);
        self.choices_index_cum(&cum)
    }

    /// Like [`Self::choices_index`] with precomputed cumulative weights.
    ///
    /// # Panics
    ///
    /// If `cum` is empty or its total is not a positive finite number, as
    /// Python raises `ValueError`.
    pub fn choices_index_cum(&mut self, cum: &[f64]) -> usize {
        let n = cum.len();
        assert!(n > 0, "choices from an empty population");
        let total = cum[n - 1];
        assert!(total > 0.0, "Total of weights must be greater than zero");
        assert!(total.is_finite(), "Total of weights must be finite");
        let x = self.random() * total;
        bisect_right(cum, x, 0, n - 1)
    }

    /// `choices(population, weights=weights, k=k)`.
    ///
    /// # Panics
    ///
    /// If there are not as many weights as items, or as
    /// [`Self::choices_index_cum`], as Python raises `ValueError`.
    pub fn choices<'a, T>(&mut self, population: &'a [T], weights: &[f64], k: usize) -> Vec<&'a T> {
        assert_eq!(
            population.len(),
            weights.len(),
            "The number of weights does not match the population"
        );
        let cum = cumulative(weights);
        (0..k)
            .map(|_| &population[self.choices_index_cum(&cum)])
            .collect()
    }

    /// `choices(population, k=k)` without weights: `floor(random() * n)`.
    pub fn choices_unweighted_index(&mut self, n: usize) -> usize {
        (self.random() * n as f64).floor() as usize
    }

    /// `shuffle(x)` in place.
    pub fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            let j = self.randbelow(i as u64 + 1) as usize;
            x.swap(i, j);
        }
    }

    /// Indices chosen by `sample(range(n), k)`, in selection order.
    ///
    /// # Panics
    ///
    /// If `k` is more than `n`, as Python raises `ValueError`.
    pub fn sample_indices(&mut self, n: usize, k: usize) -> Vec<usize> {
        assert!(k <= n, "Sample larger than population or is negative");
        let mut setsize = 21usize;
        if k > 5 {
            // 4 ** ceil(log(k * 3, 4)); math.log(x, base) is log(x) / log(base).
            let e = ((k as f64 * 3.0).ln() / 4f64.ln()).ceil() as u32;
            setsize += 4usize.pow(e);
        }
        let mut result = Vec::with_capacity(k);
        if n <= setsize {
            let mut pool: Vec<usize> = (0..n).collect();
            for i in 0..k {
                let j = self.randbelow((n - i) as u64) as usize;
                result.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut selected = std::collections::HashSet::with_capacity(k);
            for _ in 0..k {
                let mut j = self.randbelow(n as u64) as usize;
                while selected.contains(&j) {
                    j = self.randbelow(n as u64) as usize;
                }
                selected.insert(j);
                result.push(j);
            }
        }
        result
    }

    /// `sample(population, k)`.
    ///
    /// # Panics
    ///
    /// As [`Self::sample_indices`].
    pub fn sample<T: Clone>(&mut self, population: &[T], k: usize) -> Vec<T> {
        self.sample_indices(population.len(), k)
            .into_iter()
            .map(|i| population[i].clone())
            .collect()
    }
}

fn cumulative(weights: &[f64]) -> Vec<f64> {
    let mut acc = 0.0;
    let mut first = true;
    weights
        .iter()
        .map(|&w| {
            // accumulate() starts from the first element itself, not 0 + w.
            acc = if first { w } else { acc + w };
            first = false;
            acc
        })
        .collect()
}

/// `bisect.bisect_right(a, x, lo, hi)`.
fn bisect_right(a: &[f64], x: f64, mut lo: usize, mut hi: usize) -> usize {
    while lo < hi {
        let mid = (lo + hi) / 2;
        if x < a[mid] {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

const HASH_BITS: u32 = 61;
const HASH_MODULUS: u64 = (1 << HASH_BITS) - 1;
const HASH_INF: i64 = 314_159;

/// CPython's `hash(float)` (`_Py_HashDouble` in `Python/pyhash.c`, 64-bit).
///
/// NaN hashes by object identity in CPython; this returns 0 for it, which
/// no generator relies on.
pub fn hash_float(v: f64) -> i64 {
    if !v.is_finite() {
        return if v.is_nan() {
            0
        } else if v > 0.0 {
            HASH_INF
        } else {
            -HASH_INF
        };
    }
    let (mut m, mut e) = frexp(v);
    let mut negative = false;
    if m < 0.0 {
        negative = true;
        m = -m;
    }
    let mut x: u64 = 0;
    while m != 0.0 {
        x = ((x << 28) & HASH_MODULUS) | (x >> (HASH_BITS - 28));
        m *= 268_435_456.0; // 2**28
        e -= 28;
        let y = m as u64; // integer part
        m -= y as f64;
        x += y;
        if x >= HASH_MODULUS {
            x -= HASH_MODULUS;
        }
    }
    let bits = HASH_BITS as i32;
    let e = if e >= 0 {
        e % bits
    } else {
        bits - 1 - ((-1 - e) % bits)
    } as u32;
    x = ((x << e) & HASH_MODULUS) | (x >> (HASH_BITS - e));
    if negative {
        x = x.wrapping_neg();
    }
    if x == u64::MAX {
        x = u64::MAX - 1; // -1 is reserved for errors: becomes -2
    }
    x as i64
}

/// C's `frexp`: `v = m * 2**e` with `0.5 <= |m| < 1`, or `(0, 0)` for zero.
fn frexp(v: f64) -> (f64, i32) {
    if v == 0.0 {
        return (v, 0);
    }
    let bits = v.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        // Subnormal: scale into the normal range first.
        let (m, e) = frexp(v * f64::from_bits(0x4350_0000_0000_0000)); // 2**54
        return (m, e - 54);
    }
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52));
    (m, exp - 1022)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frexp_matches_c() {
        assert_eq!(frexp(1.0), (0.5, 1));
        assert_eq!(frexp(0.5), (0.5, 0));
        assert_eq!(frexp(-3.0), (-0.75, 2));
        assert_eq!(frexp(f64::MIN_POSITIVE / 4.0), (0.5, -1023));
    }

    #[test]
    fn float_hash_of_integers_matches_int_hash() {
        // hash(2.0) == hash(2), hash(-1.0) == -2 in CPython.
        assert_eq!(hash_float(2.0), 2);
        assert_eq!(hash_float(-1.0), -2);
        assert_eq!(hash_float(0.0), 0);
        assert_eq!(hash_float(0.5), 1_152_921_504_606_846_976);
    }
}
