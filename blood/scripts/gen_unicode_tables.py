#!/usr/bin/env python3
"""Writes the Unicode tables of the Blood port from the Rust crates' own.

    python3 -I blood/scripts/gen_unicode_tables.py REGISTRY [--check]

REGISTRY is the folder cargo unpacks crates.io sources into, for example
~/.cargo/registry/src/index.crates.io-*. The versions below are the ones
Cargo.lock pins, and the point: the tables are the crates', not a newer
Unicode's, so a line breaks and measures the same in both builds. With
--check nothing is written, and the exit status says whether the committed
files are what this script would write.
"""

import re
import sys
from pathlib import Path

LINEBREAK = "unicode-linebreak-0.1.5"
WIDTH = "unicode-width-0.2.2"
SEGMENTATION = "unicode-segmentation-1.13.3"

LIMIT = 0x110000
OUT = Path(__file__).resolve().parent.parent / "core" / "src"
SELF = "blood/scripts/gen_unicode_tables.py"


def ints(text):
    return [int(n, 0) for n in re.findall(r"\b(?:0x[0-9A-Fa-f]+|\d+)\b", text)]


def body(source, name):
    """The initializer of the `static` or `const` called `name`."""
    at = re.search(r"\b(?:static|const) " + re.escape(name) + r": [^=]*= ", source)
    if not at:
        sys.exit(f"no table {name}")
    end = source.index(";\n", at.end())
    return source[at.end() : end]


def without_cjk(text):
    """Drops the sub-tables compiled only with the `cjk` feature, which is off."""
    return re.sub(r'#\[cfg\(feature = "cjk"\)\]\s*\[.*?\],', "", text, flags=re.S)


def chars(text):
    return [int(h, 16) for h in re.findall(r"\\u\{([0-9A-Fa-f]+)\}", text)]


def matches_arm(source, signature):
    """The code points of a one-line `matches!(c, 'a' | 'b'..='c')`."""
    at = source.index(signature)
    text = source[source.index("matches!(", at) : source.index(")\n", at)]
    out = set()
    for lo, hi in re.findall(r"'\\u\{(\w+)\}'(?:\.\.='\\u\{(\w+)\}')?", text):
        out.update(range(int(lo, 16), int(hi or lo, 16) + 1))
    return out


def emit_array(name, kind, values, doc):
    lines = [f"/// {line}" for line in doc] + [f"priv const {name}: [{kind}; {len(values)}] = ["]
    row = "   "
    for v in values:
        item = f" {v},"
        if len(row) + len(item) > 100:
            lines.append(row)
            row = "   "
        row += item
    return "\n".join(lines + [row, "]"]) + "\n"


def trie(prefix, values, what):
    """Three stages: 4096 code points, then 64, then one. A byte a leaf."""

    def stage(cells, size):
        seen, index, flat = {}, [], []
        for at in range(0, len(cells), size):
            block = tuple(cells[at : at + size])
            if block not in seen:
                seen[block] = len(seen)
                flat.extend(block)
            index.append(seen[block])
        return index, flat

    mid, leaf = stage(values, 64)
    root, mid = stage(mid, 64)
    assert max(values) < 256 and max(root) < 256
    return "\n".join(
        [
            emit_array(f"{prefix}_ROOT", "u8", root, [f"{what}: which run of {prefix}_MID holds each 4096 code points."]),
            emit_array(f"{prefix}_MID", "u8" if max(mid) < 256 else "u16", mid, [f"Which run of {prefix}_LEAF holds each 64."]),
            emit_array(f"{prefix}_LEAF", "u8", leaf, [f"{what}, by code point."]),
        ]
    )


def head(namespace, crate, license, unicode):
    return (
        f"// Written by {SELF} from {crate}; do not edit by hand.\n"
        f"// Unicode {unicode}. {license}; the notices are in\n"
        "// blood/notices/unicode-crates.txt.\n"
        f"namespace {namespace}\n\n"
    )


