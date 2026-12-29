#!/usr/bin/env python3
"""Enforces the rules that let two readers stand on one core.

    check-discipline.sh [--complete]

Every project surveyed that planned a second frontend for "later" never got one,
because the first one's assumptions had set in the shared core. So these are
checked and not remembered; docs/ARCHITECTURE.md has the reasons.

Blood names everything in full and has no imports, so `carrel.theme.Theme` is
written wherever it is used, and a search for names, with comments and strings
taken out, sees all there is. Effects are part of a signature and spread to
callers, so what a file `needs` includes what it calls. The compiler refuses the
rest: `blood check` holds each package to the caps of its manifest.

--complete drops the exceptions for what is not written yet (PENDING, FOR_NOW).
break-checks.py breaks each rule in a copy and sees it reported.
"""
from pathlib import Path
import re
import sys

ROOT = next(p for p in Path(__file__).resolve().parents if (p / "blood/VERSION").exists())
BLOOD = ROOT / "blood"

# What the terminal reader's state is made of. Each is the module carrel.NAME,
# or a file of that name; none may reach the terminal.
PURE = """action app layout view home keymap menu footer breadcrumb status peek cli plain ansi images
          diagrams math_art annotation_state""".split()
# Of those, the ones the port has not come to. Empty this when it has: with the
# Rust gone, a missing file is a file someone renamed.
PENDING = "app home menu footer breadcrumb status peek images diagrams annotation_state".split()
# And what a listed file may need until then: the two seams hold a piece of
# app.blood and of home.blood, which take them over.
FOR_NOW = {"cli.blood needs std.sys.Env", "home_seam.blood needs std.sys.Env"}
STAND_INS = {"app_seam.blood", "home_seam.blood"}

failed = False


def say(ok, what, where=()):
    global failed
    failed |= not ok
    print(f"  \033[3{2 if ok else 1}m{'✓' if ok else '✗'}\033[0m {what}")
    for line in where:
        print(f"      {line}")


def rule(found, broken, kept):
    say(not found, broken if found else kept, found)


def code(path, strings=False):
    """The file without its comments, and without what its strings say unless
    asked, line for line."""
    out, text, i = [], path.read_text(), 0
    # A raw string, a string (what `${}` holds stays), a character, a comment.
    token = re.compile(r'r(#+)"(?:.|\n)*?"\1|"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.[^\'\n]*)\'|//[^\n]*')
    for m in token.finditer(text):
        out.append(text[i:m.start()])
        i, got = m.end(), m[0]
        if got.startswith("//"):
            got = ""
        elif not strings:
            got = " ".join(re.findall(r"\$\{([^}]*)\}", got)) + "\n" * got.count("\n") if got[0] == '"' else "\n" * got.count("\n")
        out.append(got)
    return "".join(out) + text[i:]


def sources(package):
    files = sorted(p for p in (BLOOD / package / "src").rglob("*.blood") if not p.stem.endswith("_tests"))
    if not files:
        say(False, f"blood/{package}/src has no files: has it moved?")
    return files


def hits(files, pattern, strings=False):
    found = []
    for f in files:
        for n, line in enumerate(code(f, strings).split("\n"), 1):
            if re.search(pattern, line):
                found.append(f"{f.relative_to(ROOT)}:{n}: {line.strip()[:120]}")
    return found


def manifest(package):
    return re.sub(r"//[^\n]*", "", (BLOOD / package / "package.blood").read_text())


def deps(package):
    """Each dependency's name and what of its manifest entry follows it."""
    body = re.search(r"\bdeps: \[(.*?)\n    \]|\bdeps: \[(.*)\]", manifest(package), re.S)
    body = (body[1] or body[2]) if body else ""
    return re.findall(r'Dep \{\s*name: "(\w+)"', body)


def reaches(package):
    """Every package this one is built with, by the name it has in deps."""
    names = {re.search(r'name: "(\w+)"', manifest(p.parent.name))[1]: p.parent.name
             for p in BLOOD.glob("*/package.blood")}
    seen, todo = set(), deps(package)
    while todo:
        name = todo.pop()
        if name not in seen:
            seen.add(name)
            todo += deps(names[name]) if name in names else []
    return seen


UI = {"term", "gtk", "carrel", "carrel_gtk", "images", "program", "ui", "terminal", "tui"}
ESCAPE = r"\\x1[bB]|\\u\{0*1[bB]\}|\\e\[|\\033|\b0x1[bB]\b|\x1b"
SIZE_FN = r"\bpub fn (\w+\.)?(height|width|cols|columns|row_count|rows|total_rows|line_count|scroll_row)\("

print("carrel_core")
core = sources("core")
rule([f"blood/core/package.blood: caps: [{c}]" for c in re.findall(r"^    caps: \[(.*)\]", manifest("core"), re.M) if c.strip()]
     + ([] if re.search(r"^    caps: \[\]", manifest("core"), re.M) else ["blood/core/package.blood has no `caps: []`"])
     + [f"blood/core/package.blood: {w}" for w in ("allow_ffi", "ffi:") if w in manifest("core")],
     "carrel_core asks for something outside itself", "no caps and no C")
rule(sorted(reaches("core") & (UI | {"carrel_state"})), "carrel_core is built with a frontend, or what only one has",
     "no frontend among what it is built with")
rule(hits(core, r"\bneeds\b *\{|\bprovide\b *\{"), "carrel_core has an effect", "no effects")
rule(hits(core, ESCAPE, strings=True), "carrel_core holds a terminal escape: it says what a thing is, never its color",
     "no terminal escapes")
