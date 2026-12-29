"""Formulas for the math art, split on U+001E: gen_math.py OUT REPO SEED COUNT.

All the math in the corpora and in the latex golden files, nests about the
depth limit, rows about the width limit, and COUNT random compositions.
"""
import random
import re
import sys
from pathlib import Path

out, repo, seed, count = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
r = random.Random(seed)
found = []
for f in sorted((repo / "crates/carrel/tests/corpus").glob("*.md")):
    text = f.read_text()
    found += re.findall(r"\$\$(.+?)\$\$", text, re.S)
    found += re.findall(r"(?<!\$)\$([^$\n]+)\$(?!\$)", text)
    found += re.findall(r"^```(?:math|latex|tex)\n(.*?)^```", text, re.S | re.M)
for f in sorted((repo / "blood/latex/src").glob("golden_*_tests.blood")):
    for line in re.search(r'r##"(.*?)"##', f.read_text(), re.S)[1].split("\n"):
        if "\t" in line:
            found.append(re.sub(r"\\(.)", lambda m: {"q": '"', "n": "\n", "t": "\t", "\\": "\\"}[m[1]], line.split("\t")[0]))
corpus = len(set(found))

for n in (1, 2, 3, 12, 29, 30, 31, 32, 33, 61, 62, 63, 64, 65, 66, 70):
    for a, b in ((r"\frac{", "}{y}"), (r"\frac{x}{", "}"), (r"\sqrt{", "}"), (r"\sqrt[", "]{x}"), ("{x+", "}"), ("x^{y+", "}"), (r"\sum_{", "}")):
        found.append(a * n + "x" + b * n)
for n in (4095, 21844, 21845, 21846, 65533, 65534, 65535, 65536, 70000):
    found += ["x" * n, r"\frac{\frac{" + "x" * n + "}{y}}{z}", r"\begin{bmatrix}" + "x" * n + r"\end{bmatrix}", r"\text{" + "é" * (n // 2) + "}"]

ATOMS = ["x", "y", "a+b", "12", "n", "i", "-1", "+", "=", r"\alpha", r"\sum", r"\int", r"\prod", r"\lim", r"\text{if 日本}", r"\ne", r"\quad", "", "(", ")", r"\mathbf{R}", "!", ",", "n+1", r"\overline{ab}", r"\text{⚠️ é}", r"\to"]


def make(d):
    k = r.random()
    if d <= 0 or k < 0.18:
        return r.choice(ATOMS)
    g = lambda: "{" + make(d - 1) + "}"
    if k < 0.38:
        return " ".join(make(d - 1) for _ in range(r.randrange(2, 5)))
    if k < 0.55:
        return r"\frac" + g() + g()
    if k < 0.65:
        return r"\sqrt" + (f"[{r.choice(['3', '4', 'n', 'n+1', '日'])}]" if r.random() < 0.5 else "") + g()
    if k < 0.85:
        base = r.choice(["{" + make(d - 1) + "}", "x", r"\sum", r"\int", r"\lim"])
        return base + ("_" + g() if r.random() < 0.6 else "") + ("^" + g() if r.random() < 0.6 else "")
    env = r.choice(["matrix", "pmatrix", "bmatrix", "Bmatrix", "cases"])
    rows = r" \\ ".join(" & ".join(make(d - 2) for _ in range(r.randrange(1, 4))) for _ in range(r.randrange(1, 5)))
    return rf"\begin{{{env}}}{rows}\end{{{env}}}"


found += [make(r.randrange(1, 6)) for _ in range(count)]
cases = list(dict.fromkeys(f for f in found if "\x1e" not in f and "\r" not in f))
out.write_text("\x1e".join(cases))
print(len(cases), "formulas,", corpus, "of them from the repository")
