#!/usr/bin/env python3
"""Breaks each rule of check-discipline.sh and check-packaging.sh in a copy, and
sees that rule reported. Run it after changing either.

    break-checks.py [discipline|packaging]
"""
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = next(p for p in Path(__file__).resolve().parents if (p / "blood/VERSION").exists())
DRAFT = (ROOT / "blood/release").is_dir()
R = "blood/release/" if DRAFT else ""
P = R + "contrib/packaging/"
CONTRIB = "contrib/"
KEYMAP = "blood/carrel/src/keymap.blood"


def add(text):
    return lambda s: s + "\n" + text + "\n"


def sub(old, new):
    def edit(s):
        assert re.search(old, s, re.M), f"nothing to break: {old}"
        return re.sub(old, lambda _: new, s, count=1, flags=re.M)
    return edit


GONE = None
CORE, STATE, PURE = "blood/core/src/search.blood", "blood/state/src/links.blood", "blood/carrel/src/view.blood"
DISCIPLINE = [
    ("core: a cap", "blood/core/package.blood", sub(r"^    caps: \[\]", "    caps: [std.sys.Fs]"), "asks for something outside"),
    ("core: C", "blood/core/package.blood", add("// x\nallow_ffi: true"), "asks for something outside"),
    ("core: a frontend", "blood/core/package.blood", sub(r"deps: \[", 'deps: [Dep { name: "term", source: .Path("../term") }, '), "built with a frontend"),
    ("core: an effect", CORE, add("pub fn zz() needs { std.sys.Stdio } {}"), "has an effect"),
    ("core: an escape", CORE, add(r'pub const ZZ: str = "\u{1b}[1m"'), "holds a terminal escape"),
    ("core: a height", CORE, add("pub fn height(w: u16) -> u16 { w }"), "depends on the width"),
    ("core: a method's height", CORE, add("pub fn Matches.rows(m: Matches) -> u16 { 1 }"), "depends on the width"),
    ("core: a sized type", CORE, add("pub struct Rect { x: u16 }"), "layout type with a size"),
    ("core: characters", CORE, add("pub fn char_to_byte(s: str) -> u64 { 0 }"), "counts characters"),
    ("program_tests: built with", "blood/program/package.blood", sub(r"deps: \[", 'deps: [Dep { name: "program_tests", source: .Path("../program_tests") }, '),
     "is built with program_tests"),
    ("program_tests: a cap", "blood/program_tests/package.blood", sub(r"^    caps: \[\]", "    caps: [.Process]"), "caps outside of its tests"),
    ("state: a frontend", "blood/state/package.blood", sub(r"deps: \[", 'deps: [Dep { name: "gtk", source: .Path("../gtk") }, '), "carrel_state is built with a frontend"),
    ("state: an escape", STATE, add(r'pub const ZZ: str = "\u{1b}[1m"'), "carrel_state holds a terminal escape"),
    ("state: a cell", STATE, add("pub fn zz(col: u16) {}"), "terminal geometry"),
    ("state: a pair of cells", STATE, add("pub fn zz(at: (u16, u16)) {}"), "terminal geometry"),
    ("state: an intent of cells", "blood/state/src/intent.blood", add("pub struct Zz { pub n: u16 }"), "an intent carries a u16"),
    ("state: no intents", "blood/state/src/intent.blood", GONE, "intent.blood is gone"),
    ("app: a listed file gone", PURE, GONE, "a file on the list is not there"),
    ("app: names term", PURE, add("priv fn zz() -> term.Key { term.KEY }"), "names `term`"),
    ("app: names term in a string's value", PURE, add('priv fn zz() -> str { "${term.width()}" }'), "names `term`"),
    ("app: needs more", PURE, add("pub fn zz() needs { carrel_state.Disk, std.sys.Env } {}"), "needs or provides more"),
    ("app: needs a bundle", PURE, add("pub fn zz() needs { carrel.command.Needs } {}"), "needs or provides more"),
    ("app: reaches term", PURE, add("priv fn zz(t: carrel.theme.Theme) {}"), "reaches one that does"),
    ("fine: said in a comment", PURE, add("// term.Key, needs { std.sys.Env }"), None),
    ("fine: said in a string", PURE, add('priv const ZZ: str = "term.Key needs { std.sys.Env }"'), None),
]
PACKAGING = [
    ("a file gone from the include list", R + "dist-workspace.toml", sub(r'"contrib/carrel\.1",?', ""), "carrel.1: carrel-bin .deb installs it"),
    ("a file carrel-bin forgets", P + "PKGBUILD-carrel-bin", sub(r'^.*\$dir/carrel\.fish.*\n', ""), "carrel.fish is in the archive, and carrel-bin"),
    ("a file the .deb forgets", R + "scripts/build-deb.sh", sub(r"^put 644 carrel\.png .*\n", ""), "carrel.png is in the archive, and .deb"),
    ("an included file gone", R + "contrib/carrel.png", GONE, "contrib/carrel.png is to be in it"),
    ("the version alone", "blood/VERSION", sub(r".+", "2027.1.3"), "pages.blood is stale"),
    ("a man page's version", R + "contrib/carrel-gtk.1", sub(r'"carrel [0-9.]+"', '"carrel 2020.1.1"'), "carrel-gtk.1 is"),
    ("dist.toml's version", R + "dist.toml", sub(r'^version = .*', 'version = "2020.1.1"'), "dist.toml is"),
    ("a PKGBUILD's version", P + "PKGBUILD-carrel", sub(r"^pkgver=.*", "pkgver=2020.1.1"), "PKGBUILD-carrel is '2020"),
    ("carrel-bin's version", P + "PKGBUILD-carrel-bin", sub(r"^pkgver=.*", "pkgver=2020.1.1"), "PKGBUILD-carrel-bin is"),
    ("the spec's version", P + "carrel.spec", sub(r"^Version:.*", "Version: 2020.1.1"), "carrel.spec is"),
    ("the spec's changelog", P + "carrel.spec", sub(r"^(\* .* - )[0-9.]+-1$", "* Fri Jan 03 2020 x - 2020.1.3-1"), "newest %changelog entry is"),
    ("the nix version", P + "carrel-package.nix", sub(r'^  version = .*', '  version = "2020.1.1";'), "carrel-package.nix is"),
    ("a flag fish does not know", CONTRIB + "completions/carrel.fish", sub(r"-l tasks", "-l taks"), "carrel.fish lacks: --tasks"),
    ("a new flag", "blood/carrel/text/usage.txt", add("  --brand-new"), "carrel.1 lacks: --brand-new"),
    ("a key the man page lacks", CONTRIB + "carrel.1", sub(r"^\.B X$", ".B Y"), "reader's keys and gestures: nothing on “X”"),
    ("a gesture the man page lacks", CONTRIB + "carrel.1", sub(r"^Under every code block.*", "Copy."), "nothing on “click copy”"),
    ("a new key", KEYMAP, sub(r'row\("L",', 'row("L Ctrl-X",'), "nothing on “Ctrl-X”"),
    ("a new gesture", KEYMAP, sub(r'note\("hover",', 'note("triple squeeze",'), "“triple”, “squeeze”"),
    ("a help sheet in another shape", KEYMAP, sub(r'^    row\("L",', '    line("L",'), "69 rows read"),
    ("a key troff shows as nothing", CONTRIB + "carrel.1", sub(r"^\.B \\\(dq", '.B "'), "lines that troff shows wrongly"),
    ("a setting the man page lacks", CONTRIB + "carrel.1", sub(r"^\.TP\n\.B titles\n", ".PP\n"), "settings in FILES: nothing on titles"),
    ("a setting the README lacks", "README.md", sub(r"^\| `titles` \|", "| `titel` |"), "README's table: nothing on titles"),
    ("an option SYNOPSIS lacks", CONTRIB + "carrel.1", sub(r"\\-\\-no\\-mouse", "x"), "options in SYNOPSIS: nothing on --no-mouse"),
    ("a recipe's toolchain", P + "PKGBUILD-carrel", sub(r"^_blood=.*", "_blood=0.0.24"), "PKGBUILD-carrel is '0.0.24'"),
    ("a toolchain's sum", P + "PKGBUILD-carrel", sub(r"^sha256sums_x86_64=\('.", "sha256sums_x86_64=('f"), "x86_64 sum is"),
    ("nix's toolchain sum", P + "carrel-package.nix", sub(r'sha256 = ".', 'sha256 = "f'), "linux-x86_64 sum is"),
    ("the pin alone", "blood/workspace.blood", sub(r'toolchain: "[^"]*"', 'toolchain: "0.0.26"'), "carrel.spec is '0.0.25'"),
    ("a file the spec forgets", P + "carrel.spec", sub(r"^%\{_datadir\}/fish.*\n", ""), "carrel.spec's %files and install.sh differ"),
    ("a file the spec's gtk forgets", P + "carrel.spec", sub(r"^%\{_bindir\}/carrel-gtk\n", ""), "carrel.spec's %files gtk and install.sh differ"),
    ("the desktop reader's library", P + "carrel.spec", sub(r"^%\{_prefix\}/lib/carrel-gtk/\n", ""), "carrel.spec's %files gtk and install.sh differ"),
    ("a recipe with no tests", P + "carrel.spec", sub(r"scripts/test\.sh", "true"), "carrel.spec does not: it runs the tests"),
    ("a recipe that needs a network", P + "carrel-package.nix", sub(r"CARREL_PACKAGES=", "X="), "carrel-package.nix does not: it builds without"),
    ("a changed notice", "blood/notices/musl.txt", add("x"), "THIRD-PARTY-NOTICES"),
    ("a license", P + "carrel.spec", sub(r"^License:.*", "License: MIT"), "carrel.spec is 'MIT'"),
    ("nix's licenses", P + "carrel-package.nix", sub(r"^\s*bsd3$", ""), "lacks: bsd3"),
    (".SRCINFO's source", P + "SRCINFO-carrel", sub(r"^\tsource = carrel-[0-9.]+tar", "\tsource = carrel-2020.1.1.tar"), "they differ"),
]
if not DRAFT:
    PACKAGING += [
        ("a relative link", "README.md", add("[x](docs/ARCHITECTURE.md)"), "relative, on lines"),
        ("a dead link", "README.md", add("[x](https://github.com/VaHughes/carrel/blob/main/gone.md)"), "links to gone.md"),
    ]

