#!/bin/sh
# Compares the Blood diagrams with the Rust: run.sh WORK [COUNT], a scratch
# folder and how many cases to make of each kind. SEED picks which (default 1). Needs cargo, a C compiler,
# python3 and blood. Then, with WORK in the environment, `limits.py` compares
# the limits and `perf.py` time and memory, both from inside WORK, and
# `golden.py` rewrites the golden tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
WORK=$(mkdir -p "$1/cases" && cd "$1" && pwd)
export WORK
count=${2:-2000}
seed=${SEED:-1}
half=$((count / 2))

mkdir -p "$WORK/src"
cp "$here/src/main.rs" "$WORK/src/"
cp "$here/oracle.sh" "$WORK/"
sed "s#REPO#$repo#" "$here/Cargo.toml" > "$WORK/Cargo.toml"
cp "$repo/Cargo.lock" "$WORK/"
(cd "$WORK" && CARGO_TARGET_DIR="$WORK/target" cargo build --release --offline)
cc -O1 "$here/rss.c" -o "$WORK/rss"

rm -rf "$WORK/blood"
mkdir "$WORK/blood"
for member in core cmark latex hyphen grammars diagrams; do cp -r "$repo/blood/$member" "$WORK/blood/"; done
rm -rf "$WORK/blood/core/tools" "$WORK/blood/diagrams/tools" "$WORK"/blood/*/src/*_tests.blood
cp -r "$here/blood-dump" "$WORK/blood/dump"
cp "$repo/blood/package.lock" "$WORK/blood/"
echo 'Workspace { members: ["core", "cmark", "latex", "hyphen", "grammars", "diagrams", "dump"] }' > "$WORK/blood/workspace.blood"
(cd "$WORK/blood" && blood check && blood build dump.main -o "$WORK/blood-dump")

cd "$WORK"
python3 -I "$here/corpus.py" "$repo"
./oracle.sh art cases/crates.hex > cases/crates.rust
echo "== corpus"
python3 -I "$here/compare.py" crates -v 2

made() {
    python3 -I "$here/$1" "$count" "$seed"
    python3 -I "$here/compare.py" gen -v 2
}
changed() {
    python3 -I "$here/mutate.py" "$1" "$half" "$seed"
    python3 -I "$here/compare.py" mut -v 2
}
for g in flow seq class er state git gantt xy yaml html; do
    echo "== gen_$g"
    made gen_$g.py
done
for k in journey timeline packet treeView-beta mindmap kanban; do
    echo "== gen_list $k"
    KIND=$k made gen_list.py
done
for k in flowchart sequenceDiagram classDiagram erDiagram stateDiagram gitGraph gantt xychart journey timeline packet treeView-beta mindmap kanban; do
    echo "== changed $k"
    changed $k
done
echo "== hostile"
python3 -I "$here/gen_hostile.py" "$count" "$seed"
python3 -I "$here/compare.py" hos -v 2
