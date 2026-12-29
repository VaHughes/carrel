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
- `try f() is .Ok(_)` does not parse: write `let .Ok(x) = try f() else {..}`, a
  `match`, or `(try f()).is_ok()`. `try` holds one failure type only.
- Only `main`, a test, or a package with an `ffi:` entry can `provide` a C
  service. A library names what it needs in a `pub bundle` and offers a
  `pub layer`; a program using that layer needs `ffi: Ffi { symbols: [] }` and
  `allow_ffi: true` on the dependency.
- `std.sys.Env` cannot be read on another thread: read it before spawning.
  `std.sys.Thread` is linear and cannot be detached: every one is joined.
- `Vec.pop`, `insert` and `remove` fail with `NotFound`; they give no `Option`.
- A `const` array of `str` pairs is refused: use a function returning a `Vec`.
  A tuple literal of numbers needs its type written out.
- A local named like a namespace (`path`) hides it.
- `std.sys.Env.arg(0)` is the first argument, not the program.
- Lint `sleep_in_test` cannot be silenced. Two lock tests in `state` really
  sleep, to show that a save waits: those two warnings are the only ones allowed.
- `blood pkg fetch` once per checkout, for `verify`, which only tests use.
- A path dependency must be a member of a workspace at a common ancestor.
- There is no `use`: write full names (`std.bytes.Bytes`).
- A struct update goes last: `Style { fg: x, ..s }`.
- `.None` and `[]` in one branch of an `if` do not take their type from the
  other: annotate the `let`, and build the array as a `Vec`.
- Wrapping arithmetic is `a.wrapping_mul(b)` or `@overflow(wrap)` on the
  function; there is no `*%`.
- `Bytes` has `push_str`, `push_byte` and `push_bytes`, but no `push`.
- A test takes no `fails` clause, and `?` works in it anyway. There is no
  `panic`: `assert`, then `??` with a stand-in.
- Do not derive `Clone`; plain types have it. `Copy` over 64 bytes is a lint.
- `"$k"` on an enum prints `Key.Esc`, type and all.
- A `linear struct` must be consumed on every path out, `?` included; take it
  apart with `let S { a, b, .. } = move s`.
- `std.sys.Signal` has no `WINCH`: poll the size.
- A trap skips `defer`. `std.os.ExitCleanup` is what puts the terminal back on
  a trap, a crash or a signal. The library asks `needs { std.os.ExitCleanup }`,
  and the **program's own package must say `ffi: Ffi {}`**.
- `ExitCleanup` handles SIGQUIT by dying of it, which leaves a core file, so
  `term` takes that signal through `std.sys.Signals`.
- A `std.sync.Channel` closes for good when its last `Sink` goes, and a later
  `send` or `try_recv` says so only in its result. Whoever owns a channel whose
  senders come and go keeps a sink too (`carrel_gtk.Crew`).
- C calls back only into a `@c_fn` function without `needs`; it may open the
  `ffi` layer itself. Its address comes from a `@c_symbol` in an extern service.
- C keeps a Blood value by number: `std.hot.box_new` and, in the destroy notify,
  `try_box_drop`. A closure, or a struct holding one, cannot be put there: keep
  data and interpret it.
- In an extern service a pointer that may be NULL is an `Option`; a NULL for a
  plain type traps. `mut x: T` is `T *`, `s: S` of a `@repr(C)` struct is
  `const S *`, and `...name: T` is the variadic part.
- `std.Unsafe` opens only in `main`, a test or a `@c_fn`. A library that must
  copy raw memory binds `memcpy` over a `@repr(C)` struct instead.
- Threads need `std.sys.Threads.Live` provided by name, which brings the clock.
  Provide nothing inside a thread's closure: mark the service `shareable`.
- A method named `copy` on a linear struct is refused as `not_built_yet`.
- `blood build --asan` works, C libraries and all.

## Shared state (`state/`)

- Both builds share a user's files. After changing `state/`, regenerate nothing
  by hand: `files_golden`, `ignore_golden` and `literal_golden` tests hold what
  Rust answered.
- Paths are bytes. Files go through `std.os.Libc` and three C calls of our own
  (`realpath`, `readlink`, `getpid`), because `std.sys.Fs` takes some paths as
  text and has neither the lock's flags nor a non-blocking open.
- The `walk` package was not used: `ignore.blood` ports the rules of the Rust
  crates `ignore` and `globset`.
- Left out on purpose: the loaders of single config keys (`load_all_in` has
  them all), and `save_theme(name)` and `save_cache(root)`, which write to the
  real folders without the caller naming one.
