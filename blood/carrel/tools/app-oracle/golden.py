"""Writes the committed golden tests from the Rust's answers: golden.py WORK,
after run.sh WORK. Also copies the Rust tests' conformance document."""
import collections
import os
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
MODES = sys.argv[2:] or ["layout", "text", "app", "frame"]


LONG = 160  # of the folder a script plays in: more than any temporary one


def app(kind):
    """Short scripts with made-up documents. A path is said in many ways, cut
    short in some, so only those are taken that say the same from another folder
    of a name as long, and from another working folder. The other name has every
    letter in it: a temporary folder has any, and the picker looks for them.
    With "frame", the whole frame is said after every step too. The hash is then
    of what Blood shows, which where a pane lies over the page is not what the
    Rust does; that the rest is the Rust's was asked first (blood-dump's `app`)."""
    subprocess.run([sys.executable, HERE / "scripts.py", WORK, "31", "1500"], check=True, env=dict(os.environ, FRAMES="1") if kind == "frame" else None)
    cases = [c for c in archive(f"{kind}31") if 1200 < len(c) < 3200]
    (WORK / "golden.arc").write_bytes(b"".join(struct.pack("<II", len(c.encode()), 0) + c.encode() for c in cases))
    said = []
    other = ".bt-zyxwvutsrqponm/.carrel-app.blood-tmp-0123456789-abcdefghijklm"
    blood = WORK / "blood-dump"
    for program, mode, name in [(RUST, "app", "x"), (RUST, "app", other), (blood, "app", "x"), (blood, "shown", "x"), (blood, "shown", other)]:
        root = str(WORK / name)
        assert len(root) < LONG - 1
        root += "/" + "x" * (LONG - 1 - len(root))
        Path(root, "docs").mkdir(parents=True, exist_ok=True)
        run = subprocess.run([program, mode, WORK / "golden.arc"], check=True, capture_output=True, text=True, env=dict(os.environ, CASE=root), cwd=WORK)
        said.append(run.stdout.split())
        assert len(said[-1]) == len(cases)
    out = f'''{HEAD}///
/// Each case is a script and a hash of all that oracle_app_tests.blood says
/// while it plays.
namespace carrel.oracle

priv fn {kind}_agrees(script: str, want: str) needs {{ carrel.temp.TestNeeds }} fails {{ std.sys.IoError, carrel_state.Fault }} {{
    carrel.temp.in_temp {{ d =>
        // As long as the folder was that the Rust played in.
        let root = "${{std.text.from_utf8_lossy(d)}}/"
        while root.len() < {LONG} {{ root.push("x") }}
        let words = hyphen.Hyphenators.new()
        assert "$script: ${{std.text.fmt_hex_u64(hash(step_hashes(play(script, root, mut words, false)?)), 16)}}" == "$script: $want"
    }}?
}}
'''
    good = [(c, fnv(shown)) for c, a, b, d, shown, too in zip(cases, *said) if a == b == d and shown == too]
    # Nor one that climbs out of the folder: above it are other folders in a test.
    good = [g for g in good if "homecrumb" not in g[0]]
    kinds = lambda c: {"".join(l.split(" ")[: 3 if l[0] == "k" else 1]) for l in c.split("\n") if l}
    seen = collections.Counter()  # each step is to come in several scripts
    good = [g for g in good if any(seen[k] < 3 for k in kinds(g[0])) and not seen.update(kinds(g[0]))][:80]
    for part in range(0, len(good), 10):
        out += f'\ntest "{"frames of " if kind == "frame" else ""}scripts {part + 1} to {part + len(good[part : part + 10])} {"show what they did" if kind == "frame" else "play as in the Rust"}" {{\n    provide {{ carrel.temp.OnDisk }} {{\n'
        for case, h in good[part : part + 10]: out += f'        {kind}_agrees({literal(case)}, "{h}")?\n'
        out += "    }\n}\n"
    (SRC / f"golden_{kind}_tests.blood").write_text(out)


for mode in MODES:
    if mode in ("app", "frame"):
        app(mode)
        continue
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
