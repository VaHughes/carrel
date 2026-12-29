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
- No file embedding: put data in `r##".."##` constants written by a script.
- `const X = f()` runs at compile time and stops at 64 MiB. There are no lazy
  statics: build a table once in the program and lend it.
- `priv fn T.f` is visible in its own file only; tests need a free function.
- Array lengths are written as numbers, not constants.
- `std.text.trim` strips ASCII white space only. `lower` maps one character to
  one (`İ` differs from Rust). `eq_fold` folds Unicode (`ſ` equals `s`).
- Unicode tables are 18.0, newer than this Rust's, so `is_alphabetic` accepts
  more code points.
- `for x in s[a..b].split(..)` inside a loop can fail with `view_escapes`; own
  the text first.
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
- `std.text` is Unicode 18 with width rules of its own. Against `unicode-width`
  0.2.2 it measures 1,222 single characters differently, and it splits some
  clusters elsewhere than `unicode-segmentation` 1.13.3. Text measuring goes
  through `width`, `grapheme` and `linebreak` in `core`, never `std.text`.
- `std.text.Char` is not `u32`: wrap with `std.text.Char(n)`; it widens back.
- A callback that is handed slices must take `view str`, not `str`, and so must
  the function passing its own text on: `str` fails with `view_escapes`.
  Wrap a named function to pass it: `{ g => cluster_width(g) }`.
- A closure moves the closure parameters it captures. Two closures of one call
  cannot share one (hence `pack_asking`), and a loop body cannot capture one
  twice (`UseUninit`): move the body to a function (hence `wrap_line`).
- `@derive(Copy)` needs it on every field's type, enums included.
- `let n = 0` followed only by `n += 1` has no type: write `let n: u32 = 0`.
- `[u8; N]` constants of 30,000 entries compile fast and index in place.
- `??` handles a failing call as well as an `Option`.
- **A slice that cuts a character traps at run time**, in `s[a..b]` as in Rust,
  and std has few functions that take any offset. To look for ASCII, compare
  bytes with `s.byte(i)` or `s.matches_at(i, "..")`; before slicing at an offset
  you computed, ask `s.is_char_boundary(i)`. Fuzz with wide characters: both
  times this happened in `diagrams`, only generated text found it.
- `0u64..7` gives a range its type; `0.to_u64()..7` does not.
- `Vec.pop()` and `Vec.remove()` fail with `NotFound`. To drop the last, use
  `truncate(len - 1)`; to drop by a test, `retain`.
- A `BTreeSet` is not iterated: `for x in set.to_vec_cloned()`.
- `[x]` with no type is a fixed array: annotate the `let` for a `Vec`. A fixed
  array does not pass as a `view [str]`: lend its `.to_vec()`.
- `try f()` as a `Result` holds one failure type. For a call with several,
  `let x: Option<T> = try f()` drops them all.
- `return f()` with a call that can fail must be `return f()?`.
- `catch` arms for a failure that the callee cannot raise are refused.
- `[a ?? "", ..]` borrows from `a` for as long as the array lives: write
  `(a ?? "").clone()`.
- `if`/`else` arms that mix a `view str` and a `str` need views on both sides.
- A closure kept in a `let` or a `fn(T) -> R` parameter captures nothing. Write
  the parameter `f: T -> R` to accept one that does.
- `==` on an enum needs `@derive(Eq)`; matching needs nothing.
- `std.text.fmt_f64_fixed_ties_even(x, n)` prints as Rust's `{:.n}`.

## Where the port differs on purpose

- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- `latex`: `\textcolor{#aébcd}{x}` panics the Rust reader, which cuts the color
  inside a character. Here the formula is refused, so its source is shown.
- `latex`: `\text a b` reads `a bb`, as in the Rust, which gives a text command
  with a bare argument the rest of its group. A run of them is quadratic, so
  past 128 MiB of text the formula is refused. The Rust builds it all.

- `diagrams`: Blood's `mermaid` package was tried first. It reads 485 of the
  1,052 sample diagrams that Rust draws, and none of ten of the kinds, and it
  lays out in pixels. So the parts of merman-core and merman-ascii that draw text
  are ported, with parsers written by hand. Colors are dropped: Rust asks
  merman for plain text.
