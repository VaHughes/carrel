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
  refused (`view_escapes`). `from {}` does not help. Take the text as `view str`
  rather than `str`, or write the loop out.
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
- There is no `if let`: `if x is .Some(v) && ..`. A closure of no arguments is
  `{ => expr }`, and `return` in a closure leaves the closure.
- A closure parameter may forward a failure (`() -> T fails E`) but not name one.
  Have it return a `Result`.
- A `catch` arm is one expression. For more, `match try f() { .Ok(x) => .., .Err(e) => .. }`.
- After `errdefer close(move x)`, `x` cannot be moved again. Write
  `let .Ok(p) = try f() else { close; return }`.
- `for x in list` lends `x`: a `str` element takes `.clone()` to go in an array.
- `provide` of a layer that needs C stands only in `main` or a test, so a test
  helper `needs` the service and the test provides it. A layer that needs another
  cannot share a `provide` with it, and one service may not come twice:
  `RealDisk` brings a clock, so it cannot stand beside `std.sys.Host`.
- An `extern` C symbol must be listed in the package's `ffi`, and a test that
  starts a thread asks for `test_caps: [.Scheduler]`.
- `std.sys.IoError` keeps a kind and loses `errno`. `carrel_state.os_fault` has
  the words.
- `"""` strings start after the newline and lose the closing line's indentation
  and the last newline. They still need `\\` and `$$`.
- Beside a `main`, lint `unwired_export` fires for every `pub` function that only
  tests call, whether or not the package names an `entry`.
- `std.sys.Stdio.Capture` and `std.sys.Env.Test` let a test run a whole command.
- `blood profile` wants `perf`. `blood build --symbols` keeps the names for any
  other sampler.
- A `str` is always valid UTF-8, so `core.text.scalar_at` skips the check of
  `decode_char`, a quarter of the time of laying out text that is not ASCII.
- `blood test NAME` runs what matches; with no name it runs the workspace. A
  case stops at 30 s of wall time, which a busy machine can use up.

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

- A method that returns part of its argument says so: `-> [T] from { doc }`.
- `partition_point` is on slices: `v[..].partition_point({ x => .. })`.
- `if c { Option.None } else { .Some(x) }` has no type. Annotate the `let`; and
  for a value lent by reference, pass `.None` or `.Some(x)` at each call.
- `for i in 0..n` counts in `u64` unless a bound says otherwise: `0u16..n`.
- A `let` may name a constant of a type: `pub const Style.CODE: Style = ..`.
- `regex.ucd.general_ranges` and its like give `hi` as the first character past
  the range, not the last one in it.
- `buf<T>`, which `regex` returns, is no slice and no `for` walks it: index it.
- A slow copy hides well: `text[a..b].clone()` in a check made once for each
  opener is quadratic. Time each new pass on a file that is all openers.

## Where the port differs on purpose

- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- `latex`: `\textcolor{#aébcd}{x}` panics the Rust reader, which cuts the color
  inside a character. Here the formula is refused, so its source is shown.
- `latex`: `\text a b` reads `a bb`, as in the Rust, which gives a text command
  with a bare argument the rest of its group. A run of them is quadratic, so
  past 128 MiB of text the formula is refused. The Rust builds it all.
- `document`: 65,535 cells is the deepest indent. The Rust adds with `+=`, so
  quotes nested past it wrap to nothing in a release build and panic in debug.
- `search` runs on Blood's `regex` with `(?i)` for the case. Every character as
  a needle finds what the Rust finds among all the others, and `\s` is the same.
  The Rust finds nothing for a needle whose pattern compiles past 10 MiB.
- `document`: a character new in Unicode 18.0 is a letter in a tag, in an
  anchor and beside a bare URL. These are the 12,833 named above.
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
- `grammar_engine`: an expression that will not compile never matches, and a
  grammar error leaves the line plain. syntect panics on the first. Neither came up
  with the bundled grammars in some 880,000 lines of comparison.
- `grammar_engine`: refuses named groups, conditionals, `\K`, `\G`, `\Z`,
  subroutine calls and case-insensitive back-references. No bundled grammar has
  them; a new one might.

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

## The terminal app (`carrel/`)

Who owns what. Everything is a plain value; the event loop, `main`, owns three
things and lends them down, and nothing below it keeps a view of another's.