bad = 0
with tempfile.TemporaryDirectory() as d:
    copy = Path(d) / "carrel"
    names = subprocess.run(["git", "-C", ROOT, "ls-files", "-co", "--exclude-standard", "-z"], check=True, capture_output=True, text=True).stdout
    for n in filter(None, names.split("\0")):
        if (ROOT / n).is_file():
            (copy / n).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / n, copy / n)
    for script, cases in ("discipline", DISCIPLINE), ("packaging", PACKAGING):
        if sys.argv[1:] and script not in sys.argv[1:]:
            continue
        check = [copy / R / f"scripts/check-{script}.sh"]

        def run():
            r = subprocess.run(check, capture_output=True, text=True, timeout=120)
            return r.returncode, [l for l in re.sub(r"\x1b\[\d*m", "", r.stdout + r.stderr).split("\n") if "✗" in l]

        code, said = run()
        if code:
            sys.exit(f"check-{script}.sh fails before anything is broken: {said}")
        for what, name, edit, want in cases:
            f = copy / name
            kept = f.read_bytes()
            if edit is GONE:
                f.unlink()
            else:
                f.write_text(edit(kept.decode()))
            code, said = run()
            f.write_bytes(kept)
            good = code == 0 if want is None else code != 0 and any(want in l for l in said)
            bad += not good
            print(f"  {'✓' if good else '✗'} {script}: {what}" + ("" if good else f": exit {code}, {said}"))
print(f"{bad} not caught" if bad else "Every break was reported.")
sys.exit(bool(bad))
