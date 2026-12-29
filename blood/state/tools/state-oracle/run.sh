#!/bin/sh
# Compares the source filter, the HTML page and carrel-state's work on documents
# with the Rust: run.sh WORK [SEEDS], a scratch folder and how many times 50,000
# random documents and one random tree to try (default 4). Needs cargo and blood
# on PATH. `python3 -I golden.py WORK` then rewrites the committed golden tests.
#
# `WORK/target/release/dump MODE FILE.arc N` prints what the Rust says of case N,
# and `WORK/blood-dump` the same for Blood. Both are run with a home of their
# own, so that neither can reach the files of whoever runs this.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
other="$repo/blood/core/tools/document-oracle"
work=$(mkdir -p "$1/home" && cd "$1" && pwd)
seeds=${2:-4}

sh "$here/build.sh" "$work"
cd "$work"
failed=0
dump() { # MODE ARGS..
    for side in rust blood; do
        if [ $side = rust ]; then program=target/release/dump; else program=./blood-dump; fi
        HOME="$work/home" XDG_CONFIG_HOME="$work/home/config" XDG_STATE_HOME="$work/home/state" \
            XDG_CACHE_HOME="$work/home/cache" timeout 1800 $program "$@" > "out.$side" 2> "err.$side" || cat "err.$side"
    done
}
compare() { # MODE NAME
    dump "$1" "$2.arc"
    python3 -I "$other/compare.py" "$1 $2" out.rust out.blood || failed=1
}
filter() { # MODE NAME
    dump "$1" "$2.arc"
    python3 -I "$here/wider.py" "$1 $2" out.rust out.blood || failed=1
    grep -A2 '^MISS' err.blood || true
}
tree() { # MODE LIST ARGS..
    dump "$@"
    if cmp out.rust out.blood; then echo "$1: $(wc -l < out.rust) lines, same"; else failed=1; fi
}
python3 -I "$other/corpus.py" "$work" "$repo" files
for name in suite docs; do for mode in html tags; do compare $mode $name; done; done
filter filters suite
for seed in $(seq "$seeds"); do
    python3 -I "$other/corpus.py" "$work" "$repo" fuzz "$seed" 50000
    compare html "fuzz$seed"
    compare tags "fuzz$seed"
    filter filter "fuzz$seed"
    rm -f "fuzz$seed.arc"
    python3 -I "$here/trees.py" "$work" "$seed" 10000 500
    compare place places
    compare tags front
    tree titles tree.list
    tree links tree.list "$work/tree"
    tree grep tree.list "$work/tree" needle "x²" "and nee" -- café rust the Zz
    tree tagged tree.list "$work/tree"
done
exit $failed
