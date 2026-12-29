#!/bin/sh
# Compares pictures with the Rust: run.sh WORK [CORPUS...]. WORK is a scratch
# folder; each CORPUS is a folder of picture files to decode as well, such as
# the tests of the crates image, png, gif, image-webp and zune-jpeg (their
# published packages leave them out; take the repositories at the versions in
# Cargo.lock). Needs cargo, blood, python3 with Pillow, cjpeg and cwebp on PATH.
# Leaves both programs, the cases and the answers in WORK; `python3 -I golden.py
# WORK` then rewrites the committed golden tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)
shift

rm -rf "$work/rust" "$work/ws" "$work/cases" "$work/out"
mkdir -p "$work/ws" "$work/cases" "$work/out"
cp -r "$here/rust" "$work/rust"
sed -i "s|@REPO@|$repo|" "$work/rust/Cargo.toml"
cp "$repo/Cargo.lock" "$work/rust/"
(cd "$work/rust" && CARGO_TARGET_DIR="$work/target" cargo build --release --offline -j4)

for p in core cmark hyphen grammars latex state term images; do
    cp -r "$repo/blood/$p" "$work/ws/$p"
    # The runners are a test file of the package, and part of this program.
    case $p in images) mv "$work/ws/$p/src/oracle_tests.blood" "$work/ws/$p/src/oracle.blood" ;; esac
    rm -rf "$work/ws/$p/tools" "$work/ws/$p/src/"*_tests.blood
done
cp -r "$here/blood-dump" "$work/ws/dump"
cp "$repo/blood/package.lock" "$work/ws/"
echo 'Workspace { members: ["core", "cmark", "hyphen", "grammars", "latex", "state", "term", "images", "dump"] }' > "$work/ws/workspace.blood"
(cd "$work/ws" && blood build idump.main -o "$work/idump")

both() { # NAME MODE
    timeout 1800 "$work/target/release/imgdump" "$2" "$work/cases/$1" > "$work/out/$1.rust" 2> /dev/null
    timeout 1800 "$work/idump" "$2" "$work/cases/$1" > "$work/out/$1.blood"
    python3 -I "$here/cmp.py" "$work/out/$1.rust" "$work/out/$1.blood"
}
python3 -I "$here/pack.py" "$work/cases/given" "$repo/assets" "$@"
both given decode
for k in png jpeg gif webp; do
    python3 -I "$here/gen_files.py" "$work/cases/made_$k" 1 1500 $k
    both made_$k decode
    python3 -I "$here/mutate.py" "$work/cases/damaged_$k" "$work/cases/made_$k" $k 2 20000
    both damaged_$k decode
    if [ $# -gt 0 ]; then
        python3 -I "$here/mutate.py" "$work/cases/hurt_$k" "$work/cases/given" $k 1 10000
        both hurt_$k decode
    fi
done
python3 -I "$here/gen_files.py" "$work/cases/riff" 7 10000 riff
both riff decode
for w in sizes shrink half kitty sixel iterm noisy; do
    python3 -I "$here/gen_ops.py" "$work/cases/$w" $w 1 $([ $w = noisy ] && echo 400 || echo 3000)
    both $w ops
done
python3 -I "$here/gen_env.py" "$work/cases/env" 1 6000
both env choice
