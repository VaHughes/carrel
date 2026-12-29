#!/usr/bin/env python3
"""Writes the page script, the style sheets and the icons into src/data.blood.

    python3 -I blood/carrel_gtk/tools/gen_data.py [--check]

They are the Rust desktop reader's own files, so that both readers look and
behave alike; Blood has no way to embed a file.
"""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
GTK = HERE.parents[2] / "frontends" / "carrel-gtk"
OUT = HERE.parent / "src" / "data.blood"


def text(path):
    s = path.read_text(encoding="utf-8")
    for a, b in (("\\", "\\\\"), ('"', '\\"'), ("$", "\\$"), ("\n", "\\n"), ("\t", "\\t")):
        s = s.replace(a, b)
    return f'"{s}"'


def main():
    icons = sorted((GTK / "icons").glob("*.svg"))
    out = [
        "/// The page script, the style sheets and the icons of the desktop reader.",
        "/// Written by tools/gen_data.py: do not edit.",
        "namespace carrel_gtk",
        "",
        f"pub const CONTROLLER: str = {text(GTK / 'src' / 'controller.js')}",
        f"pub const PAGE_STYLE: str = {text(GTK / 'src' / 'reader.css')}",
        f"pub const WINDOW_STYLE: str = {text(GTK / 'src' / 'window.css')}",
        "",
        "/// File name and SVG.",
        f"pub const ICONS: [(str, str); {len(icons)}] = [",
        *(f'    ("{p.name}", {text(p)}),' for p in icons),
        "]",
        "",
    ]
    made = "\n".join(out)
    if "--check" in sys.argv[1:]:
        sys.exit(0 if OUT.exists() and OUT.read_text(encoding="utf-8") == made else "data.blood is out of date")
    OUT.write_text(made, encoding="utf-8")


main()
