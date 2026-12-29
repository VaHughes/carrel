#!/usr/bin/env python3
"""Writes src/palettes.blood from palettes.toml.

    python3 -I blood/carrel/tools/gen_palettes.py [--check]
"""
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "src/palettes.blood"
FIELDS = (
    "bg fg heading_hi heading_lo code_fg code_bg link dim status_fg status_bg match_bg cur_fg cur_bg sel "
    "lsel_fg lsel_bg wordmark kw string comment number func ty punct ins del"
).split()

palettes = tomllib.loads((HERE / "palettes.toml").read_text())["palette"]
names, aliases, rows = [], [], []
for p in palettes:
    name = p["name"]
    # `bg` and `fg` may be left out, and nothing else.
    assert set(p) - {"name", "alias", "bg", "fg"} == set(FIELDS) - {"bg", "fg"}, name
    names.append(f'"{name}"')
    aliases.append(f'"{p.get("alias", "")}"')
    cells = []
    for f in FIELDS:
        value = f"c(0x{p[f]:06X})" if f in p else ".None"
        if f in ("bg", "fg") and f in p:
            value = f".Some({value})"
        cells.append(f"{f}: {value}")
    lines, line = [], "       "
    for cell in cells:
        if len(line) + len(cell) + 2 > 110:
            lines.append(line)
            line = "       "
        line += f" {cell},"
    rows.append(f"    // {name}\n    Palette {{\n" + "\n".join(lines + [line]) + "\n    },\n")


def strings(name, values, doc):
    body = "\n".join("    " + ", ".join(values[i : i + 6]) + "," for i in range(0, len(values), 6))
    return f"/// {doc}\npriv const {name}: [str; {len(values)}] = [\n{body}\n]\n\n"


text = (
    "// Written by blood/carrel/tools/gen_palettes.py from palettes.toml;\n"
    "// do not edit by hand.\n"
    "//\n"
    "// Catppuccin, Gruvbox, Tokyo Night, Nord, Dracula, Solarized, Everforest,\n"
    "// Rosé Pine, Kanagawa, Synthwave '84 and Oceanic Next are MIT-licensed palettes,\n"
    "// taken from each project's own definition, with thanks.\n"
    "namespace carrel.theme\n\n"
    + strings("NAMES", names, "`terminal` is first, and the default.")
    + strings("ALIASES", aliases, "Another name for the same palette, or nothing.")
    + f"priv const PALETTES: [Palette; {len(rows)}] = [\n" + "".join(rows) + "]\n"
)
if "--check" in sys.argv:
    sys.exit(OUT.read_text() != text and f"{OUT} is not what this script writes")
OUT.write_text(text)
print(len(rows), "palettes of", len(FIELDS), "colors")
