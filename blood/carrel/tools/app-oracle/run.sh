#!/bin/sh
# Compares the terminal app's pure layers and its command line with the Rust:
# run.sh WORK [SEEDS], a scratch folder and how many times 20,000 random
# documents to lay out (default 2); ten times as often, 700 scripts of keys and
# clicks to play. Needs cargo, blood and python3 on PATH.
# Leaves both programs, the cases and the answers in WORK; `python3 -I
# golden.py WORK` then rewrites the committed golden tests.
#
# `WORK/target/release/appdump MODE FILE.arc N` prints what the Rust says of
# case N, and `WORK/blood-dump` the same for Blood.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)
seeds=${2:-2}

"$here/build.sh" "$work"
cd "$work"
corpus="$repo/blood/core/tools/document-oracle/corpus.py"
[ -f docs.arc ] || python3 -I "$corpus" "$work" "$repo" files
failed=0
compare() { # MODE NAME
    timeout 3000 target/release/appdump "$1" "$2.arc" > "$2.$1.rust"
    timeout 3000 ./blood-dump "$1" "$2.arc" > "$2.$1.blood" || true
    python3 -I "$repo/blood/core/tools/document-oracle/compare.py" "$1 $2" "$2.$1.rust" "$2.$1.blood" || failed=1
}
target/release/appdump keys > keys.rust
./blood-dump keys > keys.blood
python3 -I "$here/compare_keys.py" keys.rust keys.blood || failed=1
for name in suite docs made_up gitmut; do
    compare layout $name
    compare text $name
done
for seed in $(seq "$seeds"); do
    [ -f "fuzz$seed.arc" ] || python3 -I "$corpus" "$work" "$repo" fuzz "$seed" 20000
    compare layout "fuzz$seed"
    compare text "fuzz$seed"
done
for seed in $(seq "$((seeds * 10))"); do
    python3 -I "$here/scripts.py" "$work" "$seed" 700 suite.arc docs.arc
    python3 -B "$here/compare_app.py" "$work" "app$seed.arc" && rm "app$seed.arc" || failed=1
done
# Every step of these is drawn: all cells, the links and the places to click.
for seed in $(seq "$((seeds * 5))"); do
    FRAMES=1 python3 -I "$here/scripts.py" "$work" "$seed" 5000 suite.arc docs.arc
    python3 -B "$here/compare_app.py" "$work" "frame$seed.arc" && rm "frame$seed.arc" || failed=1
done
python3 -I "$here/compare_cli.py" "$work" || failed=1
exit $failed
