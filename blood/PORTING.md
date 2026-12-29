# Porting Carrel to Blood

Goal: the whole project in Blood. The Rust tree is the reference until the
Blood build matches it; nothing in Rust is deleted before then.

Blood is pre-alpha. This port is written against 0.0.25.

## Rules

1. Behavior comes from the Rust source, read, never guessed. Port a module's
   tests with it, all of them, and say in the ledger if one could not be.
2. The invariant holds: positions are `u32` byte offsets into the display text.
   No row, column or width is stored in `core`, and `core` has `caps: []`.
3. Prefer a Blood package only where its behavior matches the Rust dependency.
   Otherwise port the dependency, with its license notice.
4. Generated tables come from a committed script, never typed by hand.
5. A module is done when its tests pass, `blood check` is clean and
   `blood lint` adds no warning. Compare with the Rust output where there is any.
6. Never weaken or skip a test to get a pass. Record the gap here.

## Blood notes

- `region` is a keyword. Closures are `{ a, b => .. }`, with no types.
- Closures passed down cannot be stored and cannot name failures.
- Rust's saturating arithmetic must be written out: `+` and `-` trap.
- Integer conversions wrap silently, so clamp first.
- `"$x"` and `"${a.b}"` insert text; `"{x}"` is text as it stands and no one
  warns. A dollar is `$$`.
- A method on a `priv struct` is found only in the struct's own file, and
  `priv fn T.method` is refused elsewhere too. Leave `priv` off both when
  another file calls it.
- A block's last expression is its value, so a function without `->` that ends
  in a call returning something is refused: write `let _ = ..`.
- `decode_char(..).c` is a `std.text.Char`. Write `let c: u32 = d.c` before
  doing arithmetic on it.
- A `str` made in a function from a view may be taken to borrow it. `from {}`
  after the return type says that it does not.
- Offsets inside `cmark` are `u64`, and `u32` in what it returns. The text is
  passed beside the parser's state, not stored in it, so that views of it and
  changes to the state do not meet.
- `Map` is not seeded, so an author can pick keys that collide. Use
  `std.BTreeMap` for keys that come from a document.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` 0.13.6 | `cmark/` | done, for the options Carrel uses; not the HTML writer, heading attributes, old footnotes or the broken-link callback (nor their tests) |
| `core/layout/units.rs`, `mod.rs`, UAX #14 | `core/src/layout_*.blood` | to do |
| `core/hyphen` | `hyphen/` | to do |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | to do |
| `core/math.rs`, `pulldown-latex` | `latex/` | to do |
| `core/document.rs`, `html.rs` | | needs `cmark`, `latex` |
| `core/search.rs`, `source_filter.rs` | | needs `document` |
| `core/highlight.rs` (syntect) | | to do; `syntax` covers ten languages |
| `carrel-state` | | to do |
| `carrel` (terminal) | | to do |
| Mermaid (`merman`) | | to do; 176k lines, so try the `mermaid` package |
| `carrel-gtk` | | to do |
| packaging, CI | | to do |