rule(hits(core, SIZE_FN), "carrel_core gives out a size that depends on the width", "no width-dependent size in its API")
rule(hits(core, r"\bpub struct (Rect|Size|Area|Viewport|Cell)\b"), "carrel_core has a layout type with a size", "no sized layout type")
rule(hits(core, r"\bchar_to_byte\b|\bbyte_to_char\b|\.chars\(\)\.(nth|skip)\("), "carrel_core counts characters; positions are bytes",
     "positions are bytes")

print("\ncarrel_state")
state = sources("state")
rule(sorted(reaches("state") & UI), "carrel_state is built with a frontend, or what only one has",
     "no frontend among what it is built with")
# quoted.blood spells out what a character is, that one among them.
rule(hits([f for f in state if f.name != "quoted.blood"], ESCAPE, strings=True), "carrel_state holds a terminal escape", "no terminal escapes")
cell = r"\(u16, u16\)|\bRect\b|\b(col|cols|row|rows|x|y|width|height|w|h): (Option<)?u16\b"
found = []
for f in state:
    lines = f.read_text().split("\n")
    for h in hits([f], cell):
        n = int(h.split(":")[1])
        # One exemption, marked where it is: a setting of the terminal's own that
        # the shared file keeps in the terminal's unit.
        if lines[n - 2].strip() != "// discipline: terminal key":
            found.append(h)
rule(found, "carrel_state carries terminal geometry", "no cells, rows or rectangles")
intent = [f for f in state if f.stem == "intent"]
if not intent:
    say(False, "blood/state/src/intent.blood is gone: the shared intents are checked by that name")
rule(hits(intent, r"\bu16\b"), "an intent carries a u16: a cell, not a place in the document", "intents are addressed by the document")

print("\nthe terminal reader's state")
files = sources("carrel")
texts = {f: code(f) for f in files}
module = {}
for f, text in texts.items():
    name = re.search(r"^namespace carrel(?:\.(\w+))?\s*$", text, re.M)
    if not name:
        say(False, f"{f.relative_to(ROOT)} is in no namespace of carrel")
    # `namespace carrel` itself is one file by name: action, trim.
    module[f] = name[1] if name and name[1] else f.stem
is_pure = {f: f.stem in PURE or module[f] in PURE for f in files}
missing = [n for n in PURE if not any((f.stem == n or module[f] == n) and f.name not in STAND_INS for f in files)]
excused = [] if "--complete" in sys.argv else [n for n in missing if n in PENDING]
rule([f"carrel.{n}" for n in missing if n not in excused], "a file on the list is not there: write it, or change the list with its name",
     "every file on the list is there" + (f", but for {len(excused)} not ported yet: {', '.join(excused)}" if excused else ""))
if "--complete" not in sys.argv:
    rule([f"carrel.{n}" for n in PENDING if n not in missing], "ported, so take it out of PENDING in this script", "PENDING is current")

pure = [f for f in files if is_pure[f]]
TERM = r"(?<![\w.])term\.\w"
rule(hits(pure, TERM), "a file that must not know the terminal names `term`", "none names `term`")
found, used = [], set()
for f in pure:
    for m in re.finditer(r"\bneeds\s*\{([^}]*)\}", texts[f]):
        extra = [n.strip() for n in m[1].split(",") if n.strip() and n.strip() != "carrel_state.Disk"]
        if "--complete" not in sys.argv:
            used |= FOR_NOW & {f"{f.name} needs {n}" for n in extra}
            extra = [n for n in extra if f"{f.name} needs {n}" not in FOR_NOW]
        if extra:
            line = texts[f][:m.start()].count("\n") + 1
            found.append(f"{f.relative_to(ROOT)}:{line}: needs {', '.join(extra)}")
    found += hits([f], r"\bprovide\b *\{|\bpub bundle\b|\bstd\.os\.(args|env)")
rule(found, "a file that may need only carrel_state.Disk needs or provides more", "none needs more than carrel_state.Disk"
     + (f", but for now: {'; '.join(sorted(used))}" if used else ""))
if "--complete" not in sys.argv:
    rule(sorted(FOR_NOW - used), "no longer so, so take it out of FOR_NOW in this script", "FOR_NOW is current")

# What a listed file reaches must not name `term` either, however many steps on.
defines = {}
for f, text in texts.items():
    if re.search(r"^namespace carrel\s*$", text, re.M):
        for name in re.findall(r"^\s*(?:pub |priv )?(?:shareable )?(?:fn|struct|enum|const|type|trait|bundle) (\w+)", text, re.M):
            defines[name] = f
of = {}
for f in files:
    of.setdefault(module[f], []).append(f)


def next_from(f):
    near = set(of[module[f]])
    for name in re.findall(r"(?<![\w.])carrel\.(\w+)", texts[f]):
        near |= set(of.get(name, [])) | ({defines[name]} if name in defines else set())
    return near


found = []
for f in pure:
    seen, todo = {f: None}, [f]
    while todo:
        at = todo.pop(0)
        if at != f and re.search(TERM, texts[at]):
            path = [at]
            while seen[path[-1]]:
                path.append(seen[path[-1]])
            found.append(" -> ".join(p.name for p in reversed(path)))
            break
        for n in sorted(next_from(at)):
            if n not in seen:
                seen[n] = at
                todo.append(n)
rule(found, "a file that must not know the terminal reaches one that does", "and none reaches a file that does")

print("\nDISCIPLINE CHECK FAILED: docs/ARCHITECTURE.md says why these are rules" if failed else "\nAll discipline checks passed.")
sys.exit(failed)