def linebreak(registry):
    crate = registry / LINEBREAK / "src"
    source = (crate / "tables.rs").read_text()
    shared = (crate / "shared.rs").read_text()
    order = re.findall(r"^    ([A-Z]\w+),$", shared[shared.index("pub enum BreakClass") :], re.M)
    aliases = dict(
        (short, long) for long, short in re.findall(r"(\w+) as (\w+)", shared[shared.index("use BreakClass::{") :])
    )
    number = {short: order.index(long) for short, long in aliases.items()}
    index = ints(body(source, "BREAK_PROP_TRIE_INDEX"))
    data = [number[c] for c in re.findall(r"\w+", body(source, "BREAK_PROP_TRIE_DATA"))]
    high = ints(body(source, "BREAK_PROP_TRIE_HIGH_START"))[0]
    pairs = ints(body(source, "PAIR_TABLE"))
    assert len(data) == 12996 and len(index) == 2844 and len(pairs) == 53 * 44

    def prop(cp):
        if cp < 0x10000:
            at = index[cp >> 6] + (cp & 63)
        elif cp < high:
            i2 = index[(cp >> 14) + 1024 - 4] + ((cp >> 9) & 31)
            at = index[index[i2] + ((cp >> 4) & 31)] + (cp & 15)
        else:
            return number["XX"]
        return data[at]

    return (
        head("carrel_core.linebreak", LINEBREAK, "Apache-2.0", "15.0.0")
        + f"priv const ZWJ: u8 = {number['ZWJ']}\n"
        + "/// The end of the text, as a class; and its start, as a state.\n"
        + "priv const EOT: u8 = 43\npriv const SOT: u64 = 44\n"
        + "/// Classes in a row of PAIRS.\npriv const COLUMNS: u64 = 44\n\n"
        + trie("CLASS", [prop(cp) for cp in range(LIMIT)], "Line break classes")
        + "\n"
        + emit_array("PAIRS", "u8", pairs, ["The next state for (state, class), with 0x80 for a break before the", "class and 0x40 for one that must be taken."])
    )


def grapheme(registry):
    source = (registry / SEGMENTATION / "src" / "tables.rs").read_text()
    module = source[source.index("pub mod grapheme {") : source.index("pub mod word {")]
    names = re.findall(r"GC_\w+", module[module.index("pub enum") : module.index("}", module.index("pub enum"))])
    assert len(names) == 16
    values = [names.index("GC_Any")] * LIMIT
    table = body(module, "grapheme_cat_table")
    rows = re.findall(r"'\\u\{(\w+)\}',\s*'\\u\{(\w+)\}',\s*(GC_\w+)", table)
    assert len(rows) == table.count("GC_")
    for lo, hi, name in rows:
        for cp in range(int(lo, 16), int(hi, 16) + 1):
            values[cp] = names.index(name)
    # `grapheme_category` answers for ASCII from code, not from the table.
    for cp in range(0x7F):
        values[cp] = names.index("GC_Any" if cp >= 0x20 else {10: "GC_LF", 13: "GC_CR"}.get(cp, "GC_Control"))
    joins = {names.index(n) for n in ("GC_Extend", "GC_ZWJ", "GC_SpacingMark")}

    def spread(name):
        ends = chars(body(source, name))
        return {cp for lo, hi in zip(ends[::2], ends[1::2]) for cp in range(lo, hi + 1)}

    for cp in matches_arm(source, "pub fn is_incb_linker"):
        assert values[cp] in joins
        values[cp] |= 0x10
    for cp in spread("InCB_Extend_table"):
        # What lets a cluster be read forward: nothing the crate looks back
        # over for GB9c is ever the start of a cluster of its own.
        assert values[cp] & 0x0F in joins
        values[cp] |= 0x20
    for cp in spread("Alphabetic_table"):
        values[cp] |= 0x40
    consts = "".join(f"priv const {n}: u8 = {i}\n" for i, n in enumerate(n.upper() for n in names))
    return (
        head("carrel_core.grapheme", SEGMENTATION, "MIT OR Apache-2.0", "17.0.0")
        + consts
        + "\n/// Flags beside the category, which is the low four bits.\n"
        + "priv const INCB_LINKER: u8 = 0x10\npriv const INCB_EXTEND: u8 = 0x20\npriv const ALPHABETIC: u8 = 0x40\n\n"
        + trie("PROPS", values, "Grapheme break categories and flags")
    )


