"""Writes the committed golden tests from the Rust's answers: golden.py WORK,
after run.sh WORK. Also copies the Rust tests' conformance document."""
import random
import struct
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
HERE = Path(__file__).resolve().parent
SRC = HERE.parents[1] / "src"
REPO = HERE.parents[3]
RUST = WORK / "target/release/appdump"
HEAD = "/// Written by blood/carrel/tools/app-oracle/golden.py from the Rust's answers.\n/// Do not edit.\n"


def archive(name):
    data, i, out = (WORK / f"{name}.arc").read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n].decode())
        i += 8 + n
    return out


def ask(mode, cases):
    path = WORK / "golden.arc"
    path.write_bytes(b"".join(struct.pack("<II", len(c.encode()), 0) + c.encode() for c in cases))
    return subprocess.run([RUST, mode, path], check=True, capture_output=True, text=True).stdout.split()


def fnv(text):
    h = 0xCBF29CE484222325
    for b in text.encode():
        h = (h ^ b) * 0x100000001B3 % 2**64
    return f"{h:016x}"


def literal(text):
    out = []
    for c in text:
        named = {"\n": "\\n", "\t": "\\t", "\r": "\\r", "$": "$$"}.get(c)
        out.append(named or ("\\" + c if c in '"\\' else c if " " <= c <= "~" else "\\u{%x}" % ord(c)))
    return '"' + "".join(out) + '"'


# The documents of the document's own golden tests, and random short ones.
theirs = (REPO / "blood/core/tools/document-oracle/golden.py").read_text()
scope = {}
exec(theirs[theirs.index("CASES = {") : theirs.index("def ask")], scope)
CASES = scope["CASES"]
random.seed(31)
CASES["random documents"] = random.sample([p for p in archive("made_up") if 8 < len(p) < 90], 120)

# The text runner asks the disk and the environment.
NEEDS = {"layout": "", "text": " needs { TextNeeds }"}
MODES = sys.argv[2:] or ["layout", "text"]
for mode in MODES:
    out = f'''{HEAD}///
/// Each case is a document and the hash of all that oracle_{mode}_tests.blood says
/// of it.
namespace carrel.oracle

priv fn {mode}_agrees(src: str, want: str){NEEDS[mode]} {{
    let words = hyphen.Hyphenators.new()
    assert "$src: ${{std.text.fmt_hex_u64(hash({mode}(src, mut words)), 16)}}" == "$src: $want"
}}
'''
    for name, cases in CASES.items():
        said = ask(mode, cases)
        assert "panic" not in said
        for part in range(0, len(cases), 40):
            title = name if len(cases) <= 40 else f"{name}, {part + 1} on"
            out += f'\ntest "{mode} of {title} matches the Rust" {{\n'
            pad = "    "
            if NEEDS[mode]:
                out += "    provide { carrel_state.RealDisk, std.sys.SystemEnv } {\n"
                pad = "        "
            for case, h in list(zip(cases, said))[part : part + 40]:
                out += f'{pad}{mode}_agrees({literal(case)}, "{h}")\n'
            out += "    }\n}\n" if NEEDS[mode] else "}\n"
    (SRC / f"golden_{mode}_tests.blood").write_text(out)

said = subprocess.run([RUST, "keys"], check=True, capture_output=True, text=True).stdout
actions = sum(line.startswith("= ") for line in said.splitlines())
said = "".join(line + "\n" for line in said.splitlines() if not line.startswith("= "))
(SRC / "golden_keys_tests.blood").write_text(f'''{HEAD}namespace carrel.oracle

/// Every key and every pair of keys through every map, the help and hint tables,
/// the filter and the scrollbar: see oracle_keys_tests.blood.
test "what the keys do matches the Rust" {{
    let o = ""
    let seen = Seen {{ list: [] }}
    keys_numbered(mut o, mut seen)
    assert seen.list.len() == {actions}
    assert std.text.fmt_hex_u64(hash(o), 16) == "{fnv(said)}"
}}
''')

corpus = (REPO / "crates/carrel/tests/corpus/conformance.md").read_text()
(SRC / "conformance_tests.blood").write_text(
    f'/// The Rust tests\' corpus/conformance.md, copied by\n/// blood/carrel/tools/app-oracle/golden.py. Do not edit.\nnamespace carrel\n\nconst CONFORMANCE: str = r##"{corpus}"##\n'
)