| Value | Owner | Lives for |
|---|---|---|
| `App`: `Document`, `Layout`, `ViewState`, `Matches`, panes, notes, outboxes | the loop | a session |
| `Hyphenators`, `Highlighter` | the loop, beside `App` | the program; both start cold |
| `Tokens` | the loop, beside `App` | one parse: `App.parses` counts them, and the loop starts a new `Tokens` when it moves |
| `Theme`, `term.Screen`, `term.Session` | the loop | a session |

- A change: `update(mut app, mut words, action) -> Outcome`. `words` is
  `Hyphenators`, wanted wherever text is laid out; a `Layout` keeps only the
  language it was made for and takes the patterns from `words` itself, so no
  caller can lay out one way and draw another.
- A frame: `draw(app, theme, mut words, mut tokens, mut highlighter, mut frame,
  mut painted)`. `App` is lent to be read, so paint cannot change state. What it
  finds out goes into `Painted` (links and `Targets`), which the loop hands back
  as actions.
- Effects show in signatures, so rule 6 is `needs` and a list of names. A pure
  file (`action app layout view home keymap menu footer breadcrumb status peek
  cli plain ansi images diagrams math_art annotation_state`) may need
  `carrel_state.Disk`, where the Rust reads or saves a file, and nothing else:
  no `Stdio`, no `Env`, no thread, no name from `term`. What is read once at the
  start (the environment, the config, the working folder) the loop puts into
  `App`, as in the Rust, and every constructor leaves it out. What takes a
  thread (a scan, grep, backlinks, tags, images, the pipe) the loop runs, and
  hands its results over as data. What only a terminal can do leaves through an
  outbox field: `clipboard`, `theme_cycle`, `goto_home`.
- `keys`, `theme`, `render` and `main` may name `term`.
- `Action` is `.Do(Intent)` or an action of the terminal's own. The Rust has one
  flat enum and two conversions of 110 arms; here the types say the same.
- `layout.Row` is the core's row with `kind`, which can also be `Decoration`.
- Seams. A pure file that wants a piece of `App` takes that piece: `setting_lines`
  takes a label and a value, not a `SettingsRow`. Where that will not do, the
  type stands in `home_seam.blood` or `app_seam.blood`, which `home.blood` and
  `app.blood` take over and delete.

- The program is `program/`, one `main` that calls `carrel.command.run(args)`. It
  can move into `carrel` once the reader calls everything there (see
  `unwired_export` above). `command.blood` is `main.rs` without its screens.
- What opens a full screen refuses by name, exit code 1: `not_ported` in
  `command.blood`, called for the reader (`carrel FILE`), the home screen
  (`carrel`, `carrel DIR`), a pipe at a terminal, and `--tutorial`. Replace those
  four calls. `Options.no_mouse` is read and not used yet.
- `carrel.stream.spawn` reads a pipe on a thread for the reader. A thread cannot
  be detached here, so it polls every 50 ms to see whether the reader has left.
- `src/pages.blood` (the usage text, the tutorial, the version) comes from
  `tools/gen_pages.py`, and `--check` says whether it is current;
  `src/quoted_table.blood` comes from `tools/gen_quoted.rs`.
- `tools/app-oracle/run.sh WORK` compares layouts, keys, printed text and the two
  programs with the Rust. `against.sh WORK` runs the Rust's own tests of its
  program (`stdin.rs`, `command_line.rs`, `input_edges.rs`, `terminal_output.rs`,
  `pty.rs`) on the Blood one: 35 of 83 pass, and the other 48 open the full
  screen.
- `tests/places.rs` needs `Place::of`, and so waits for `carrel_state` and not
  for `App`.

- `carrel.omarchy.read` takes the file's bytes. The caller finds the file and
  reads it with `carrel_state`'s `read_regular`.
- Nothing checks the list of pure files yet: `check-discipline.sh` reads only
  the Rust.
