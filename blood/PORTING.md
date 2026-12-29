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
- A view taken from a parameter's field (`let s = r.s`) conflicts with a later
  `mut r` call. Write `r.s` at each use.
- If a function's result passes through a call whose closure captured a view
  parameter, even an `Option<u64>` counts as borrowing it, and callers are
  refused (`view_escapes`). `from {}` does not help. Write the loop out.
- An array of tuples takes no type from later use: annotate the `let`.
- A test that needs a clock or a file asks for it with `test_caps`; `caps`
  stays empty.
- `priv` names are shared by every file of a namespace, tests included.
- `text == other` compares; a `match` on a `str` needs a `_` arm.

## Where the port differs on purpose

- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- `latex`: `\textcolor{#aébcd}{x}` panics the Rust reader, which cuts the color
  inside a character. Here the formula is refused, so its source is shown.
- `latex`: `\text a b` reads `a bb`, as in the Rust, which gives a text command
  with a bare argument the rest of its group. A run of them is quadratic, so
  past 128 MiB of text the formula is refused. The Rust builds it all.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` | `cmark/` | to do: `md` gives no inline offsets |
| `core/layout/units.rs`, `mod.rs`, UAX #14 | `core/src/layout_*.blood` | to do |
| `core/hyphen` | `hyphen/` | to do |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | to do |
| `core/math.rs`, `pulldown-latex` | `latex/src/*.blood` | done, all tests but the `Document` halves of `math_spaces.rs` and `math_stack.rs` |
| `core/document.rs`, `html.rs` | | needs `cmark`, `latex` |
| `core/search.rs`, `source_filter.rs` | | needs `document` |
| `core/highlight.rs` (syntect) | | to do; `syntax` covers ten languages |
| `carrel-state` | | to do |
| `carrel` (terminal) | | to do |
| Mermaid (`merman`) | | to do; 176k lines, so try the `mermaid` package |
| `carrel-gtk` | | to do |
| packaging, CI | | to do |