- A walk on another thread (`scan.Walking`) must be ended, and ending waits for
  the folder being read. Rust drops the receiver and does not wait.
- The user's global git ignore file applies, as it does in the Rust, whose
  comment in `scan.rs` says otherwise. Taking it out means `gitglobal.blood`.
- A FIFO named `.gitignore` hangs the Rust walk; here it is passed over.
- One known difference: a bad rule in an ignore file above the root counts as
  one unreadable entry in Rust and as none here. The files found are the same.
- Letter case follows Unicode 17.0, as Rust 1.97 has it, not Blood's 18.0. When
  the Rust side moves on, change `cased.blood` with it.

## Where the port differs on purpose

- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- `latex`: `\textcolor{#aébcd}{x}` panics the Rust reader, which cuts the color
  inside a character. Here the formula is refused, so its source is shown.
- `latex`: `\text a b` reads `a bb`, as in the Rust, which gives a text command
  with a bare argument the rest of its group. A run of them is quadratic, so
  past 128 MiB of text the formula is refused. The Rust builds it all.

- `term`: SIGTERM, SIGHUP and SIGINT put the terminal back and then kill the
  program, so a parent sees the signal. The Rust catches them and exits with
  128 + n. A shell shows the same number for both.
- `term`: leaving always ends a synchronized update (`?2026l`). The Rust sends
  that on signals only; a terminal ignores it when none is open.
- `term`: the size is asked for every 50 ms, for want of SIGWINCH.
- `term`: 20 capitals new in Unicode 18.0 carry SHIFT when typed.
- `term`: focus reports, lock states and the terminal's answers to queries are
  dropped by the decoder. crossterm reports them, and carrel ignores them.
- `term`: `NO_COLOR` does not change the bytes of a color. crossterm writes
  `ESC [ ; m` then, which resets every attribute, but carrel's monochrome
  styles have no color to send.
- `term`: a wide character hanging over the end of the last row is skipped
  where ratatui's diff panics.
- `carrel.theme`: the palette in use is a value, `Theme`, and not three
  globals. The event loop owns it and lends it to the painter.

## The terminal layer

`term` is our own, a port of the parts of ratatui 0.30.2 and crossterm 0.29.0
that carrel uses. Nothing at hand had the behavior:

| | Blood's `terminal` and `tui` | `batatui` 0.1.1 | `term` |
|---|---|---|---|
| Widths | `ui.tokens` and `std.text`: 1,222 characters differ | `std.text` | `core`'s |
| Diff | its own encoder and scroll bands | ratatui's, without `Skip` and `ForcedWidth` | ratatui's |
| Emoji width can be forced | no | no | yes |
| Mode 2026, OSC 8 after the draw | its own scheme | no | as in the Rust |
| Key modifiers | another model, kitty probe | none | crossterm's |
| UTF-8 split between reads | yes | broken | yes |
| Keys from `/dev/tty`, put back on signals | yes, handed the descriptor | no | yes |
| Asks for | `.Env`, 27 C symbols | `ffi` | no capability, no `ffi` |
| Stability | pre-alpha, changes often | a week old, for Blood 0.0.19 | ours |

- `Screen` is the double buffer: `begin`, paint into `frame`, `finish`. It
  only makes bytes, so tests read `screen.shown()` and need no terminal, as
  with `TestBackend`.
- `Decoder` turns bytes into events, whatever the reads were cut into.
- `Session` holds the terminal. `wait` says `Events`, `Resumed` (clear the
  `Screen` and paint again) or `Leave(status)`.
- A resume after Ctrl-Z comes from `std.os.term_exit_take_resumed`, which
  remembers it. `Poller.was_interrupted` missed it in 4 runs of 9 on a busy
  machine, and the screen stayed blank.

`carrel/tools/oracle/run.sh WORK` compares it, the math art and the themes with
the Rust, and `golden.py WORK` rewrites the golden tests. `term/tools/smoke/run.sh
WORK` runs a small program on a real pseudo-terminal and checks that every way
out gives the terminal back.

## The terminal app, waiting for `document`

- `carrel.theme.Token` and `Alert` stand in for `carrel_core`'s `TokenKind` and
  `AlertKind`, variant for variant. To rejoin: delete the enum and name the core
  type in the signature of `Theme.token` (and `Theme.alert`). The `match`es name
  only variants and stay as they are. The tests' lists in `oracle_tests.blood`
  need the new type name too.
- `Theme.inline` takes the bits of `carrel_core::Style`; the constants beside it
  should become the core's.
