"""Writes scripts for the `app` mode: scripts.py WORK SEED COUNT [DOCS.arc ...].
With FRAMES set, scripts in which every step is drawn, in more sizes and
palettes, into frameSEED.arc.

A script (see blood/carrel/src/oracle_app_tests.blood) is a folder of documents
and what someone does with them. Documents are made up, and taken from the
archives named. Everything comes from SEED.
"""
import os
import random
import struct
import sys
from pathlib import Path

WORK, SEED, COUNT = Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
R = random.Random(SEED)
FRAMES = "FRAMES" in os.environ
WORDS = "river carrel lamp stone the a of and reading desk quiet window paper extraordinarily light 日本語 naïve cafe\u0301 👩‍👩‍👧 hyphenation internationalization x^2^ H~2~O".split()
# What a painter has to look at twice: an emoji by its selector, tag characters,
# annotation controls, bidi, a tab, an escape.
ODD = ["❤\ufe0f", "⚙\ufe0f gear", "🏴\U000e0067\U000e0062\U000e007f", "x\U000e0061\U000e0062y", "a\ufff9b\ufffac\ufffb", "\u202eabc\u202c", "שלום", "\t", "\x1b[31m", "文"]
if FRAMES: WORDS += ODD
NAMES = ["a.md", "b.md", "notes.md", "sub/c.md", "sub/Deep Note.md", "log.txt", "PLAN.md"]
MERMAID = "```mermaid\ngraph TD\n  A-->B\n  B-->C\n```\n"


def read(path):
    data, i, out = Path(path).read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n].decode())
        i += 8 + n
    return out


TAKEN = [d for p in sys.argv[4:] for d in read(p)]
LONG = [d for d in TAKEN if 6000 <= len(d) < 80000]
TAKEN = [d for d in TAKEN if len(d) < 6000]


def words(n):
    return " ".join(R.choice(WORDS) for _ in range(n))


def link():
    n = R.choice(NAMES)
    return R.choice([
        f"[{words(1)}]({n})", f"[{words(2)}]({n}#part-{R.randint(1, 4)})", f"[x]({n}#L{R.randint(1, 30)})", "[gone](missing.md)",
        "[up](../../etc/hosts)", "[web](https://example.com/a?b=c)", "https://example.com/bare", f"[[{n.split('/')[-1][:-3]}]]",
        f"[[{n.split('/')[-1][:-3]}#Part {R.randint(1, 4)}]]", "[[Nowhere]]", f"[here](#part-{R.randint(1, 5)})", f"[[#Part {R.randint(1, 5)}]]",
        "[out](../home/notes/)", "[mail](mailto:a@b.c)", "[enc](sub/Deep%20Note.md)", "[line](#L7)", "[none]()", "<b.md>",
    ])


# Some scripts keep to one thing, so that its corners come up: the kinds of
# block they are made of, and what is done there.
FOCUS = {
    "": (range(17), []),
    "tables": ((0, 4, 10, 10, 10), [["k 0 116"], ["table 3 1"], ["table 6 3"], ["k 0 right"], ["k 0 left"], ["k 0 110"], ["k 0 78"], ["find"], ["resize"]]),
    "folds": ((0, 1, 2, 4, 7, 11, 15), [["k 0 122", "k 0 97"], ["k 0 122", "k 0 77"], ["k 0 122", "k 0 82"], ["k 0 110"], ["k 1 backtab"], ["k 0 tab"], ["k 0 enter"], ["find"], ["foldat"]]),
    "notes": ((4, 7, 11, 11, 11), [["k 0 tab"], ["k 0 enter"], ["footjump"], ["peekscroll 1"], ["peekscroll 4"], ["resize"], ["k 0 esc"], ["k 0 106"], ["k 2 100"]]),
    "tags": ((0, 4, 16, 16, 16), [["tagopen"], ["tagopen"], ["k 2 111"], ["k 0 122", "k 0 97"], ["k 0 35", "T"]]),
    "reloads": ((0, 4, 5, 6, 7, 9), [["write"], ["write"], ["write"], ["write"], ["k 0 109"], ["k 2 100"], ["k 0 39"], ["scroll"]]),
    "links": ((0, 4, 7, 7, 13), [["k 0 tab"], ["k 0 enter"], ["k 2 111"], ["k 0 127"], ["linkopen"], ["k 0 76"], ["k 0 100"], ["backto 0"], ["k 0 backspace"]]),
    "pictures": ((4, 12, 12, 13, 13), [["I 0"], ["I 0"], ["D"], ["D"], ["refuse"], ["imgopen"], ["imgopen"], ["k 0 105"], ["k 0 enter", "I 1"], ["k 0 right"], ["k 0 114"], ["resize"], ["k 0 106"], ["k 2 100"], ["find"], ["k 0 esc"]]),
}
focus = ""


