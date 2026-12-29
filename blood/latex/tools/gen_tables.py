#!/usr/bin/env python3
"""Write src/tables.blood from the Rust the port follows.

    python3 tools/gen_tables.py PULLDOWN_LATEX_DIR > src/tables.blood

PULLDOWN_LATEX_DIR is the unpacked pulldown-latex 0.8.0 crate; argument_lists.rs
holds the lists of Carrel's own that go with it. Every control word whose arm in
`handle_primitive` is one plain expression becomes a row here; the rest are
written out in src/parser.blood, and this script fails if it meets an arm it
neither tables nor finds in that file.
"""
import pathlib
import re
import sys

crate = pathlib.Path(sys.argv[1])
port = (pathlib.Path(__file__).parent.parent / "src/parser.blood").read_text()
prim = (crate / "src/parser/primitives.rs").read_text()
tables = (crate / "src/parser/tables.rs").read_text()
body = prim[prim.index("fn handle_primitive"):prim.index("fn sized_delim")]
body = re.sub(r"//[^\n]*", "", body)


def point(literal):
    """The code point of a Rust char literal's inside."""
    if m := re.fullmatch(r"\\u\{([0-9a-fA-F]+)\}", literal):
        return int(m[1], 16)
    if literal in ("\\\\", "\\'"):
        return ord(literal[1])
    assert len(literal) == 1, literal
    return ord(literal)


CH = r"'(\\u\{[0-9a-fA-F]+\}|\\.|[^'\\])'"
SHAPES = [
    (rf"ordinary\({CH}\)", "Ordinary"),
    (rf"binary\({CH}\)", "Binary"),
    (rf"relation\({CH}\)", "Relation"),
    (rf"multirelation\({CH}, {CH}\)", "Relation"),
    (rf"E::Content\(C::BinaryOp \{{ content: {CH}, small: \w+,? \}}\)", "Binary"),
    (rf"E::Content\(C::Relation \{{ content: RelationContent::single_char\({CH}\), small: \w+,? \}}\)", "Relation"),
    (rf"self\.large_op\({CH}, true\)", "MovableOp"),
    (rf"self\.large_op\({CH}, false\)", "Op"),
    (rf"return self\.accent\({CH}, \w+\)", "Accent"),
    (rf"return self\.underscript\({CH}\)", "Under"),
    (rf"\{{ self\.state\.script_position = SP::AboveBelow; return self\.accent\({CH}, \w+\); \}}", "AccentLimits"),
    (rf"\{{ self\.state\.script_position = SP::AboveBelow; return self\.underscript\({CH}\); \}}", "UnderLimits"),
    (r"E::Content\(C::Function\(control_sequence\)\)", "Function"),
    (r"\{ self\.state\.allow_script_modifiers = true; self\.state\.script_position = SP::Movable; "
     r"E::Content\(C::Function\(control_sequence\)\) \}", "MovableFunction"),
    (r"self\.font_change\(Font::\w+\)", "StateChange"),
    (r"self\.style_change\(S::\w+\)", "StateChange"),
    (r"return self\.font_group\((?:None|Some\(Font::\w+\))\)", "FontGroup"),
    (r"\{ return self\.font_group\((?:None|Some\(Font::\w+\))\) \}", "FontGroup"),
    (r"return self\.sized_delim\(DelimiterSize::\w+\)", "SizedDelimiter"),
]

# Arms start at twelve spaces and a quote: `"a" | "b" => …`.
rows, by_hand = {}, []
arm = re.compile(r'^            ((?:"(?:[^"\\]|\\.)+"\s*\|?\s*)+)((?:if [^=]*)?)=>', re.M)
# The guard of `"\\" | "cr"` holds an `&&`, not an `=`.
arms = list(arm.finditer(body))
ends = [m.start() for m in arms[1:]] + [len(body)]
for m, end in zip(arms, ends):
    names = [n.replace("\\\\", "\\") for n in re.findall(r'"((?:[^"\\]|\\.)+)"', m[1])]
    expr = " ".join(body[m.end():end].split()).rstrip(",").strip()
    for shape, act in SHAPES:
        if hit := re.fullmatch(shape, expr):
            cps = [point(c) for c in hit.groups()]
            for name in names:
                assert name not in rows, name
                rows[name] = (act, *(cps + [0, 0])[:2])
            break
    else:
        by_hand += names

# The delimiters a control word names.
cmap = tables[tables.index("fn control_sequence_delimiter_map"):tables.index("fn token_to_delim")]
delims = {}
for names, ch in re.findall(rf'((?:"[^"]+"\s*\|?\s*)+)=> \({CH}, DelimiterType::\w+\)', cmap):
    for name in re.findall(r'"([^"]+)"', names):
        delims[name] = point(ch)
