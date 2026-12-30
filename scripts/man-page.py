#!/usr/bin/env python3
"""What the man page and the README leave out: man-page.py MAN README. Prints a
line for each thing, and `ok ` before what holds. check-packaging.sh runs it.

The help sheet cannot forget a key and the usage text cannot forget an option,
but the man page is written by hand: four keys once went out undocumented. So its
keys are held to the rows of the help sheets, its mouse gestures to the table
below, its FILES to the settings that are read, and SYNOPSIS to the options.
"""
from pathlib import Path
import re
import sys

BLOOD = next(p for p in Path(__file__).resolve().parents if (p / "blood/VERSION").exists()) / "blood"
MAN, README = (Path(p).read_text() for p in sys.argv[1:3])

# Rows of a help sheet that are no key: what the man page says of each.
GESTURES = {
    "2× click": "double-click",
    "click": "Click a file to select it",
    "click copy": "Under every code block: copy that block.",
    "wheel": "Scroll. Three lines a notch",
    "drag": "Select. The selection is copied when the button comes up",
    "double-click": "double-click to open it. The same works in the",
    "right-click": "Open a menu. In the document it is a menu for whatever is under the pointer",
    "menu button": "at the right end of the status row opens the same global menu with a left click",
    "hover": "Whatever the pointer is over lights up",
    "click a section": "a click on a section of the heading bar jumps there too",
    "click a name": "each earlier name goes back to that document",
    "click a [^mark]": "to read its footnote in a small box where the mark is",
    "in a footnote box": "the keys that scroll the page scroll the box instead",
    "click a tag": "opens the tags page at that tag",
    "click a row": "A row of the help sheet that names a key does what it says when clicked",
    "click beside": "A click outside an open pane closes it",
    "click a segment": "each one is a button: click it to go there",
    "how it works": "Carrel writes it and reads no reply",
    "if nothing pastes": "nothing pastes, the terminal dropped it",
}

SIGNS = {"dq": '"', "em": "—", "ua": "↑", "da": "↓", "<-": "←", "->": "→", "aq": "'"}


def plain(s):
    """The text of a line, its escapes undone."""
    s = re.sub(r"\\\[u([0-9A-Fa-f]{4,6})\]", lambda m: chr(int(m[1], 16)), s)
    s = re.sub(r"\\\((..)", lambda m: SIGNS.get(m[1], m[0]), s)
    return s.replace("\\-", "-").replace("\\&", "").replace("\\", "")


def section(start, end):
    parts = MAN.split(start, 1)
    return parts[1].split(end, 1)[0] if len(parts) == 2 else ""


def source(name):
    return (BLOOD / name).read_text()


def told(what, missing, found, least):
    """A list too short to be the real one is no pass."""
    if len(found) < least:
        print(f"{what}: only {len(found)} found in the source. Has its shape changed?")
    elif missing:
        print(f"{what}: nothing on {', '.join(missing)}")
    else:
        print(f"ok {what}, {len(found)}")


# --- keys and gestures ---
named, words = set(), []
for line in MAN.split("\n"):
    m = re.match(r"\.(?:B|BR|I|IR|RB) (.*)", line)
    if m:
        # In `.BR j ", " k` the quotes hold what is between two keys.
        one = plain(re.sub(r'"[ ,/]*"', " ", m[1]))
        if line.startswith(".B"):
            named |= {one.strip(), *re.split(r"[ ,]+", one)}
        words.append(one)
    elif not line.startswith("."):
        words.append(plain(line))
prose = re.sub(r"\s+", " ", " ".join(words))
keymap, used = source("carrel/src/keymap.blood"), set()
for sheet, what in ("READER", "the reader's keys and gestures"), ("HOME", "the file list's keys and gestures"):
    m = re.search(rf"{sheet}_HELP: \[HelpRow; (\d+)\] = \[\n(.*?)\n\]", keymap, re.S)
    rows = re.findall(r'^    (group|row|note)\("((?:[^"\\]|\\.)*)"', m[2], re.M) if m else []
    if not m or len(rows) != int(m[1]):
        print(f"{what}: {len(rows)} rows read from keymap.blood. Has its shape changed?")
        continue
    missing = []
    for kind, row in rows:
        row = row.replace('\\"', '"')
        if kind == "group":
            continue
        if kind == "note" and row in GESTURES:
            used.add(row)
            if GESTURES[row] not in prose:
                missing.append(f"“{row}”")
        # Every key of a row, `Ctrl-N/P` being two.
        else:
            keys = [k for w in row.split() for k in ([w] if len(w) < 2 or not re.fullmatch(r"Ctrl-./.", w) else [w[:-2], "Ctrl-" + w[-1]])]
            missing += [f"“{k}”" for k in keys if k not in named]
    told(what, missing, rows, 20)
for row in sorted(set(GESTURES) - used):
    print(f"“{row}” is in the table of {Path(__file__).name} and in no help sheet")

# --- how it is spelled ---
# troff reads a bare quote as the start of an argument, and shows no key at all;
# and `\\(xx` names two characters, so `\\(u25b8` comes out as "5b8".
wrong = [str(n) for n, l in enumerate(MAN.split("\n"), 1) if re.match(r'\.B "\s*$', l) or re.search(r"\\\(u[0-9A-Fa-f]{3}", l)]
print(f"lines that troff shows wrongly: {', '.join(wrong)}" if wrong else "ok it is spelled as troff reads it")

# --- settings and options ---
config = source("state/src/config.blood")
keys = re.findall(r'^        "([a-z_]+)" => \{', config.split("fn read_line(", 1)[-1].split("\n}\n", 1)[0], re.M)
listed = section("The keys are\n.RS\n", "\n.RE\n")
told("settings in FILES", [k for k in keys if f".TP\n.B {k}\n" not in listed], keys, 12)
told("settings in the README's table", [k for k in keys if f"\n| `{k}` |" not in README], keys, 12)
flags = re.search(r"KNOWN_FLAGS: \[str; \d+\] = \[(.*?)\]", source("carrel/src/command.blood"), re.S)
flags = re.findall(r'"(--[a-z-]+)"', flags[1]) if flags else []
synopsis = section(".SH SYNOPSIS\n", ".SH ").replace("\\-", "-")
told("options in SYNOPSIS", [f for f in flags if not re.search(re.escape(f) + r"(?![a-z-])", synopsis)], flags, 10)