- `diagrams`: these Gantt charts hang the Rust renderer or hold it for seconds,
  and do not here: a `dateFormat` of dozens of `D` and `M`, one of thousands of
  nested fields, and a task that spans thousands of years with days off. Past
  5 million days a task with days off is refused as too large.
- `diagrams`: subgraphs or states that hold each other's nodes can keep Rust
  busy for minutes, which only its time budget ends. Here three limits do
  (`MAX_CLEARING_WORK`, `MAX_ROUTING_GRID`, `MAX_ROUTING_WORK`), set past what
  Rust draws in its 5 seconds, so nothing the reader shows is lost.
- `diagrams`: the front matter of a diagram is read by a small YAML parser.
  Anchors, aliases, tags, `|` and `>` text inside `[..]` or `{..}`, and tabs in
  the indentation are refused, so such a diagram stays source. Nor are
  `dompurifyConfig` overrides read, and a color in `themeVariables` that Rust
  cannot read refuses the diagram there and not here.
- `diagrams`: a state that is named before the group of that name opens, or a
  group inside itself, is drawn by Rust in an order that changes from one run
  to the next. Here it is always one of those. A least value of `-0` in an
  `xychart` may be shown as `0` or `-0`.
- `diagrams`: some of merman's flaws are kept, since the art is to be the same.
  `#35;` in a class or an entity shows as `ﬂ°°35¶ß`, and an `accDescr {` that
  never closes drops the rest of an `xychart` unsaid.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` | `cmark/` | to do: `md` gives no inline offsets |
| `unicode-linebreak` 0.1.5, `unicode-segmentation` 1.13.3 (clusters), `unicode-width` 0.2.2 | `core/src/{linebreak,grapheme,width}.blood` | done; tables from `scripts/gen_unicode_tables.py` |
| `core/layout/units.rs` | `core/src/layout_units.blood` | done, all tests; dividing a word is the caller's closures |
| `core/layout/mod.rs` | `core/src/layout_{width,wrap}.blood` | `wrap_slice` and below done; see "Layout, waiting for `document`" |
| `document.rs`: `meta_split` | `core/src/meta.blood` | done, its test too |
| `core/hyphen` | `hyphen/` | done but for the `hyphenation_for(doc)` wrapper, which needs `document`; see `english.blood` |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | done but for the parser behind it: see below |
| `core/math.rs`, `pulldown-latex` | `latex/src/*.blood` | done, all tests but the `Document` halves of `math_spaces.rs` and `math_stack.rs` |
| `core/document.rs`, `html.rs` | | needs `cmark`, `latex` |
| `core/search.rs`, `source_filter.rs` | | needs `document` |
| `core/highlight.rs` (syntect) | | to do; `syntax` covers ten languages |
| `carrel-state` | | to do |
| `carrel` (terminal) | | to do |
| Mermaid (`merman`, `merman-core`, `merman-ascii` 0.8.0-alpha.5) | `diagrams/src/*.blood` | done, all 14 kinds of diagram; see `diagrams/tools/oracle/run.sh` |
| `carrel/diagrams.rs` | `diagrams/src/{art,limits}.blood` | the limits and their tests done; `plan`, the worker, the time budget and what one document may ask for wait for the reader |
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

## Layout, waiting for `document`

- `chunk_count`, `chunk_offsets`, `wrap_chunk`, `wrap_range`, `wrap`,
  `wrap_with`, `wrap_divided`: the walks over a block. Each picks a `Slice` and
  calls `wrap_slice`.
- `soft_breaks`: which blocks may divide words at all (`divisible_kind`), and
  the `fixed` closure over a block's inline runs of code, math, superscript and
  subscript. `meta_value_col`: a card's value column.
- Tests that need a parse: `only_running_prose_is_divided`,
  `fill_is_wrap_with_exactly`,
  `wrap_range_of_an_empty_or_whitespace_range_emits_nothing`, and the property
  `search_results_survive_reflow`, which needs `search` too. The card tests,
  `names_are_never_divided` and `a_declared_language_reaches_only_running_prose`
  run on raw text here; repeat them through a parsed document.

`core/tools/layout-oracle/run.sh WORK` compares this layer with the Rust, and
`golden.py WORK` rewrites the golden tests from it.
