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
- Rust's `trim` and `split_whitespace` know Unicode space; `std.text`'s know
  ASCII only. `std.text.is_whitespace` agrees with Rust's for every character.
- `std.text.lines` drops a bare `\r` that ends the text; Rust's `lines` keeps it.
- Std's Unicode is 18.0, Rust 1.98's and unicode-segmentation's 17.0. So
  `is_alphanumeric` is true of 12,833 more characters, all new in 18.0.
- Std has graphemes but no word boundaries: use `carrel_core.diff.word_bounds`.
- `$` in a string interpolates: write `$$`. `const` is not allowed in a function.
- A slice pushed into a list the caller owns is refused as `view_escapes` until
  the parameter is a `view str` and the push is `.to_owned()`. A slice of a
  `str` where an owned one is wanted takes `.clone()`.
- Two closures of one call may not both change the same local.
- A workspace member may not be a symlink.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` | `cmark/` | to do: `md` gives no inline offsets |
| `core/layout/units.rs`, `mod.rs`, UAX #14 | `core/src/layout_*.blood` | to do |
| `core/hyphen` | `hyphen/` | to do |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | done but for the parser behind it: see below |
| `core/math.rs`, `pulldown-latex` | `latex/` | to do |
| `core/document.rs`, `html.rs` | | needs `cmark`, `latex` |
| `core/search.rs`, `source_filter.rs` | | needs `document` |
| `core/highlight.rs` (syntect) | | to do; `syntax` covers ten languages |
| `carrel-state` | | to do |
| `carrel` (terminal) | | to do |
| Mermaid (`merman`) | | to do; 176k lines, so try the `mermaid` package |
| `carrel-gtk` | | to do |
| packaging, CI | | to do |

## Diffs: what waits for the parser

`to_markdown(src, events, definitions)` takes what `document` will give it as
two closures: `events` is `document::body_events`, reduced to `Seen`s, and
`definitions` is `document::reference_definitions`. The tests replay the Rust
parser's recorded answers (`diff_answers_tests.blood`). When `document` is
ported, pass it in, drop that file, and port what these Rust tests assert about
the parsed `Document`. Until then:

- Not ported at all: `only_the_headings_it_wrote`,
  `a_50kb_message_settles_in_well_under_a_second`,
  `an_empty_label_wikilink_does_not_duplicate_text`,
  `a_bare_url_shows_as_typed_and_drops_a_closing_quote`,
  `every_other_wikilink_reads_as_before`. The last three test `document` alone.
- Half ported: `a_diffstat_under_any_message_is_fenced_and_changes_nothing_else`
  runs over a stand-in parser and does not check the parsed structure;
  `a_diff_fence_classifies_whole_lines_not_just_the_sigils` and the `diff_words`
  tests run over syntect's recorded tokens.
- Every other test that parses the result is held to the Rust build's markdown,
  byte for byte (`diff_goldens_tests.blood`), and not to its `Document`.

`extended_autolinks`, `typed_urls` and `unsmartened` in `diff_links.blood` are
`document.rs`'s; `Token` and `TokenKind` in `diff_words.blood` are
`highlight.rs`'s. Those ports should take them over, not write them again.

Known difference: a character new in Unicode 18.0 right before `http` or right
after `://` counts as a letter here and not in the Rust build.
