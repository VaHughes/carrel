#!/bin/sh
# Builds what run.sh compares, in WORK: the Rust dumper and the Rust carrel, in
# target/release, and blood-dump and blood-carrel.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)

rm -rf "$work/rust" "$work/ws"
mkdir -p "$work/rust" "$work/ws"
cp -r "$here/src" "$work/rust/"
sed -n '/^fn key_action(/,/^}/p; /^fn pane_key(/,/^}/p' "$repo/crates/carrel/src/main.rs" | sed 's/^fn/pub fn/' > "$work/rust/src/key_action.rs"
sed "s|REPO|$repo|" "$here/Cargo.toml" > "$work/rust/Cargo.toml"
cp "$repo/Cargo.lock" "$work/rust/"
export CARGO_TARGET_DIR="$work/target"
(cd "$work/rust" && cargo build --release --offline -j4)
(cd "$repo" && cargo build --release --offline --locked -j4 -p carrel)

for member in core cmark diagrams grammars hyphen images latex state term carrel program; do cp -r "$repo/blood/$member" "$work/ws/"; done
# The runners are test files of the package, and part of this program.
for f in "$work/ws/carrel/src/"oracle_*_tests.blood; do mv "$f" "${f%_tests.blood}.blood"; done
rm -rf "$work/ws/"*/tools "$work/ws/"*/src/*_tests.blood
cp -r "$here/blood-dump" "$work/ws/dump"
cp "$repo/blood/package.lock" "$work/ws/"
echo 'Workspace { members: ["core", "cmark", "diagrams", "grammars", "hyphen", "images", "latex", "state", "term", "carrel", "program", "dump"] }' > "$work/ws/workspace.blood"
(cd "$work/ws" && blood check dump && blood build appdump.main --release -o "$work/blood-dump")
(cd "$repo/blood" && blood build program.main --release -o "$work/blood-carrel")