for name, cp in delims.items():
    # `handle_primitive` tries its own arms first.
    if name not in rows and name not in by_hand:
        rows[name] = ("Fence", cp, 0)

missing = [n for n in by_hand if '"' + n.replace("\\", "\\\\") + '"' not in port]
if missing:
    sys.exit(f"neither tabled nor ported by hand: {missing}")


def blood(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def key(s):
    return s.encode()


out = []


def names(title, const, items):
    items = sorted(set(items), key=key)
    out.append(f"/// {title}")
    out.append(f"priv const {const}: [str; {len(items)}] = [")
    line = "   "
    for item in items:
        if len(line) + len(item) > 110:
            out.append(line)
            line = "   "
        line += f" {blood(item)},"
    out.append(line)
    out.append("]\n")


def ranges(title, const, source):
    cps = set()
    for lo, hi in re.findall(rf"{CH}(?:\.\.={CH})?", source):
        cps |= set(range(point(lo), point(hi or lo) + 1))
    runs = []
    for cp in sorted(cps):
        if runs and runs[-1][1] == cp - 1:
            runs[-1][1] = cp
        else:
            runs.append([cp, cp])
    out.append(f"/// {title}")
    out.append(f"priv const {const}: [Run; {len(runs)}] = [")
    for lo, hi in runs:
        out.append(f"    Run {{ first: 0x{lo:04X}, last: 0x{hi:04X} }},")
    out.append("]\n")


def between(start, stop):
    return tables[tables.index(start):tables.index(stop)]


rust = pathlib.Path(__file__).with_name("argument_lists.rs").read_text()
for const, title in [
    ("NO_ARGUMENT", "Control words that read nothing after themselves."),
    ("ONE_ARGUMENT", "Control words that read one argument and nothing else."),
    ("TWO_ARGUMENTS", "The ones that read two."),
    ("THREE_ARGUMENTS", "And three."),
]:
    found = re.search(rf"const {const}: &\[&str\] = &\[(.*?)\];", rust, re.S)[1]
    names(title, const, re.findall(r'"([^"]+)"', found))

order = sorted(rows, key=key)
names("Control words that are one row of a table; the rest are in parser.blood.", "SYMBOL_NAMES", order)
out.append("/// What each of `SYMBOL_NAMES` does.")
out.append(f"priv const SYMBOLS: [Symbol; {len(rows)}] = [")
for name in order:
    act, a, b = rows[name]
    out.append(f"    Symbol {{ act: .{act}, a: 0x{a:04X}, b: 0x{b:04X} }}, // {name}")
out.append("]\n")
order = sorted(delims, key=key)
names("Control words that name a delimiter, after `\\left`, `\\big` and the like.", "DELIMITER_NAMES", order)
out.append("/// The delimiter each of `DELIMITER_NAMES` names.")
out.append(f"priv const DELIMITERS: [u32; {len(delims)}] = [")
for name in order:
    out.append(f"    0x{delims[name]:04X}, // {name}")
out.append("]\n")

ranges("Characters that are binary operators.", "BINARY", between("fn is_binary", "fn is_relation"))
ranges("Characters that are relations.", "RELATION", between("fn is_relation", "fn char_delimiter_map"))
cd = between("fn char_delimiter_map", "fn control_sequence_delimiter_map")
split = cd.index("DelimiterType::Close")
ranges("Characters that open or close.", "BRACKETS", cd[:split])
ranges("Delimiters that do neither, and stand for themselves elsewhere.", "BARS", cd[split:])
names("The `dvipsnames` colors, matched as written.", "DVIPS_COLORS",
      re.findall(r'"(\w+)"', between("fn dvipsnames_color", "/// Returns whether the given string is a valid")))
names("The CSS colors, matched in any case.", "CSS_COLORS",
      re.findall(r'"(\w+)"', tables[tables.index("fn primitive_color"):]))

print("// Generated by tools/gen_tables.py from pulldown-latex 0.8.0 and carrel's math.rs.")
print("// Do not edit. pulldown-latex is MIT, Copyright 2024 Charles Edward Gagnon: see")
print("// LICENSE-pulldown-latex.")
print("namespace latex\n")
print("\n".join(out).rstrip())
print(f"by hand: {sorted(set(by_hand))}", file=sys.stderr)
print(f"{len(rows)} symbols, {len(delims)} delimiters", file=sys.stderr)