def block(k):
    c = R.choice(FOCUS[focus][0])
    if c < 4: return "#" * R.randint(1, 4) + f" Part {k}" + R.choice(["", " " + words(2)]) + "\n"
    if c < 7: return words(R.randint(3, 60)) + "\n"
    if c == 7: return f"{words(4)} {link()} {words(3)} {link()}.\n"
    if c == 8: return "```rust\nfn main() {\n" + "    let x = 1; // long comment here\n" * R.randint(0, 9) + "}\n```\n"
    if c == 9: return "\n".join(f"- [{R.choice(' x')}] {words(3)}" for _ in range(R.randint(1, 5))) + "\n"
    if c == 10:
        w = R.randint(2, 9)
        return "| " + " | ".join(words(1) for _ in range(w)) + " |\n" + "|---" * w + "|\n" + "".join("| " + " | ".join(words(R.randint(1, 4)) for _ in range(w)) + " |\n" for _ in range(R.randint(1, 5)))
    if c == 11: return f"{words(5)}[^n{R.randint(1, 3)}] {words(3)}[^gone]\n"
    if c == 12: return R.choice([MERMAID, "$$\n\\frac{a}{b} + \\sum_{i=0}^n x_i\n$$\n", "$x^2$ inline\n"])
    if c == 13: return R.choice(["![a picture](pic.png)\n", "![out](../secret.png)\n", "![web](https://e.com/x.png)\n", "![b](sub/pic2.png)\n"])
    if c == 14: return f"> {words(12)}\n>\n> {words(5)}\n"
    if c == 15: return f"<details><summary>{words(2)}</summary>\n\n{words(20)}\n\n</details>\n"
    return f"{words(4)} #tag{R.randint(1, 3)} {words(2)} #deep/er\n"


def made(n):
    head = R.choice(["", "", "---\ntitle: A title\ntags: [one, Two, deep/er]\n---\n\n"])
    body = [block(R.randint(1, 5)) for _ in range(n)]
    body += [f"[^n{i}]: {words(R.randint(2, 150))}\n" for i in range(1, 4) if R.random() < 0.6]
    return head + "\n".join(body)


def doc():
    c = R.random()
    if LONG and c < 0.02: return R.choice(LONG)
    if TAKEN and c < 0.35: return R.choice(TAKEN)
    if c < 0.4: return ""
    return made(R.choice([1, 3, 8, 20, 40]))


def edited(d):
    lines = d.split("\n")
    for _ in range(R.randint(1, 4)):
        i = R.randrange(len(lines) + 1)
        c = R.randrange(5)
        if c == 0: lines[i:i] = [words(5), ""]
        elif c == 1: del lines[i : i + R.randint(1, 4)]
        elif c == 2 and i < len(lines): lines[i] = lines[i].replace("[ ]", "[x]") + " new"
        elif c == 3: lines[i:i] = ["", block(R.randint(1, 6)), ""]
        elif i < len(lines): lines = lines[i:] + lines[:i]
    return "\n".join(lines)


def ch(c, mods=0):
    return f"k {mods} {ord(c)}"


READ = "jjjkkduG gg ]][[ zazMzR yYv/nN?ot Hhm'M rRTBAFLlfwiIqs,.;+-=%xcCEeDpPQSVWXbKJ\\|{}()<>*#&~!@$^123 9 `UOZ"
NAMED = ["enter"] * 3 + ["esc"] * 3 + ["tab", "backtab", "backspace", "delete", "left", "right", "up", "down", "home", "end", "pgup", "pgdn", "f1"]


def typed(s):
    return [ch(c) for c in s]


def size():
    """Any size, small ones often: that is where things meet."""
    c = R.random()
    if c < 0.15: return R.randint(1, 14), R.randint(1, 12)
    if c < 0.3: return R.randint(10, 60), R.randint(3, 14)
    return R.randint(20, 160), R.randint(6, 50)