def width(registry):
    source = (registry / WIDTH / "src" / "tables.rs").read_text()
    source = source[: source.index("#[cfg(test)]\nmod tests")]
    root = ints(body(source, "WIDTH_ROOT"))
    mid = ints(without_cjk(body(source, "WIDTH_MIDDLE")))
    leaves = ints(without_cjk(body(source, "WIDTH_LEAVES")))
    for name, table, size in (("WIDTH_MIDDLE", mid, 64), ("WIDTH_LEAVES", leaves, 32)):
        length = re.search(r'#\[cfg\(not\(feature = "cjk"\)\)\]\s*const ' + name + r"_LEN: usize = (\d+);", source)
        assert len(table) == size * int(length[1]), name
    assert len(root) == 256
    values = []
    for cp in range(LIMIT):
        leaf = mid[root[cp >> 13] * 64 + (cp >> 7 & 63)]
        values.append(leaves[leaf * 32 + (cp >> 2 & 31)] >> (2 * (cp & 3)) & 3)

    starts = ints(body(source, "EMOJI_PRESENTATION_LEAVES"))
    assert len(starts) == 7 * 128
    for leaf, top in enumerate((0x0, 0x8, 0x9, 0xA, 0xC, 0x7C, 0x7D)):
        for low in range(1024):
            if starts[leaf * 128 + (low >> 3)] >> (low & 7) & 1:
                values[(top << 10) + low] |= 0x04
    for name, bit, function in (
        ("TEXT_PRESENTATION_LEAF", 0x08, "pub fn starts_non_ideographic_text_presentation_seq"),
        ("EMOJI_MODIFIER_LEAF", 0x10, "pub fn is_emoji_modifier_base"),
    ):
        at = source.index(function)
        arms = re.findall(r"0x(\w+) => &(" + name + r"_\d+),", source[at : source.index("return false", at)])
        assert len(arms) == len(re.findall(r"static " + name + r"_\d+:", source))
        for top, leaf in arms:
            ends = ints(body(source, leaf))
            for lo, hi in zip(ends[::2], ends[1::2]):
                for cp in range(lo, hi + 1):
                    values[(int(top, 16) << 8) + cp] |= bit
    raw = ints(body(source, "NON_TRANSPARENT_ZERO_WIDTHS"))
    points = [a | b << 8 | c << 16 for a, b, c in zip(raw[::3], raw[1::3], raw[2::3])]
    assert len(points) == 142
    for lo, hi in zip(points[::2], points[1::2]):
        for cp in range(lo, hi + 1):
            values[cp] |= 0x20
    for cp in matches_arm(source, "fn is_ligature_transparent(c: char)"):
        values[cp] |= 0x40
    return (
        head("carrel_core.width", WIDTH, "MIT OR Apache-2.0", "17.0.0")
        + "/// Flags beside the width, which is the low two bits: 3 is a character whose\n"
        + "/// width depends on what follows it.\n"
        + "priv const STARTS_EMOJI: u8 = 0x04\npriv const STARTS_TEXT: u8 = 0x08\n"
        + "priv const MODIFIER_BASE: u8 = 0x10\n"
        + "/// Meant only for characters of no width.\npriv const NOT_TRANSPARENT: u8 = 0x20\n"
        + "priv const LIGATURE_TRANSPARENT: u8 = 0x40\n\n"
        + trie("PROPS", values, "Widths and flags")
    )


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    if len(args) != 1:
        sys.exit(__doc__)
    registry = Path(args[0])
    stale = False
    for name, make in (("linebreak", linebreak), ("grapheme", grapheme), ("width", width)):
        path = OUT / f"{name}_tables.blood"
        text = make(registry)
        if "--check" in sys.argv:
            if not path.exists() or path.read_text() != text:
                print(f"{path} is not what this script writes")
                stale = True
        else:
            path.write_text(text)
            print(f"{path.name}: {len(text)} bytes")
    sys.exit(1 if stale else 0)


main()
