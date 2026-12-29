"""Times content search, the Rust's against the Blood's: speed.py WORK [ROUNDS]
[NEEDLE..], after build.sh WORK. Makes a tree of 6,500 documents (70 MB) out of
the README's words in WORK/speed, once.

Each needle is searched three times in each of ROUNDS processes (default 5),
the two programs by turns, and the quickest counts: the machine may be busy with
other work. `first` is the quickest first search of a process, which has every
file's formulas to look for; it is timed on a needle found nowhere."""
import os
import random
import re
import subprocess
import sys
from pathlib import Path

NEEDLES = [
    # Fills the cap.
    "needle", "e", "the", "t",
    # In some files or none, by how common the first letter is.
    "the lamp", "terminal", "tzqj", "escape hatch", "every zebra", "and the xylophone", "search that survives reflow",
    "zebra", "zzqq", "quartz", "jackdaw", "k9x", "7741",
    # Not ASCII, and punctuation that a parser rewrites.
    "café", "über", "日本語", "—", "it's not", "read--only",
    # Formulas.
    "x²", "x² and", "∑",
    # Longer than the pieces a filter looks for.
    "a paragraph pasted from somewhere else, whole, to find the file that it came from",
]

work = Path(sys.argv[1]).resolve()
rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 5
needles = sys.argv[3:] or NEEDLES
repo = Path(__file__).resolve().parents[4]
tree = work / "speed"
listing = work / "speed.list"

if not listing.exists():
    dice = random.Random(5)
    words = (repo / "README.md").read_text().split()
    paths = []
    for i in range(6500):
        path = tree / f"d{i % 40}" / f"n{i}.md"
        path.parent.mkdir(parents=True, exist_ok=True)
        text = " ".join(dice.choice(words) for _ in range(dice.randint(50, 3000)))
        if i % 13:
            text += f"\n\n#t{i % 700} [hub](../hub.md) needle\n"
        if i % 50 == 0:
            text += "\n$x^2$ and needles\n"
        path.write_text(text)
        os.utime(path, (1.7e9 + i % 900,) * 2)
        paths.append(str(path))
    dice.shuffle(paths)
    listing.write_text("\n".join(paths) + "\n")

home = work / "home"
home.mkdir(exist_ok=True)
env = os.environ | {"HOME": str(home), "XDG_CONFIG_HOME": f"{home}/config", "XDG_STATE_HOME": f"{home}/state", "XDG_CACHE_HOME": f"{home}/cache"}
programs = {"Rust": work / "target/release/dump", "Blood": work / "blood-dump"}
best = {side: {} for side in programs}
hits = {side: {} for side in programs}


def run(side, asked):
    out = subprocess.run([programs[side], "time", listing, *asked], env=env, capture_output=True, text=True, timeout=1800, check=True)
    for line in out.stdout.splitlines():
        name, n, us = line.split("\t")
        yield name, int(n), int(us) / 1000


for _ in range(rounds):
    for side in programs:
        for i, (_, _, ms) in enumerate(run(side, ["zzqq"])):
            if i == 0:
                best[side]["first"] = min(ms, best[side].get("first", ms))
    for side in programs:
        for name, n, ms in run(side, needles):
            best[side][name] = min(ms, best[side].get(name, ms))
            hits[side][name] = n

slower = 0
print(f"{'needle':<34}{'hits':>6}{'Rust ms':>10}{'Blood ms':>10}{'ratio':>7}")
for name in ["first", *needles, "tags"]:
    rust, blood = best["Rust"][name], best["Blood"][name]
    slower += blood > rust
    print(f"{re.sub('(.{28}).{4,}', r'\1...', name):<34}{hits['Rust'].get(name, 0):>6}{rust:>10.1f}{blood:>10.1f}{blood / rust:>7.2f}")
print(f"{slower} slower than the Rust; the hits {'agree' if hits['Rust'] == hits['Blood'] else 'DIFFER'}")
sys.exit(hits["Rust"] != hits["Blood"])
