#!/usr/bin/env python3
"""Writes src/pages.blood: the help text and the built-in document, from text/,
and the version, from blood/VERSION.

    python3 -I blood/carrel/tools/gen_pages.py [--check]
"""
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
OUT = HERE / "src/pages.blood"

usage = (HERE / "text/usage.txt").read_text()
welcome = (HERE / "text/welcome.md").read_text()
version = (HERE.parent / "VERSION").read_text().strip()


def block(text):
    assert '"""' not in text and text.endswith("\n")
    return '"""\n' + text.replace("\\", "\\\\").replace("$", "$$") + '\n"""'


out = f"""/// Text the program carries whole. Written by tools/gen_pages.py.
namespace carrel.pages

pub const VERSION: str = "{version}"

/// `--help`.
pub const USAGE: str = {block(usage)}

/// The built-in first document: a page about reading, to try reading on.
pub const WELCOME: str = {block(welcome)}
"""
if "--check" in sys.argv:
    sys.exit(0 if OUT.read_text() == out else f"{OUT} is out of date")
OUT.write_text(out)
