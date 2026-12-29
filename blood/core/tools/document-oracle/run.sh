#!/bin/sh
# Compares the Blood document with the Rust: run.sh WORK [SEEDS], a scratch
# folder and how many times 50,000 random documents to try (default 4).
# Needs cargo and blood on PATH. Leaves both dumpers and the inputs in WORK;
# `python3 -I golden.py WORK` then rewrites the committed golden tests.
#
# `WORK/target/release/dump MODE FILE.arc N` prints what the Rust says of case
# N, and `WORK/blood-dump` the same for Blood.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(mkdir -p "$1" && cd "$1" && pwd)
seeds=${2:-4}

rm -rf "$work/rust" "$work/blood"
mkdir -p "$work/rust/crates" "$work/rust/dump" "$work/blood"
cp -r "$repo/crates/carrel-core" "$work/rust/crates/"
cp "$repo/Cargo.toml" "$repo/Cargo.lock" "$repo/README.md" "$work/rust/"
cp -r "$here/src" "$here/Cargo.toml" "$work/rust/dump/"
python3 -I "$here/expose.py" "$work/rust"
(cd "$work/rust" && CARGO_TARGET_DIR="$work/target" cargo build --release --offline -p dump)

for member in core cmark latex hyphen grammars; do cp -r "$repo/blood/$member" "$work/blood/"; done
# The one test file both sides need: what writes a document out.
mv "$work/blood/core/src/describe_tests.blood" "$work/blood/describe"
rm -rf "$work/blood/core/tools" "$work/blood/core/src/"*_tests.blood
mv "$work/blood/describe" "$work/blood/core/src/describe.blood"
cp -r "$here/blood-dump" "$work/blood/dump"
cp "$repo/blood/package.lock" "$work/blood/"
echo 'Workspace { members: ["core", "cmark", "latex", "hyphen", "grammars", "dump"] }' > "$work/blood/workspace.blood"
(cd "$work/blood" && blood build dump.main -o "$work/blood-dump")

cd "$work"
failed=0
compare() { # MODE NAME
    timeout 1800 target/release/dump "$1" "$2.arc" > "$2.$1.rust"
    timeout 1800 ./blood-dump "$1" "$2.arc" > "$2.$1.blood" || true
    python3 -I "$here/compare.py" "$1 $2" "$2.$1.rust" "$2.$1.blood" || failed=1
}
python3 -I "$here/corpus.py" "$work" "$repo" files
for name in suite docs; do for mode in doc tokens; do compare $mode $name; done; done
for mode in rows find; do compare $mode suite; done
for name in git gitmut; do for mode in md mdoc; do compare $mode $name; done; done
for seed in $(seq "$seeds"); do
    python3 -I "$here/corpus.py" "$work" "$repo" fuzz "$seed" 50000
    compare doc "fuzz$seed"
    if [ "$seed" -gt 1 ]; then rm -f "fuzz$seed."*; fi
done
for mode in rows find tokens; do compare $mode fuzz1; done
target/release/dump scalars > scalars.rust
timeout 1800 ./blood-dump scalars scalars.rust > scalars.blood
python3 -I - << 'END'
rust, blood = (open(f"scalars.{x}").read().split("\n") for x in ("rust", "blood"))
bad = [a[:12] for a, b in zip(rust, blood) if a != b]
print(f"search for every character: {len(rust) - 1} cases, {len(bad)} differ {bad[:12]}")
END
exit $failed