# What opens each pane.
PANES = [
    typed("?"), typed("o"), typed("L"), typed("L") + ["B"], typed("l"), ["k 0 109", "scrollto 9", "k 0 109", "k 0 34"], typed('"'), typed("m") + ["scrollto 9"] + typed('m"'), typed(","),
    typed("A"), ["hlat 40", "k 0 65"], typed("e"), ["noteat 30"], typed("I"), ["I 0", "k 0 105"], ["footat 3 3 1"], ["footat 30 12 1"],
    ["menuat 5 3"], ["menuall 9 9"], typed("d"), typed("/") + typed("a"), typed("/") + typed("li") + ["G"], typed("s"), typed("#") + ["T"],
]


def pane(cols, rows):
    """A pane, and some of what is done in one."""
    out = list(R.choice(PANES))
    for _ in range(R.randint(1, 6)):
        out += R.choice([
            ["k 0 down"], ["k 0 up"], ["k 0 down"] * 5, ["k 0 pgdn"], ["k 0 end"], ["k 0 home"], ["k 0 left"], ["k 0 right"], ["k 0 backspace"],
            typed(R.choice(["a", "part", "zz", "日", " ", "://a long filter of many words"])), ["z %d %d" % size()], ["z %d %d" % size()],
            [f"hover {R.randrange(cols + 1)} {R.randrange(rows + 1)}"], ["k 0 enter"], ["k 0 tab"], ["k 2 106"], ["k 2 107"],
        ])
    return out


def step(cols, rows):
    """One thing someone does; several lines when it takes several."""
    if FRAMES and R.random() < 0.3:
        c = R.random()
        if c < 0.2: return ["z %d %d" % size()]
        if c < 0.24: return ["f %d %d" % size()]
        if c < 0.3: return [f"paint {R.randrange(17)} {int(R.random() < 0.2)}"]
        if c < 0.5: return [f"hover {R.randrange(cols + 1)} {R.randrange(rows + 1)}"]
        if c < 0.6: return ["I 0"] + [f"imgopen {R.randrange(40)}"]
        if c < 0.7: return [f"hlat {R.randrange(3000)}", f"select {R.randrange(3000)}"]
        if c < 0.75: return typed("T")
        return pane(cols, rows)
    if focus and R.random() < 0.6:
        s = R.choice(FOCUS[focus][1])
        if s == ["find"]: return typed("/") + typed(R.choice(WORDS[:19])[: R.randint(1, 9)]) + ["k 0 enter"]
        if s == ["resize"]: return [f"z {R.randint(20, 100)} {R.randint(4, 40)}"]
        if s[0] in ("foldat", "footjump"): return [f"{s[0]} {R.randrange(900)}"]
        if s == ["tagopen"]: return [f"tagopen {R.randrange(3000)}", "T"]
        if s == ["write"]: return [f"w 0 {R.randrange(9)}", "r"]
        if s == ["scroll"]: return [f"scrollto {R.randrange(120)}"]
        if s == ["refuse"]: return [f"refuse {R.randrange(12)} {R.randrange(2)}"]
        if s == ["imgopen"]: return [f"imgopen {R.randrange(12)}"]
        if s == ["linkopen"]: return [f"linkopen {R.randrange(8)}"]
        return s
    c = R.random()
    xy = lambda: f"{R.randrange(cols + 2)} {R.randrange(rows + 2)}"
    n = lambda k: R.randrange(k)
    if c < 0.40: return [ch(R.choice(READ))]
    if c < 0.52: return [f"k {R.choice([0, 0, 0, 0, 1, 2])} {R.choice(NAMED)}"]
    if c < 0.56: return [ch(R.choice("abcdefhijknopruvwy"), 2)]
    if c < 0.59: return typed("/") + typed(R.choice(["the", "a", "part", "river stone", "zzz", "日本"])) + [f"k 0 {R.choice(['enter', 'esc', 'up', 'enter'])}"]
    if c < 0.62: return [f"z {R.choice([20, 40, 60, 80, 100, 130, 200])} {R.choice([4, 8, 11, 12, 16, 24, 40, 60])}"]
    if c < 0.65: return ["w 0 " + str(n(9)), "r"]
    if c < 0.651: return [R.choice([f"broke {n(2)}", f"gone {n(5)}", "A"])]
    if c < 0.655: return ["w 0 " + str(n(9)), "r", "w 0 " + str(n(9)), "r"]
    if c < 0.67: return [f"p {n(9)}"]
    if c < 0.68: return [f"P {n(9)}"] * R.randint(1, 3)
    if c < 0.683: return [f"E {n(3)}"]
    if c < 0.69: return ["I 0"] + (["k 0 105", "k 0 enter", "I 1"] if R.random() < 0.5 else [])
    if c < 0.697: return ["D"]
    if c < 0.705: return [ch("#"), "T"]
    if c < 0.71: return ["T"]
    if c < 0.715: return ["B"]
    if c < 0.725: return ["G"]
    if c < 0.73: return [f"S {n(2)} {n(6)} {n(3)}"]
    if c < 0.77: return [f"g {xy()}"]
    if c < 0.79: return [f"d {xy()} {xy()} {int(R.random() < 0.3)}"]
    if c < 0.80: return [R.choice(["word", "blockat"]) + f" {xy()}"]
    if c < 0.83: return [f"menuat {xy()}"] + ([f"menupick {n(14)}"] if R.random() < 0.7 else [])
    if c < 0.84: return [f"menuall {xy()}"] + ([f"menupick {n(16)}"] if R.random() < 0.7 else [])
    if c < 0.86: return [f"footat {xy()} 1"]
    if c < 0.87: return [f"dragscroll {xy()}"]
    if c < 0.88: return [f"hover {xy()}"]
    if c < 0.885: return [f"goto {n(5)}"]
    b = n(3000)
    if c < 0.89: return typed("d")
    if c < 0.91: return [f"linkopen {n(8)}"]
    return [R.choice([
        f"anchor {b} {b + n(9)}", f"drag {b} {b + n(300)}", "release", f"select {b}", f"foldat {b}", f"footjump {b}", f"yankat {n(50)}",
        f"copyref {b}", f"copysec {b}", f"hlat {b}", f"noteat {b}", f"crumbjump {n(80)}", f"outlineto {n(50)}", f"outlineat {n(12)}", f"backto {n(4)}",
        f"menupick {n(16)}", f"menuhover {n(16)}", "paneclose", f"measure {R.choice([-1, 1])}", f"setpick {n(9)}", f"helprun {n(75)}", f"scrollto {n(300)}",
        f"gotorow {n(300)}", f"imgopen {n(40)}", f"imgallow {n(40)}", f"tagopen {b}", "tick", "tick", f"homeselect {n(9)}", f"homecrumb {n(6)}",
        f"homeresume {n(4)}", f"picksel {n(9)}", f"backlinkat {n(6)}", f"forwardat {n(9)}", f"markat {n(4)}", f"notesel {n(4)}", f"sibling {n(5)} {n(3)}",
        "siblingopen", f"table {n(30)} {R.choice([-1, 1, 3])}", f"table 0 1", f"searchopen {n(2)}", "accept", f"peekscroll {R.choice([-3, 1, 4])}",
        f"menu {b} {xy()}",
    ])]


