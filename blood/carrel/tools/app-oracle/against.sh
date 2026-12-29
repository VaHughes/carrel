#!/bin/sh
# Runs the Rust's own tests of its program, the five files listed below,
# against the Blood one: against.sh WORK, after build.sh WORK. Nothing in them is
# changed but the program they start. Those that need the full screen fail until
# it is ported. `against.sh WORK rust` runs them on the Rust program built there.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
work=$(cd "$1" && pwd)
program="$work/blood-carrel"
[ "${2:-}" = rust ] && program="$work/target/release/carrel"
# They read the repo's own files from where a crate of it stands.
top="$work/against" crate="$work/against/crates/carrel"
rm -rf "$top"
mkdir -p "$crate/tests" "$top/home"
ln -s "$repo/contrib" "$repo/README.md" "$top/"
ln -s "$repo/crates/carrel-core" "$repo/crates/carrel-state" "$top/crates/"
ln -s "$repo/crates/carrel/src" "$crate/src"
ln -s "$repo/crates/carrel/tests/corpus" "$crate/tests/corpus"
: > "$crate/empty.rs"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$repo/Cargo.toml" | head -n 1)
for t in stdin command_line input_edges terminal_output pty; do
    sed -e "s|env!(\"CARGO_BIN_EXE_carrel\")|\"$program\"|" -e "s|env!(\"CARGO_MANIFEST_DIR\")|\"$repo/crates/carrel\"|" \
        -e "s|include_str!(\"\.\./|include_str!(\"$repo/crates/carrel/|" \
        "$repo/crates/carrel/tests/$t.rs" > "$crate/tests/$t.rs"
done
cat > "$crate/Cargo.toml" <<END
[package]
name = "against"
version = "$version"
edition = "2024"
autobins = false
[lib]
path = "empty.rs"
[dev-dependencies]
carrel = { path = "$repo/crates/carrel" }
carrel-core = { path = "$repo/crates/carrel-core" }
carrel-state = { path = "$repo/crates/carrel-state" }
tempfile = "3"
image = { version = "0.25", default-features = false, features = ["png"] }
[workspace]
END
cp "$repo/Cargo.lock" "$crate/"
cd "$crate"
# As the tests of this repo are never to touch the reader's own folders.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$top/home" XDG_CONFIG_HOME="$top/home/config"
export XDG_STATE_HOME="$top/home/state" XDG_CACHE_HOME="$top/home/cache"
export CARGO_TARGET_DIR="$work/target"
cargo test --release --offline -j4 --no-fail-fast -- --test-threads=4
