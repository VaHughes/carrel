#!/bin/sh
# The terminal layer on a real pseudo-terminal: run.sh WORK, a scratch folder.
# Needs blood and python3 on PATH.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
blood=$(cd "$here/../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)

rm -rf "$work/ws"
mkdir -p "$work/ws/term"
for member in core cmark latex hyphen grammars; do cp -r "$blood/$member" "$work/ws/"; done
cp -r "$blood/term/src" "$blood/term/package.blood" "$work/ws/term/"
rm -rf "$work/ws/core/tools" "$work/ws/core/src/"*_tests.blood "$work/ws/term/src/"*_tests.blood
cp -r "$here/program" "$work/ws/smoke"
cp "$blood/package.lock" "$work/ws/"
echo 'Workspace { members: ["core", "cmark", "latex", "hyphen", "grammars", "term", "smoke"] }' > "$work/ws/workspace.blood"
(cd "$work/ws" && blood check && blood build smoke.main -o "$work/smoke")
timeout 120 python3 -I "$here/smoke.py" "$work/smoke"