def script():
    global focus
    focus = R.choice([""] * 6 + [f for f in FOCUS if f])
    names = R.sample(NAMES, R.randint(1, 5))
    docs = [doc() for _ in names]
    cols, rows = R.choice([(80, 24), (80, 24), (100, 30), (120, 40), (40, 10), (150, 50), (24, 6)])
    if FRAMES and R.random() < 0.6: cols, rows = size()
    opts = [int(R.random() < p) for p in (0.85, 0.85, 0.2, 0.8)] + [R.choice([90, 90, 60, 0, 40])] + [int(R.random() < p) for p in (0.2, 0.2)]
    out = [f"size {cols} {rows}", "opts " + " ".join(map(str, opts)), "open " + R.choice(["home", "home", "pipe", names[0], names[0], names[0], names[0]])]
    if FRAMES: out.append(f"look {R.randrange(17)} {int(R.random() < 0.15)} {int(R.random() < 0.3)}")
    if FRAMES: out += ["pic pic.png", "pic sub/pic2.png", "pic ../secret.png"]
    for name, d in zip(names, docs): out += [f"file {len(d.encode())} {name}", d]
    bodies = [edited(docs[0]) for _ in range(4)] + [words(4), made(6), names[-1], "line one\nline two\n", "/etc"]
    for d in bodies: out += [f"body {len(d.encode())}", d]
    if out[2] == "open pipe": out += [f"P {R.randrange(6)}"]
    n = R.choice([5, 15, 30, 60])
    while n > 0:
        s = step(cols, rows)
        # What types takes every key that follows: out of it, mostly.
        if R.random() < 0.3: s = ["k 0 esc"] * R.randint(1, 2) + s
        out += s
        n -= len(s)
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    with open(WORK / f"{'frame' if FRAMES else 'app'}{SEED}.arc", "wb") as f:
        for _ in range(COUNT):
            b = script().encode("utf8", "replace")
            f.write(struct.pack("<II", len(b), 0) + b)
