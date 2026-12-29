#!/bin/sh
# Regenerates src/golden_tests.blood from the Rust `hyphen` module, which must
# still be in the tree. The words come partly from this system's translation
# catalogs and cracklib, so another machine picks other cases.
set -eu
cd "$(dirname "$0")"
R=../../../../crates/carrel-core/src/hyphen
mkdir -p src/hyphen
cp $R/*.txt src/hyphen/
cat $R/mod.rs src/dump.rs > src/hyphen/mod.rs
cargo build --release --quiet
python3 words.py
./target/release/hyphen-oracle words < words.tsv > words.rust
python3 golden.py