- `theme_switching.rs`: its three looks at a drawn frame need `App` and
  `render`. The rest is ported. `tests/math.rs` needs `App` as well.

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
| `pulldown-cmark` 0.13.6 | `cmark/` | done, for the options Carrel uses; not the HTML writer, heading attributes, old footnotes or the broken-link callback (nor their tests) |
| `unicode-linebreak` 0.1.5, `unicode-segmentation` 1.13.3 (clusters), `unicode-width` 0.2.2 | `core/src/{linebreak,grapheme,width}.blood` | done; tables from `scripts/gen_unicode_tables.py` |
| `core/layout/units.rs` | `core/src/layout_units.blood` | done, all tests; dividing a word is the caller's closures |
| `core/layout/mod.rs` | `core/src/layout_{width,wrap,blocks}.blood` | done, all tests |
| `document.rs`: `meta_split` | `core/src/meta.blood` | done, its test too |
| `core/hyphen` | `hyphen/`, `core/src/document_language.blood` | done, all tests |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | done, all tests |
| `core/math.rs`, `pulldown-latex` | `latex/src/*.blood` | done, all tests |
| `core/document.rs` | `core/src/document*.blood`, `text.blood` | done, all tests |
| `core/search.rs`, `regex` | `core/src/search.blood`, package `regex` | done, all tests |
| `core/html.rs`, `source_filter.rs` | | to do; needs only what is here |
| `core/highlight.rs` | `core/src/highlight.blood` | done, all tests |
| `syntect` 5.3.0 (parsing), `fancy-regex` 0.16.2 | `grammars/` | done for the 75 bundled languages; see "The grammar engine" |
| `carrel-state`: intent, text, fuzzy, clip, config | `state/` | done, all tests |
| `carrel-state`: state, marginalia, wiki, scan, links | `state/` | done but for what takes a `Document`: `block_hash`, `Place::of/kept/resolve`, `found`, titles, fragments, backlinks |
| `carrel-state`: grep, tags | | to do; `document` and `search` are here now |
| `ratatui` 0.30.2, `crossterm` 0.29.0 | `term/` | what carrel uses is done; see "The terminal layer" |
| `carrel/math_art.rs` | `carrel/src/math_art.blood` | done, all tests |
| `carrel/theme.rs` | `carrel/src/{theme,palettes}.blood` | done but for the frame checks of `theme_switching.rs`; palettes from `carrel/tools/gen_palettes.py` |
| `carrel/omarchy.rs` | `carrel/src/omarchy.blood` | done but for finding and reading the file |
| `carrel/layout.rs` | `carrel/src/layout{,_tables,_ui}.blood` | done, all tests |
| `carrel/view.rs`, `action.rs` | `carrel/src/{view,action}.blood` | done, all tests |
| `carrel/keymap.rs`, `keys.rs` | `carrel/src/{keymap,keys}.blood` | done, all their own tests; those of `main.rs`'s `key_action` press the same tables with `App` in each state, and wait for it |
| `carrel/plain.rs`, `ansi.rs`, `cli.rs`, `stream.rs` | `carrel/src/{plain,ansi,cli,stream}.blood` | done, all tests |
| `carrel/main.rs`: arguments, and all that prints and exits | `carrel/src/command.blood`, `program/` | done; `tests/stdin.rs`, `input_edges.rs`, `terminal_output.rs`, `linear_width.rs`, `conformance.rs`, `cell_widths.rs` and the half of `command_line.rs` without a terminal are ported |
| `carrel/main.rs`: the loops, `key_action`, images, the reloader | | to do, with their 62 tests |
| `carrel` (terminal), the rest | | to do |
| Mermaid (`merman`) | | to do; 176k lines, so try the `mermaid` package |
| `carrel-gtk` | | to do |
| packaging, CI | | to do |

## The document (`core/src/document*.blood`)

- `Document.parse(src)` gives a value of plain fields with nothing cached in it.
  What the Rust keeps inside for speed, the program owns and lends:
  `Highlighter` and `Hyphenators` for its life, and a `Tokens` for each document
  open, which highlights a block at its first paint. A new document takes a new
  `Tokens`.
- `document_build.blood` goes over the parser's events with no catch-all arm, there
  or in `opening` and `closing` of `diff_settle.blood`: a new kind must be placed.
- Formulas are rendered as they are met: `Document.text` holds the result.
- On 1 MB of mixed Markdown, parsing takes what the Rust takes (some 20 ms),
  laying out at 80 columns about twice as long (20 ms to 11) and a search half
  as long or less. `dump time FILE` and `blood-dump time FILE` measure again.
- `tag_pass_cost`, a measurement the Rust ignores by default, is not ported.

`core/tools/layout-oracle/run.sh WORK` compares the text layer with the Rust,
and `golden.py WORK` rewrites its golden tests. `core/tools/document-oracle/`
does the same for all that `Document` says, rows, searches, tokens and diffs, on
real files, this repo's history and random documents: `run.sh WORK 20` tries a
million of those. `describe_tests.blood` explains what it writes.
