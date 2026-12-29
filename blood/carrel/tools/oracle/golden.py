"""Writes the committed golden tests from the Rust's answers: golden.py WORK,
after run.sh WORK. Rewrites term/src/golden_tests.blood and
carrel/src/golden_{,theme_}tests.blood."""
import random
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
BLOOD = Path(__file__).resolve().parents[3]
RUST = WORK / "target/release/termdump"
HEAD = "// Written by blood/carrel/tools/oracle/golden.py from the Rust's answers. Do not edit.\n"
r = random.Random(14)


def fnv(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = (h ^ b) * 0x100000001B3 & (1 << 64) - 1
    return "0x%016x" % h


def raw(name, lines):
    text = "\n".join(lines)
    assert '"##' not in text
    return f'priv const {name}: str = r##"{text}"##\n'


# --- the terminal layer ------------------------------------------------------
cases = (WORK / "cases/frames1").read_text().split("\n")[:-1]
starts = [i for i, l in enumerate(cases) if l.startswith("N ")] + [len(cases)]
runs = [cases[a:b] for a, b in zip(starts, starts[1:])]
script = [l for run in r.sample([x for x in runs if sum(map(len, x)) < 3000], 40) for l in run]
(WORK / "golden.in").write_text("\n".join(script) + "\n")
frames = subprocess.run([RUST, "frames", WORK / "golden.in"], check=True, capture_output=True, text=True).stdout.split("\n")[:-1]

events = list(zip((WORK / "cases/events").read_text().split("\n"), (WORK / "out/events.rust").read_text().split("\n")))[:-1]
picked = r.sample([e for e in events if len(e[0]) < 120], 900)

(BLOOD / "term/src/golden_tests.blood").write_text(
    HEAD
    + "// Scripts for `oracle_frames` and `oracle_events`, and what the Rust wrote and\n// read. oracle_tests.blood has the runners, which define both spellings.\nnamespace term\n\n"
    + raw("FRAMES", script) + "\n" + raw("FRAMES_SENT", frames) + "\n"
    + raw("INPUT", [e[0] for e in picked]) + "\n" + raw("INPUT_READ", [e[1] for e in picked])
    + '''
priv fn same(o: std.bytes.Bytes, want: str) -> u64 {
    let got = (o.to_str() ?? "BAD").split("\\n")
    let lines = want.split("\\n")
    assert got.len() == lines.len() + 1
    for i in 0..lines.len() { assert got[i] == lines[i] }
    lines.len()
}

test "golden: the bytes sent for frames" {
    let o = std.bytes.Bytes.new()
    oracle_frames("$FRAMES\\n", mut o)
    assert same(o, FRAMES_SENT) == %d
}

test "golden: the events read from input" {
    let o = std.bytes.Bytes.new()
    oracle_events("$INPUT\\n", mut o)
    assert same(o, INPUT_READ) == %d
}
''' % (len(frames), len(picked))
)

# --- math art and themes -----------------------------------------------------
formulas = (WORK / "cases/math").read_bytes().decode().split("\x1e")
art = (WORK / "out/math.rust").read_text().split("\n")[:-1]
both = [(f, art[2 * i], art[2 * i + 1]) for i, f in enumerate(formulas)]
usable = [c for c in both if c[1] != "-" and len(c[0]) < 300 and len(c[1]) < 1500]
refused = [c for c in both if c[1].startswith(("none", "#")) and len(c[0]) < 700]
corpus = [c for c in both[:9000] if c in usable]
chosen = r.sample(corpus, 350) + r.sample([c for c in both[9000:] if c in set(usable)], 350) + refused[:12]
# A refused box is 65,535 spaces, so its answer is a hash and not kept in full.
lines = [f"{f.encode().hex()}\t{a}\t{b}" for f, a, b in chosen]

styles = (WORK / "out/themes.rust").read_text().split("\n")
palettes = {}
order = []
for l in styles:
    name, mono = (l.split(" ") + [""])[:2]
    if name.endswith(".toml") or name in ("set", "cycle", ""):
        continue
    if name not in palettes:
        palettes[name] = {"false": "", "true": ""}
        order.append(name)
    palettes[name][mono] += l + "\n"

desktops = []
folder = WORK / "golden-desktop"
folder.mkdir(exist_ok=True)
picked_files = r.sample(sorted((WORK / "cases/desktop").glob("*.toml")), 40)
paths = []
for i, f in enumerate(picked_files):
    try:
        f.read_bytes().decode()
    except UnicodeDecodeError:
        continue
    # The runner says `desktop` for the file's name, so every copy has it.
    (folder / str(i)).mkdir(exist_ok=True)
    p = folder / str(i) / "desktop"
    p.write_bytes(f.read_bytes())
    paths.append(p)
answers = subprocess.run([RUST, "themes", *paths], check=True, capture_output=True, text=True).stdout.split("\n")
blocks, block = [], []
for l in answers:
    if not l.startswith("desktop "):
        continue
    if l.count(" ") < 4 and block:
        blocks.append(block)
        block = []
    if l.split(" ")[1] not in ("true", "false") and block:
        blocks.append(block)
        block = []
    block.append(l)
blocks.append(block)
assert len(blocks) == len(paths), (len(blocks), len(paths))


def literal(text):
    out = []
    for c in text:
        if c in '"\\$':
            out.append("\\" + c)
        elif " " <= c <= "~":
            out.append(c)
        else:
            out.append("\\n" if c == "\n" else "\\u{%x}" % ord(c))
    return '"' + "".join(out) + '"'


(BLOOD / "carrel/src/golden_tests.blood").write_text(
    HEAD
    + "// A formula in hex, its display art and its inline art as `carrel.oracle_art`\n// spells them.\nnamespace carrel.math_art\n\n"
    + f"priv const GOLDEN_ART_CASES: u64 = {len(chosen)}\n" + raw("GOLDEN_ART", lines)
)
(BLOOD / "carrel/src/golden_theme_tests.blood").write_text(
    HEAD
    + "namespace carrel.theme\n\n"
    + "/// For each palette, a hash of `carrel.oracle_styles` with color and without.\n"
    + f"priv const GOLDEN_STYLES: [[u64; 2]; {len(order)}] = [\n"
    + "".join(f"    // {n}\n    [{fnv(palettes[n]['false'].encode())}, {fnv(palettes[n]['true'].encode())}],\n" for n in order)
    + "]\n\n/// Desktop files, in the order they are installed, and a hash of what\n/// `carrel.oracle_desktop` says of each.\n"
    + f"priv const GOLDEN_DESKTOPS: [(str, u64); {len(paths)}] = [\n"
    + "".join(f"    ({literal(p.read_bytes().decode())}, {fnv((chr(10).join(b) + chr(10)).encode())}),\n" for p, b in zip(paths, blocks))
    + "]\n"
)
print(len(script), "frame lines,", len(picked), "inputs,", len(chosen), "formulas,", len(paths), "desktop files")
