"""Compares what `appdump keys` printed on both sides: compare_keys.py RUST BLOOD.

All but the last lines are the same text. Those, `= ACTION`, give the actions
their numbers, and each language prints an action its own way: both are cut to
their names and numbers."""
import re
import sys
from pathlib import Path

rust, blood = (Path(p).read_text().splitlines() for p in sys.argv[1:3])


def rust_words(line):
    line = re.sub(r"'(\\?.)'", lambda m: str(ord(m[1][-1])), line)
    return re.findall(r"-?\w+", line)


def blood_words(line):
    line = re.sub(r"\b[A-Z]\w*\.", "", line)
    line = re.sub(r"\b(\d+|raw|value): ", "", line)
    return [w for w in re.findall(r"-?\w+", line) if w != "Do"]


bad = actions = 0
for i in range(max(len(rust), len(blood))):
    a, b = (x[i] if i < len(x) else "" for x in (rust, blood))
    if a.startswith("= ") and b.startswith("= "):
        actions += 1
        same = rust_words(a) == blood_words(b)
    else:
        same = a == b
    if not same:
        bad += 1
        if bad < 9:
            print(f"line {i + 1}\n  rust  {a[:300]}\n  blood {b[:300]}")
first = sum(a.startswith("map ") for a in rust)
stateful = sum(a.startswith(("map 0 ", "map 1 ", "map 2 ", "map 3 ", "map 4 ")) for a in rust)
print(f"keys: {first} keys, {stateful * stateful // 5} pairs, {actions} actions; {len(rust)} lines, {bad} differ")
sys.exit(1 if bad or not rust else 0)
