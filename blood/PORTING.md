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
- `priv fn T.f` cannot be called from another file of the namespace, though a
  free `priv fn` can.
- Returning a `const` byte array from the arms of a `match` is refused as
  `view_escapes`. Pass each to a function that returns something owned.
- A helper that returns a slice of its parameter's field is refused too: slice
  where it is used.
- `.Some(x)` in one branch of an `if` has no type to go by: `Option.Some(x)`.
- A search loop is `let x = for .. { if .. { break true } } else { false }`.
- Regexes over text a document supplies: `regex`'s `pcre` and a port of
  fancy-regex do not agree on nested classes, `&&`, or where to give up.
- `blood test NAME` runs what matches; with no name it runs the workspace. A
  case stops at 30 s of wall time, which a busy machine can use up.

## Where the port differs on purpose

- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- `latex`: `\textcolor{#aébcd}{x}` panics the Rust reader, which cuts the color
  inside a character. Here the formula is refused, so its source is shown.
- `latex`: `\text a b` reads `a bb`, as in the Rust, which gives a text command
  with a bare argument the rest of its group. A run of them is quadratic, so
  past 128 MiB of text the formula is refused. The Rust builds it all.

- `grammar_engine`: an expression that will not compile never matches, and a
  grammar error leaves the line plain. syntect panics on the first. Neither came up
  with the bundled grammars in some 880,000 lines of comparison.
- `grammar_engine`: refuses named groups, conditionals, `\K`, `\G`, `\Z`,
  subroutine calls and case-insensitive back-references. No bundled grammar has
  them; a new one might.

## The grammar engine (`grammars/`)

- The program owns one `Highlighter` and lends it. `Highlighter.new()` unpacks
  only names and extensions. A language is unpacked when a block first asks for
  it, and an expression is compiled when it is first tried. Keep the value for
  the life of the program: a new one starts cold.
- `regex`, the Blood package, was tried on every expression in the grammars
  (3,639, over 76,419 searches). Its `pcre` refuses 18 that syntect uses and
  answers some searches differently for 41 more, with `\h`, `\H`, `\<` and `\>`
  respelled. Its `pike` has no look-around and refuses 1,150. So `regex_*.blood`
  port fancy-regex, with a matcher of their own under it.
- The backtrack limit is fancy-regex's 1,000,000, counted as it counts. The
  quick path skips places that cannot match and charges them at their worst; a
  search whose estimate passes the limit runs again, counting exactly. A change
  to the matcher must keep that estimate no lower than the true count.
- Parts without look-around or back-references run on the easy matcher, which
  remembers its failed states after 4,096 steps and so stays linear.
- syntect's oddities are kept, not Sublime's documented behavior. Read
  `state.blood` before "fixing" one.
- `src/data.blood` comes from `tools/convert.py`, which reads syntect's packdump
  and regex-syntax's tables; `--check` says whether it is current. Licenses are
  in `NOTICES`, which has to ship with the binary.
- The golden tests hold a small text and a random walk of the grammar for each
  language, with syntect's answers. They were recorded with a dumper that is not
  in the repo: it prints `ParseState::parse_line`'s operations, `highlight`'s
  tokens and fancy-regex's groups.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` | `cmark/` | to do: `md` gives no inline offsets |
| `core/layout/units.rs`, `mod.rs`, UAX #14 | `core/src/layout_*.blood` | to do |
| `core/hyphen` | `hyphen/` | done but for the `hyphenation_for(doc)` wrapper, which needs `document`; see `english.blood` |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | done but for the Markdown parser behind it: see below |
| `core/math.rs`, `pulldown-latex` | `latex/src/*.blood` | done, all tests but the `Document` halves of `math_spaces.rs` and `math_stack.rs` |
| `core/document.rs`, `html.rs` | | needs `cmark`, `latex` |
| `core/search.rs`, `source_filter.rs` | | needs `document` |
| `core/highlight.rs` | `core/src/highlight.blood` | done, all tests |
| `syntect` 5.3.0 (parsing), `fancy-regex` 0.16.2 | `grammars/` | done for the 75 bundled languages; see "The grammar engine" |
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
  runs over a stand-in parser and does not check the parsed structure.
- Every other test that parses the result is held to the Rust build's markdown,
  byte for byte (`diff_goldens_tests.blood`), and not to its `Document`.

`extended_autolinks`, `typed_urls` and `unsmartened` in `diff_links.blood` are
`document.rs`'s. That port should take them over, not write them again.

Known difference: a character new in Unicode 18.0 right before `http` or right
after `://` counts as a letter here and not in the Rust build.
