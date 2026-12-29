#!/usr/bin/env python3
"""Writes src/pages.blood from the Rust: the help text, the built-in document
and the version.

    python3 -I blood/carrel/tools/gen_pages.py [--check]
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
REPO = HERE.parent.parent
OUT = HERE / "src/pages.blood"

usage = (REPO / "crates/carrel/src/main.rs").read_text()
usage = usage.split('const USAGE: &str = "\\\n', 1)[1].split('";\n', 1)[0].replace('\\"', '"')
assert "\\" not in usage
welcome = (REPO / "crates/carrel/src/welcome.md").read_text()
version = re.search(r'^version = "(.*)"', (REPO / "Cargo.toml").read_text(), re.M)[1]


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