- `carrel.omarchy.read` takes the file's bytes. The caller finds the file and
  reads it with `carrel_state`'s `read_regular`.
- `math_art`, `omarchy` and `trim` must not name `term`, which is rule 6 of
  docs/ARCHITECTURE.md. Nothing checks that yet: `check-discipline.sh` reads
  only the Rust.
- `theme_switching.rs`: its three looks at a drawn frame need `App` and
  `render`. The rest is ported. `tests/math.rs` needs `App` as well.

## The desktop reader

`carrel_gtk` stands on `gtk`, our own bindings to GTK 4 and WebKitGTK 6. Blood's
`ui` packages draw their own windows and have no web view. The one third-party
binding, `blood-gtk`, has no WebKit, wants Blood 0.0.26 and 150 KB of C, and
drops events past 1,024.

- `gtk/tools/symbols.txt` names each C function used; `gen_bindings.py` writes
  `raw.blood` from the installed GIR files. There is no C of our own.
  `layout_check.c` has a C compiler confirm what is declared by hand.
- `Obj`, a C address, can be made in `gtk` only. A program holds `Id`s, which
  carry the turn of their slot: one used after its object went is a trap, never
  a read of freed memory.
- A `Scope` is a window and all in it. Ending it disconnects handlers, stops
  timers, calls off dialogs and drops the references. Dialogs come first and
  are waited for: GTK destroys one twice if its window goes before its answer.
- No code of the program runs inside a C callback. Callbacks put an `Event` in a
  queue and `Ui.next` hands them over. What must be answered at once is data the
  callback reads: the `Gate` of a web view, `KeyRule`s, layouts (`Plan`) and
  drawings (`Stroke`, `Layer`).
- `gtk.decide` is the whole navigation policy, and it is pure. It allows the one
  load the program just asked for, once, and refuses the rest.
- Only `gtk.wake` may be called off the first thread. The compiler does not hold
  a worker to that: `Ui` is not `shareable`, but a worker given `gtk.Toolkit`
  could call the raw functions that take no `Obj`.
- `page.blood` stands in for the core's document, HTML and search. When
  `document` lands, drop it, and take `Place`s for the reload and for the
  positions file, neither of which it can give.
- Fonts and icons are read from `$CARREL_GTK_DATA` or `share/carrel-gtk`. The
  Rust carries them inside; a base64 constant of all the fonts builds in 2 s.

Two programs try it, on an X server and a D-Bus session of their own:
`gtk/tools/probe/probe.py FOLDER [ROUNDS]` (what a page can reach, what is left
of windows made and thrown away, a stale handle) and
`carrel_gtk/tools/window.py BINARY FOLDER [SHOTS]` (the reader, by keys and
clicks). `tools/headless.py` is what keeps them off the real desktop. Both
run on X11. On Wayland it was tried once by hand, under a headless `sway`:
reload, find, the drawer, a link and the clipboard work; no pointer was tried.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` 0.13.6 | `cmark/` | done, for the options Carrel uses; not the HTML writer, heading attributes, old footnotes or the broken-link callback (nor their tests) |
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
| `carrel-state`: intent, text, fuzzy, clip, config | `state/` | done, all tests |
| `carrel-state`: state, marginalia, wiki, scan, links | `state/` | done but for what takes a `Document`: `block_hash`, `Place::of/kept/resolve`, `found`, titles, fragments, backlinks |
| `carrel-state`: grep, tags | | needs `document` |
| `ratatui` 0.30.2, `crossterm` 0.29.0 | `term/` | what carrel uses is done; see "The terminal layer" |
| `carrel/math_art.rs` | `carrel/src/math_art.blood` | done, all tests |
| `carrel/theme.rs` | `carrel/src/{theme,palettes}.blood` | done but for the frame checks of `theme_switching.rs`; palettes from `carrel/tools/gen_palettes.py` |
| `carrel/omarchy.rs` | `carrel/src/omarchy.blood` | done but for finding and reading the file |
| `carrel` (terminal), the rest | | to do |
| Mermaid (`merman`) | | to do; 176k lines, so try the `mermaid` package |
| `carrel-gtk`: window, page, find, links, dialogs, reload, outline, lamp, zoom, keys, `motion`, `look` | `gtk/`, `carrel_gtk/` | proven on a stand-in document; see "The desktop reader" |
| `carrel-gtk`: home page, folder tree (`room`, `desk`, `tree`, `library`), menus, `positions`, light from the lamp, card motion | | to do |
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
