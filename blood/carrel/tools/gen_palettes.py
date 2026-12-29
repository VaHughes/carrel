#!/usr/bin/env python3
"""Writes src/palettes.blood from the palettes in the Rust theme.rs.

    python3 -I blood/carrel/tools/gen_palettes.py [--check]
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
RUST = HERE.parent.parent / "crates/carrel/src/theme.rs"
OUT = HERE / "src/palettes.blood"

source = RUST.read_text()
house = {n: h for n, h in re.findall(r"^const (\w+): Color = c\(0x(\w{6})\);", source, re.M)}
struct = source[source.index("pub struct Palette {") :]
struct = struct[: struct.index("\n}")]
fields = [f for f in re.findall(r"^    (?:pub )?(\w+): ", struct, re.M) if f not in ("name", "alias")]
table = source[source.index("pub static PALETTES") :]
table = table[: table.index("\n];")]
blocks = table.split("    Palette {\n")[1:]
assert len(blocks) == source.count("        name: \"")


def color(text):
    hexes = re.findall(r"0x(\w{6})", text)
    if hexes:
        return "c(0x%s)" % hexes[0].upper()
    return "c(0x%s)" % house[re.sub(r"Some\((\w+)\)", r"\1", text.strip())]


names, aliases, rows = [], [], []
for block in blocks:
    got = dict(re.findall(r"^        (\w+): (.*),$", block, re.M))
    assert set(got) == set(fields) | {"name", "alias"}, got["name"]
    names.append(got["name"])
    alias = re.search(r'"[^"]*"', got["alias"])
    aliases.append(alias[0] if alias else '""')
    cells = []
    for f in fields:
        value = got[f]
        if f in ("bg", "fg"):
            value = ".None" if value == "None" else ".Some(%s)" % color(value)
        else:
            value = color(value)
        cells.append(f"{f.rstrip('_')}: {value}")
    lines, line = [], "       "
    for cell in cells:
        if len(line) + len(cell) + 2 > 110:
            lines.append(line)
            line = "       "
        line += f" {cell},"
    rows.append(f"    // {got['name'][1:-1]}\n    Palette {{\n" + "\n".join(lines + [line]) + "\n    },\n")


def strings(name, values, doc):
    body = "\n".join("    " + ", ".join(values[i : i + 6]) + "," for i in range(0, len(values), 6))
    return f"/// {doc}\npriv const {name}: [str; {len(values)}] = [\n{body}\n]\n\n"


text = (
    "// Written by blood/carrel/tools/gen_palettes.py from crates/carrel/src/theme.rs;\n"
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
print(len(rows), "palettes of", len(fields), "colors")
