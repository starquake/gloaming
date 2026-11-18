#!/usr/bin/env python3
"""Write rng-vectors.json: what CPython's random.Random returns, call by call.

Each case seeds one Random and then makes the listed calls in order on that
same object; the Rust port must return the same values in the same order.
Floats are stored as repr() strings (shortest round-trip) and as hex.
"""
import json
import pathlib
import random
import sys

SEEDS = [0, 1, 2, 7, 13, 21, 4242, 7 * 7919 + 3, 21 * 7919 + 11, 740_316, 740_316 * 7 + 4,
         2**31, 2**32 + 5, 2**70 + 123]
FLOAT_SEEDS = [0.5, 0.123456789, 0.9999999999, random.Random(7).random(), random.Random(203).random()]


def fl(x):
    return {"repr": repr(x), "hex": x.hex()}


def ops(r):
    out = []
    def rec(op, args, res):
        out.append({"op": op, "args": args, "result": res})
    for _ in range(4):
        rec("random", [], fl(r.random()))
    for a, b in ((0.0, 1.0), (0.25, 0.9), (-2.5, 2.5), (0, 6.28), (0, 7680)):
        rec("uniform", [a, b], fl(r.uniform(a, b)))
    for a, b in ((4, 6), (2, 3), (7, 10), (0, 1), (1, 1000000)):
        for _ in range(3):
            rec("randint", [a, b], r.randint(a, b))
    for n in (1_000_000, 7, 1):
        rec("randrange", [n], r.randrange(n))
    for n in (2, 3, 5, 6, 7, 12, 257):
        for _ in range(3):
            rec("choice_index", [n], r.choice(range(n)))
    for w in ((4, 4, 3, 2), (3, 5, 2)):
        for _ in range(4):
            rec("choices_index", [list(w)], r.choices(range(len(w)), weights=w)[0])
    for n in (2, 6, 10, 53):
        x = list(range(n))
        r.shuffle(x)
        rec("shuffle", [n], x)
    for n, k in ((3, 2), (4, 2), (6, 2), (25, 2)):
        rec("sample", [n, k], r.sample(range(n), k))
    for _ in range(3):
        rec("random", [], fl(r.random()))
    return out


cases = []
for s in SEEDS:
    cases.append({"seed_type": "int", "seed": str(s), "calls": ops(random.Random(s))})
for s in FLOAT_SEEDS:
    cases.append({"seed_type": "float", "seed": fl(s), "hash": str(hash(s)),
                  "calls": ops(random.Random(s))})
doc = {"python": sys.version, "note": __doc__, "cases": cases}
out = pathlib.Path(__file__).resolve().parent.parent / "rng-vectors.json"
out.write_text(json.dumps(doc, indent=1))
print(out, len(cases), "cases")
