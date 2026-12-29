"""Compares two files of filter answers: wider.py NAME RUST BLOOD. Each needle
has a pair: does the filter pass the file, does the reader find it there. The
Blood may pass a file the Rust does not, never the other way, and neither
should pass over a file the reader matches."""
import sys
from pathlib import Path

name, rust, blood = sys.argv[1], *(Path(p).read_text().split("\n") for p in sys.argv[2:4])
count = {"same": 0, "only the Blood passes it": 0, "only the Rust passes it": 0, "the readers differ": 0}
missed = {"Rust": 0, "Blood": 0}


def answers(line):
    out, i = [], 0
    while i < len(line):
        n = 1 if line[i] == "-" else 2
        out.append(line[i:i + n])
        i += n
    return out


for a, b in zip(rust, blood):
    for x, y in zip(answers(a), answers(b), strict=True):
        missed["Rust"] += x == "0y"
        missed["Blood"] += y == "0y"
        if x == y:
            count["same"] += 1
        elif x[-1] != y[-1]:
            count["the readers differ"] += 1
        else:
            count[f"only the {'Blood' if y[0] == '1' else 'Rust'} passes it"] += 1
print(f"{name}: {len(rust) - 1} cases,", ", ".join(f"{n} {k}" for k, n in count.items()) + ";", f"files missed: {missed}")
bad = missed["Blood"] + count["only the Rust passes it"] + count["the readers differ"]
sys.exit(1 if bad or len(rust) != len(blood) or len(rust) < 2 else 0)
