#!/usr/bin/env python3
"""Writes the page script, the style sheets and the icons into src/data.blood,
and the fonts with their licenses into src/fonts.blood.

    python3 -I blood/carrel_gtk/tools/gen_data.py [--check]

They stand in assets/; Blood has no way to embed a file. The version is the one
in blood/VERSION.
"""

import base64
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ASSETS = HERE.parent / "assets"
SRC = HERE.parent / "src"


def text(path):
    s = path.read_text(encoding="utf-8")
    for a, b in (("\\", "\\\\"), ('"', '\\"'), ("$", "\\$"), ("\n", "\\n"), ("\t", "\\t")):
        s = s.replace(a, b)
    return f'"{s}"'


def data():
    icons = sorted((ASSETS / "icons").glob("*.svg"))
    out = [
        "/// The page script, the style sheets and the icons of the desktop reader.",
        "/// Written by tools/gen_data.py: do not edit.",
        "namespace carrel_gtk",
        "",
        f"pub const VERSION: str = {text(HERE.parents[1] / 'VERSION').replace(chr(92) + 'n', '')}",
        f"pub const CONTROLLER: str = {text(ASSETS / 'controller.js')}",
        f"pub const PAGE_STYLE: str = {text(ASSETS / 'reader.css')}",
        f"pub const WINDOW_STYLE: str = {text(ASSETS / 'window.css')}",
        "",
        "/// File name and SVG.",
        f"pub const ICONS: [(str, str); {len(icons)}] = [",
        *(f'    ("{p.name}", {text(p)}),' for p in icons),
        "]",
        "",
    ]
    return "\n".join(out)


def fonts():
    files = sorted((ASSETS / "fonts").glob("*.ttf"))
    words = sorted((ASSETS / "fonts").glob("OFL-*.txt"))
    return "\n".join([
        "/// The fonts of the desktop reader, in base64, and the license each is under.",
        "/// Written by tools/gen_data.py: do not edit.",
        "namespace carrel_gtk",
        "",
        f"pub const FONTS: [(str, str); {len(files)}] = [",
        *(f'    ("{p.name}", "{base64.b64encode(p.read_bytes()).decode()}"),' for p in files),
        "]",
        f"pub const FONT_LICENSES: [(str, str); {len(words)}] = [",
        *(f'    ("{p.name}", {text(p)}),' for p in words),
        "]",
        "",
    ])


def main():
    for name, made in (("data.blood", data()), ("fonts.blood", fonts())):
        out = SRC / name
        if "--check" not in sys.argv[1:]:
            out.write_text(made, encoding="utf-8")
        elif not out.exists() or out.read_text(encoding="utf-8") != made:
            sys.exit(f"{name} is out of date")


main()
