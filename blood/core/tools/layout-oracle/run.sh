#!/bin/sh
# Compares the Blood layout with the Rust: run.sh WORK, a scratch folder.
# Needs cargo and blood on PATH. Leaves both dumpers and their output in WORK;
# `python3 -I golden.py WORK` then rewrites the committed golden tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)
registry=$(dirname "$(ls -d "$HOME"/.cargo/registry/src/*/unicode-linebreak-0.1.5 | head -1)")

rm -rf "$work/rust" "$work/blood"
mkdir -p "$work/rust/crates" "$work/rust/dump" "$work/blood"
cp -r "$repo/crates/carrel-core" "$work/rust/crates/"
cp "$repo/Cargo.toml" "$repo/Cargo.lock" "$repo/README.md" "$work/rust/"
cp -r "$here/src" "$here/Cargo.toml" "$work/rust/dump/"
python3 -I "$here/expose.py" "$work/rust"
(cd "$work/rust" && CARGO_TARGET_DIR="$work/target" cargo build --release --offline -p dump)

for member in core cmark grammars latex hyphen; do cp -r "$repo/blood/$member" "$work/blood/"; done
rm -rf "$work/blood/core/tools" "$work/blood/core/src/"*_tests.blood
cp -r "$here/blood-dump" "$work/blood/dump"
cp "$repo/blood/package.lock" "$work/blood/"
echo 'Workspace { members: ["core", "cmark", "grammars", "latex", "hyphen", "dump"] }' > "$work/blood/workspace.blood"
(cd "$work/blood" && blood check && blood build dump.main -o "$work/blood-dump")

cd "$work"
python3 -I "$here/corpus.py" "$repo" "$registry"
rust=target/release/dump
"$rust" scalars rust.scalars
"$rust" rows rows.hex words.txt rust.rows
timeout 900 ./blood-dump scalars blood.scalars
timeout 900 ./blood-dump rows rows.hex words.txt blood.rows
for set in pairs3 classes3 mix crates emoji docs; do
    "$rust" texts $set.hex rust.$set
    timeout 900 ./blood-dump texts $set.hex blood.$set
done
for set in cols chunks; do
    "$rust" $set $set.hex rust.$set
    timeout 900 ./blood-dump $set $set.hex blood.$set
done
python3 -I "$here/compare.py"
