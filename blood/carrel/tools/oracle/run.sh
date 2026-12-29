#!/bin/sh
# Compares the terminal layer, the math art and the themes with the Rust:
# run.sh WORK, a scratch folder. Needs cargo, blood and python3 on PATH.
# Leaves both programs, the cases and the answers in WORK; `python3 -I
# golden.py WORK` then rewrites the committed golden tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)

rm -rf "$work/rust" "$work/ws" "$work/cases" "$work/out"
mkdir -p "$work/ws" "$work/cases" "$work/out"
cp -r "$here/rust" "$work/rust"
cp "$repo/Cargo.lock" "$work/rust/"
# The copied parser is looked up from a folder that is otherwise empty.
mkdir -p "$work/rust/src/event/sys/unix"
(cd "$work/rust" && python3 -I extract.py "$repo" && CARGO_TARGET_DIR="$work/target" cargo build --release --offline -j4)

for p in core cmark grammars hyphen latex state term carrel; do
    cp -r "$repo/blood/$p" "$work/ws/$p"
    # The runners are test files of their packages, and part of this program.
    case $p in term | carrel) mv "$work/ws/$p/src/oracle_tests.blood" "$work/ws/$p/src/oracle.blood" ;; esac
    rm -rf "$work/ws/$p/tools" "$work/ws/$p/src/"*_tests.blood
done
cp -r "$here/blood-dump" "$work/ws/dump"
cp "$repo/blood/package.lock" "$work/ws/"
echo 'Workspace { members: ["core", "cmark", "grammars", "hyphen", "latex", "state", "term", "carrel", "dump"] }' > "$work/ws/workspace.blood"
(cd "$work/ws" && blood check dump && blood build tdump.main -o "$work/tdump")

cd "$work"
for seed in 1 2 3 4; do python3 -I "$here/gen_frames.py" cases/frames$seed $seed 6000; done
python3 -I "$here/gen_events.py" cases/events
python3 -I "$here/gen_math.py" cases/math "$repo" 1 20000
python3 -I "$here/gen_desktop.py" cases/desktop 1 400
both() { # NAME MODE [FILES]
    name=$1
    shift
    timeout 900 target/release/termdump "$@" > "out/$name.rust"
    timeout 900 ./tdump "$@" > "out/$name.blood"
    python3 -I "$here/cmp.py" "out/$name.rust" "out/$name.blood"
}
for seed in 1 2 3 4; do both frames$seed frames cases/frames$seed; done
both events events cases/events
both scalars scalars
both math math cases/math
both themes themes cases/desktop/*
