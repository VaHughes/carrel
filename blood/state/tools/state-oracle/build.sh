#!/bin/sh
# Builds both dumpers: build.sh WORK. Everything is copied, so nothing is
# written in the repo. Leaves WORK/target/release/dump and WORK/blood-dump.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)

rm -rf "$work/rust" "$work/blood"
mkdir -p "$work/rust/crates" "$work/rust/dump" "$work/blood"
cp -r "$repo/crates/carrel-core" "$repo/crates/carrel-state" "$work/rust/crates/"
cp "$repo/Cargo.toml" "$repo/Cargo.lock" "$repo/README.md" "$work/rust/"
cp -r "$here/src" "$here/Cargo.toml" "$work/rust/dump/"
python3 -I "$here/expose.py" "$work/rust"
(cd "$work/rust" && CARGO_TARGET_DIR="$work/target" cargo build -j 6 --release --offline -p dump)

for member in core cmark latex hyphen grammars state; do cp -r "$repo/blood/$member" "$work/blood/"; done
rm -rf "$work/blood/"*/tools "$work/blood/"*/src/*_tests.blood
cp -r "$here/blood-dump" "$work/blood/dump"
cp "$repo/blood/package.lock" "$work/blood/"
echo 'Workspace { members: ["core", "cmark", "latex", "hyphen", "grammars", "state", "dump"] }' > "$work/blood/workspace.blood"
(cd "$work/blood" && blood build dump.main -o "$work/blood-dump")
