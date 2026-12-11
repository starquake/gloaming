//! Stage A: `pyrandom::Random` against `rng-vectors.json`, call by call.

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use gloaming_core::pyrandom::{Random, hash_float};
use serde_json::Value;

fn vectors() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../rng-vectors.json");
    let text = std::fs::read_to_string(path).expect("read rng-vectors.json");
    serde_json::from_str(&text).expect("parse rng-vectors.json")
}

/// Parse Python's `float.hex()` output, e.g. `0x1.b0580f98a7dbep-1`.
fn parse_hex_float(s: &str) -> f64 {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let s = s.strip_prefix("0x").expect("hex float");
    let (mantissa, exp) = s.split_once('p').expect("exponent");
    let (int_part, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut value = u64::from_str_radix(int_part, 16).unwrap() as f64;
    let mut scale = 1.0 / 16.0;
    for c in frac.chars() {
        value += c.to_digit(16).unwrap() as f64 * scale;
        scale /= 16.0;
    }
    let v = value * 2f64.powi(exp.parse().unwrap());
    if neg { -v } else { v }
}

fn float_result(v: &Value) -> f64 {
    parse_hex_float(v["hex"].as_str().unwrap())
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_i64().unwrap())
        .collect()
}

fn uarg(args: &Value, i: usize) -> usize {
    args[i].as_u64().unwrap() as usize
}

#[test]
fn hex_parser_round_trips() {
    assert_eq!(parse_hex_float("0x1.0000000000000p-1"), 0.5);
    assert_eq!(
        parse_hex_float("0x1.b0580f98a7dbep-1"),
        0.844_421_851_525_048_1
    );
    assert_eq!(parse_hex_float("0x0.0p+0"), 0.0);
}

#[test]
fn every_vector_matches() {
    let doc = vectors();
    let cases = doc["cases"].as_array().unwrap();
    assert_ne!(cases.len(), 0);
    let mut checked = 0;
    for case in cases {
        let seed_type = case["seed_type"].as_str().unwrap();
        let (label, mut r) = match seed_type {
            "int" => {
                let s = case["seed"].as_str().unwrap();
                (
                    format!("int seed {s}"),
                    Random::new(s.parse::<i128>().unwrap()),
                )
            }
            "float" => {
                let s = float_result(&case["seed"]);
                let want: i64 = case["hash"].as_str().unwrap().parse().unwrap();
                assert_eq!(hash_float(s), want, "hash({s:?})");
                (format!("float seed {s:?}"), Random::from_float(s))
            }
            other => panic!("unknown seed type {other}"),
        };
        for (i, call) in case["calls"].as_array().unwrap().iter().enumerate() {
            let op = call["op"].as_str().unwrap();
            let args = &call["args"];
            let want = &call["result"];
            let at = format!("{label}, call {i} ({op} {args})");
            match op {
                "random" => assert_eq!(r.random().to_bits(), float_result(want).to_bits(), "{at}"),
                "uniform" => {
                    let got = r.uniform(args[0].as_f64().unwrap(), args[1].as_f64().unwrap());
                    assert_eq!(got.to_bits(), float_result(want).to_bits(), "{at}");
                }
                "randint" => {
                    let got = r.randint(args[0].as_i64().unwrap(), args[1].as_i64().unwrap());
                    assert_eq!(got, want.as_i64().unwrap(), "{at}");
                }
                "randrange" => {
                    assert_eq!(
                        r.randrange(args[0].as_i64().unwrap()),
                        want.as_i64().unwrap(),
                        "{at}"
                    );
                }
                "choice_index" => {
                    assert_eq!(
                        r.choice_index(uarg(args, 0)) as i64,
                        want.as_i64().unwrap(),
                        "{at}"
                    );
                }
                "choices_index" => {
                    let w: Vec<f64> = args[0]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_f64().unwrap())
                        .collect();
                    assert_eq!(r.choices_index(&w) as i64, want.as_i64().unwrap(), "{at}");
                }
                "shuffle" => {
                    let mut x: Vec<i64> = (0..uarg(args, 0) as i64).collect();
                    r.shuffle(&mut x);
                    assert_eq!(x, ints(want), "{at}");
                }
                "sample" => {
                    let got: Vec<i64> = r
                        .sample_indices(uarg(args, 0), uarg(args, 1))
                        .into_iter()
                        .map(|x| x as i64)
                        .collect();
                    assert_eq!(got, ints(want), "{at}");
                }
                other => panic!("unknown op {other} at {at}"),
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 1273, "number of calls checked");
}
