#!/usr/bin/env python3
"""Writes THIRD-PARTY-NOTICES from the notices each part of blood/ carries.

    python3 -I notices.py [--check]

Whoever ports or embeds something puts its license beside it, as LICENSE*,
NOTICES, notices/*.txt or a font's OFL-*.txt. This finds every one, so a new
one needs no list to be edited; --check says whether the file is current.
"""
from pathlib import Path
import sys

HERE = Path(__file__).resolve()
# blood/release/scripts now, scripts once the Rust is gone.
ROOT = next(p for p in HERE.parents if (p / "blood/VERSION").exists())
BLOOD = ROOT / "blood"
OUT = HERE.parents[1] / "THIRD-PARTY-NOTICES"

HEAD = """\
THIRD-PARTY NOTICES FOR CARREL
==============================

Carrel's own code is under MIT or Apache-2.0, at your choice: LICENSE-MIT and
LICENSE-APACHE. Both of its programs, `carrel` and `carrel-gtk`, also contain
code ported from other projects, data taken from them, and parts of the Blood
standard library. Their notices follow, each under the name of the file in
Carrel's source that holds it. The fonts are in `carrel-gtk` only.

This file is put together by scripts/notices.py. Do not edit it.
"""


def found():
    skip = {"release", "tools"}
    all_files = [
        *BLOOD.glob("*/LICENSE*"), *BLOOD.glob("*/NOTICES*"), *BLOOD.glob("notices/*.txt"),
        *BLOOD.glob("notices/*/*"), *BLOOD.glob("*/assets/fonts/OFL-*.txt"),
    ]
    return sorted({p for p in all_files if p.is_file() and not skip & set(p.relative_to(BLOOD).parts)},
                  key=lambda p: ("fonts" in p.parts, p.relative_to(BLOOD).as_posix()))


def main():
    files = found()
    names = [p.relative_to(ROOT).as_posix() for p in files]
    out = [HEAD, "\nContents\n--------\n\n", *(f"  {n}\n" for n in names)]
    for name, path in zip(names, files):
        out += ["\n\n", "#" * 79, f"\n# {name}\n", "#" * 79, "\n\n", path.read_text().strip("\n"), "\n"]
    text = "".join(out)
    # What must be in it whatever is found: a license whose file was lost.
    for want in ("Google Inc.", "merman contributors", "Knut Sveidqvist", "Charles Edward Gagnon", "Andrew Gallant",
                 "Florian Dehau", "Timon", "Atanas Yankov", "Tristan Hume", "The Rust Project Developers", "Axel Forsman",
                 "UNICODE LICENSE V3", "Pedro J. de Rezende", "Donald E. Knuth", "Copyright (c) 2026 Anomaly",
                 "Rich Felker", "Literata Project Authors", "Figtree Project Authors", "Caprasimo Project Authors"):
        assert want in text, f"no notice names {want}"
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text() != text:
            sys.exit(f"{OUT.relative_to(ROOT)} is stale: run notices.py")
        return
    OUT.write_text(text)
    print(f"{len(files)} notices, {len(text.encode())} bytes")


main()
