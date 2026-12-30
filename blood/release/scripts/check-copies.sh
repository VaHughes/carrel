#!/usr/bin/env bash
# While the Rust is still here: are the files blood/ took from it still the same?
#
# blood/ stands on copies, so that the Rust can be deleted. Until it is, a
# change to one of the originals has to reach its copy. This finds what has
# not. It goes with the Rust: switch-over.sh deletes it.
set -uo pipefail
cd "$(dirname "$0")/../../.."
fail=0
same() { # ORIGINAL COPY
  if cmp -s "$1" "$2"; then return; fi
  printf '  \033[31m✗\033[0m %s is not %s\n' "$2" "$1"
  fail=1
}
[ -d crates/carrel ] || { echo "check-copies: the Rust is gone; this script should be too" >&2; exit 2; }

gtk=frontends/carrel-gtk assets=blood/carrel_gtk/assets
same crates/carrel/src/welcome.md blood/carrel/text/welcome.md
for f in "$gtk"/src/{controller.js,reader.css,window.css}; do same "$f" "$assets/${f##*/}"; done
for d in fonts icons; do for f in "$gtk/$d"/*; do same "$f" "$assets/$d/${f##*/}"; done; done
for f in crates/carrel-core/src/hyphen/hyph-*.txt; do same "$f" "blood/hyphen/patterns/${f##*/}"; done

# These are extracts of a source file, so they are taken out again and compared.
python3 -I - <<'PY' || fail=1
import re, sys, tomllib
from pathlib import Path

bad = []
main = Path("crates/carrel/src/main.rs").read_text()
usage = main.split('const USAGE: &str = "\\\n', 1)[1].split('";\n', 1)[0].replace('\\"', '"')
if usage != Path("blood/carrel/text/usage.txt").read_text():
    bad.append("blood/carrel/text/usage.txt is not USAGE in crates/carrel/src/main.rs")
version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
if version != Path("blood/VERSION").read_text().strip():
    bad.append(f"blood/VERSION is not {version}, which Cargo.toml says")

theme = Path("crates/carrel/src/theme.rs").read_text()
house = dict(re.findall(r"^const (\w+): Color = c\(0x(\w{6})\);", theme, re.M))
table = theme[theme.index("pub static PALETTES"):]
table = table[:table.index("\n];")]
rust = []
for body in table.split("    Palette {\n")[1:]:
    one = {}
    for key, value in re.findall(r"^        (\w+): (.*),$", body, re.M):
        if value == "None":
            continue
        inner = re.sub(r"^Some\((.*)\)$", r"\1", value)
        if inner.startswith('"'):
            one[key] = inner.strip('"')
        else:
            hexes = re.findall(r"0x(\w{6})", inner)
            one[key.rstrip("_")] = int(hexes[0] if hexes else house[inner], 16)
    rust.append(one)
if rust != tomllib.loads(Path("blood/carrel/tools/palettes.toml").read_text())["palette"]:
    bad.append("blood/carrel/tools/palettes.toml is not PALETTES in crates/carrel/src/theme.rs")

lists = r"^const (?:NO_ARGUMENT|ONE_ARGUMENT|TWO_ARGUMENTS|THREE_ARGUMENTS).*?\];"
a, b = ("".join(re.findall(lists, Path(p).read_text(), re.M | re.S))
        for p in ("crates/carrel-core/src/math.rs", "blood/latex/tools/argument_lists.rs"))
if not a or a != b:
    bad.append("blood/latex/tools/argument_lists.rs is not the lists in crates/carrel-core/src/math.rs")
for line in bad:
    print(f"  \033[31m✗\033[0m {line}")
sys.exit(bool(bad))
PY
[ "$fail" -eq 0 ] && echo "Every copy blood/ took from the Rust is current."
exit "$fail"
